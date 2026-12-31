use kf_sp::sp_gates::{parse_run_gates, RunGate};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const OPERATORS: [(&str, &str); 12] = [
    (" == ", " != "),
    (" != ", " == "),
    (" <= ", " > "),
    (" >= ", " < "),
    (" < ", " >= "),
    (" > ", " <= "),
    (" + ", " - "),
    (" - ", " + "),
    (" && ", " || "),
    (" || ", " && "),
    ("true", "false"),
    ("false", "true"),
];

const DEFAULT_BUDGET: u64 = 600;
const DEFAULT_GATE_TIMEOUT: u64 = 300;

#[derive(Clone, Debug, PartialEq)]
pub struct Mutant {
    pub file: String,
    pub line: usize,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Killed(usize),
    Survived,
}

#[derive(Debug)]
pub struct Report {
    pub results: Vec<(Mutant, Verdict)>,
    pub total: usize,
    pub partial: bool,
    pub gates: Vec<String>,
}

impl Report {
    pub fn survivors(&self) -> Vec<&Mutant> {
        self.results
            .iter()
            .filter(|(_, v)| *v == Verdict::Survived)
            .map(|(m, _)| m)
            .collect()
    }

    pub fn kills_of(&self, gate: usize) -> usize {
        self.results
            .iter()
            .filter(|(_, v)| *v == Verdict::Killed(gate))
            .count()
    }

    pub fn weak(&self) -> bool {
        !self.survivors().is_empty()
    }

    pub fn to_json(&self, slug: &str) -> Value {
        json!({
            "slug": slug,
            "weak": self.weak(),
            "partial": self.partial,
            "mutants_total": self.total,
            "mutants_run": self.results.len(),
            "survivors": self.survivors().iter().map(|m| json!({
                "file": m.file, "line": m.line, "from": m.from.trim(), "to": m.to.trim()
            })).collect::<Vec<_>>(),
            "gates": self.gates.iter().enumerate().map(|(i, g)| json!({
                "cmd": g, "kills": self.kills_of(i)
            })).collect::<Vec<_>>(),
        })
    }
}

pub fn parse_escopo(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return out;
    }
    let mut in_list = false;
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("escopo:") {
            in_list = rest.trim().is_empty();
            let inline = rest.trim().trim_start_matches('[').trim_end_matches(']');
            out.extend(clean_list(inline.split(',')));
            continue;
        }
        if in_list {
            if let Some(item) = line.trim_start().strip_prefix("- ") {
                out.extend(clean_list(std::iter::once(item)));
                continue;
            }
            if !line.starts_with(' ') && !line.trim().is_empty() {
                in_list = false;
            }
        }
    }
    out
}

fn clean_list<'a>(items: impl Iterator<Item = &'a str>) -> Vec<String> {
    items
        .map(|s| s.trim().trim_matches(['\'', '"']).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") || t.starts_with('#') || t.starts_with("/*") || t.starts_with('*')
}

pub fn enumerate(file: &str, content: &str) -> Vec<Mutant> {
    let mut out = Vec::new();
    for (i, line) in content.lines().enumerate() {
        if is_comment(line) {
            continue;
        }
        for (from, to) in OPERATORS {
            if line.contains(from) {
                out.push(Mutant {
                    file: file.to_string(),
                    line: i + 1,
                    from: from.to_string(),
                    to: to.to_string(),
                });
            }
        }
    }
    out
}

pub fn apply(content: &str, m: &Mutant) -> Option<String> {
    let mut lines: Vec<String> = content.lines().map(String::from).collect();
    let line = lines.get_mut(m.line - 1)?;
    let at = line.find(&m.from)?;
    line.replace_range(at..at + m.from.len(), &m.to);
    let mut out = lines.join("\n");
    if content.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

fn spread(all: Vec<Mutant>, cap: usize) -> Vec<Mutant> {
    if all.len() <= cap || cap == 0 {
        return all;
    }
    let n = all.len();
    (0..cap).map(|k| all[k * n / cap].clone()).collect()
}

fn tracked_files(repo: &Path) -> Result<Vec<PathBuf>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-co", "--exclude-standard", "-z"])
        .output()
        .map_err(|e| format!("git indisponível: {e}"))?;
    if !out.status.success() {
        return Err("git ls-files falhou".into());
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(String::from_utf8_lossy(p).to_string()))
        .collect())
}

struct Copy(PathBuf);

impl Copy {
    fn make(repo: &Path) -> Result<Copy, String> {
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kf-mutate-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let copy = Copy(dir);
        for rel in tracked_files(repo)? {
            let from = repo.join(&rel);
            if !from.is_file() {
                continue;
            }
            let to = copy.0.join(&rel);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", rel.display()))?;
        }
        Ok(copy)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_gate(dir: &Path, gate: &str, timeout: u64) -> bool {
    Command::new("timeout")
        .arg(timeout.to_string())
        .arg("sh")
        .arg("-c")
        .arg(gate)
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn resolve_files(repo: &Path, escopo: &[String]) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    for pat in escopo {
        let full = repo.join(pat);
        if full.is_file() {
            files.push(pat.clone());
            continue;
        }
        let glob = format!("{}/{}", repo.display(), pat);
        let found = glob_files(&glob, repo);
        files.extend(found);
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err(format!(
            "escopo sem ficheiros mutáveis: {}",
            escopo.join(", ")
        ));
    }
    Ok(files)
}

fn glob_files(pattern: &str, repo: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(paths) = glob::glob(pattern) else {
        return out;
    };
    for p in paths.flatten() {
        if p.is_file() {
            if let Ok(rel) = p.strip_prefix(repo) {
                out.push(rel.to_string_lossy().to_string());
            }
        } else if p.is_dir() {
            out.extend(glob_files(&format!("{}/**/*", p.display()), repo));
        }
    }
    out
}

pub fn mutate(
    repo: &Path,
    gates: &[RunGate],
    files: &[String],
    budget: Duration,
    max_mutants: usize,
) -> Result<Report, String> {
    if gates.is_empty() {
        return Err("o SP não tem gates executáveis".into());
    }
    let copy = Copy::make(repo)?;
    let cmds: Vec<String> = gates.iter().map(|g| g.cmd.clone()).collect();
    let timeouts: Vec<u64> = gates
        .iter()
        .map(|g| {
            if g.timeout > 0 {
                g.timeout
            } else {
                DEFAULT_GATE_TIMEOUT
            }
        })
        .collect();
    for (cmd, t) in cmds.iter().zip(&timeouts) {
        if !run_gate(&copy.0, cmd, *t) {
            return Err(format!("gate falha sem mutação (baseline vermelho): {cmd}"));
        }
    }
    let mut all = Vec::new();
    let mut originals = Vec::new();
    for f in files {
        let content = std::fs::read_to_string(copy.0.join(f)).map_err(|e| format!("{f}: {e}"))?;
        all.extend(enumerate(f, &content));
        originals.push((f.clone(), content));
    }
    let total = all.len();
    let picked = spread(all, max_mutants);
    let started = Instant::now();
    let mut results = Vec::new();
    for m in picked {
        if started.elapsed() >= budget {
            break;
        }
        let (_, original) = originals
            .iter()
            .find(|(f, _)| *f == m.file)
            .ok_or_else(|| format!("{}: original content missing", m.file))?;
        let Some(mutated) = apply(original, &m) else {
            continue;
        };
        let path = copy.0.join(&m.file);
        std::fs::write(&path, mutated).map_err(|e| format!("{}: {e}", m.file))?;
        let mut verdict = Verdict::Survived;
        for (i, (cmd, t)) in cmds.iter().zip(&timeouts).enumerate() {
            if !run_gate(&copy.0, cmd, *t) {
                verdict = Verdict::Killed(i);
                break;
            }
        }
        std::fs::write(&path, original).map_err(|e| format!("{}: {e}", m.file))?;
        results.push((m, verdict));
    }
    let partial = results.len() < total;
    if results.is_empty() {
        return Err("nenhum mutante gerado no escopo".into());
    }
    Ok(Report {
        results,
        total,
        partial,
        gates: cmds,
    })
}

pub fn marker_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share/kaizen-flow/mutate")
}

pub fn marker_path(slug: &str) -> PathBuf {
    marker_dir().join(format!("{slug}.json"))
}

pub fn weak_marker(slug: &str) -> Option<String> {
    let text = std::fs::read_to_string(marker_path(slug)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if v["weak"].as_bool() != Some(true) {
        return None;
    }
    let n = v["survivors"].as_array().map(|a| a.len()).unwrap_or(0);
    Some(format!(
        "gates fracos: {n} mutante(s) sobrevivem (kf gate --mutate {slug}); reforçar os gates"
    ))
}

fn write_marker(slug: &str, report: &Report) -> std::io::Result<()> {
    std::fs::create_dir_all(marker_dir())?;
    std::fs::write(
        marker_path(slug),
        serde_json::to_string_pretty(&report.to_json(slug)).unwrap_or_default(),
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let Some(reference) = flag("--mutate") else {
        return (String::new(), usage(), 64);
    };
    let repo = PathBuf::from(flag("--repo").unwrap_or_else(|| ".".into()));
    let budget = flag("--budget")
        .and_then(|b| b.parse::<u64>().ok())
        .unwrap_or(DEFAULT_BUDGET);
    let max = flag("--max-mutants")
        .and_then(|b| b.parse::<usize>().ok())
        .unwrap_or(40);
    let as_json = args.iter().any(|a| a == "--json");
    let (slug, text) = match load_sp(&reference) {
        Ok(v) => v,
        Err(e) => return (String::new(), format!("gate --mutate: {e}\n"), 1),
    };
    let escopo = parse_escopo(&text);
    if escopo.is_empty() {
        return (
            String::new(),
            format!(
                "gate --mutate: o SP {slug} não declara `escopo:`; sem escopo não há mutação\n"
            ),
            1,
        );
    }
    let gates = parse_run_gates(&text);
    let result = resolve_files(&repo, &escopo)
        .and_then(|files| mutate(&repo, &gates, &files, Duration::from_secs(budget), max));
    let report = match result {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("gate --mutate: {e}\n"), 1),
    };
    if let Err(e) = write_marker(&slug, &report) {
        return (
            String::new(),
            format!("gate --mutate: marcador não gravado: {e}\n"),
            1,
        );
    }
    let rc = if report.weak() { 2 } else { 0 };
    if as_json {
        let out = serde_json::to_string_pretty(&report.to_json(&slug)).unwrap_or_default();
        return (format!("{out}\n"), String::new(), rc);
    }
    (render(&slug, &report), String::new(), rc)
}

fn render(slug: &str, r: &Report) -> String {
    let mut out = format!(
        "{slug}: {} mutante(s) corridos de {}{}\n",
        r.results.len(),
        r.total,
        if r.partial {
            " (parcial: orçamento ou limite)"
        } else {
            ""
        }
    );
    for (i, g) in r.gates.iter().enumerate() {
        out.push_str(&format!("  gate {} mata {}: {g}\n", i + 1, r.kills_of(i)));
    }
    for m in r.survivors() {
        out.push_str(&format!(
            "  sobrevive {}:{} `{}` -> `{}`\n",
            m.file,
            m.line,
            m.from.trim(),
            m.to.trim()
        ));
    }
    out.push_str(if r.weak() {
        "veredito: FRACO (bloqueia o fecho em modo auto)\n"
    } else {
        "veredito: ok\n"
    });
    out
}

fn usage() -> String {
    "uso: kf gate --mutate <sp|ficheiro.md> [--repo <dir>] [--budget <s>] [--max-mutants <n>] [--json]\n"
        .into()
}

fn load_sp(reference: &str) -> Result<(String, String), String> {
    let p = Path::new(reference);
    if p.is_file() {
        let slug = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        return Ok((slug, text));
    }
    let sps = kf_sp::sp_resolve::central_sps();
    let slug = kf_sp::sp_summary::normalize_ref(&sps, reference);
    let found = kf_sp::sp_find::find(&sps, &slug, "");
    match found.len() {
        0 => Err(format!("SP '{reference}' não encontrado")),
        1 => {
            let text = std::fs::read_to_string(&found[0].path).map_err(|e| e.to_string())?;
            Ok((found[0].slug.clone(), text))
        }
        _ => Err(format!("SP '{reference}' ambíguo")),
    }
}
