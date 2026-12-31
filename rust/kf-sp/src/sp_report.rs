use crate::frontmatter::{gate_timeout, linhas, parse};
use crate::gates::parse_gates;
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::pytext::{splitlines, strip, universal_newlines};
use crate::sp_list::Sp;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT: u64 = 300;
const FRAGMENT_MIN: usize = 6;
pub const USAGE: &str =
    "usage: kf sp-report [-h] [--base BASE] [--gates] [--project PROJECT] [--root ROOT] sp\n";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed regex is valid")
}

#[derive(Clone)]
pub struct GateSpec {
    pub cmd: String,
    pub cwd: String,
    pub timeout: u64,
}

pub struct GateResult {
    pub cmd: String,
    pub rc: i32,
    pub timeout: bool,
}

pub fn section(text: &str, prefix: &str) -> String {
    let head = rx(&format!(r"^##\s+{}", regex::escape(prefix)));
    let boundary = kf_core::rx!(r"^##\s");
    let mut body = String::new();
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        if inside {
            if boundary.is_match(line) {
                break;
            }
            body.push_str(line);
        } else if head.is_match(line) && line.ends_with('\n') {
            inside = true;
        }
    }
    body
}

pub(crate) fn difficulties(text: &str) -> Vec<String> {
    let line_rx = kf_core::rx!(r"(?i)^(?:[-*]\s*)?Reflect\b[^:\n]*:\s*\S");
    let no_patch = kf_core::rx!(r"(?i)^(?:[-*]\s*)?Reflect\s+[^:]*:\s*sem patch\.?\s*$");
    splitlines(&section(text, "Reflect"))
        .into_iter()
        .map(strip)
        .filter(|s| line_rx.is_match(s) && !no_patch.is_match(s))
        .map(|s| strip(s.trim_start_matches(['-', '*', ' '])).to_string())
        .collect()
}

fn bullets(lines: &[String], empty: &str) -> String {
    if lines.is_empty() {
        format!("- {empty}")
    } else {
        lines
            .iter()
            .map(|l| format!("- {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(crate) fn behind_warning(behind: u64, base: &str) -> String {
    if behind == 0 {
        return String::new();
    }
    format!("AVISO: a worktree está {behind} commit(s) atrás de {base}; o diff pode mostrar remoções que não são deste SP (fazer rebase/merge de {base}).\n")
}

pub fn parse_gate_specs(text: &str) -> Vec<GateSpec> {
    let cmd_rx = kf_core::rx!(r"^\s*-\s*cmd:\s*(.*?)\s*$");
    let key_rx = kf_core::rx!(r"^\s+(cwd|timeout|inputs|cache):\s*(.*?)\s*$");
    let gates_rx = kf_core::rx!(r"^gates:\s*$");
    let mut gates: Vec<GateSpec> = Vec::new();
    let mut inside = false;
    let fallback = gate_timeout(text, DEFAULT_TIMEOUT);
    for line in linhas(text) {
        if gates_rx.is_match(line) {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line
            .chars()
            .next()
            .is_some_and(|c| !crate::pytext::is_space(c))
        {
            break;
        }
        if let Some(m) = cmd_rx.captures(line) {
            gates.push(GateSpec {
                cmd: m[1].to_string(),
                cwd: ".".into(),
                timeout: fallback,
            });
        } else if let (Some(m), Some(g)) = (key_rx.captures(line), gates.last_mut()) {
            match &m[1] {
                "timeout" => g.timeout = m[2].parse().unwrap_or(fallback),
                "cwd" => g.cwd = m[2].trim_matches(['\'', '"']).to_string(),
                _ => {}
            }
        }
    }
    gates
}

pub fn run_gates(gates: &[GateSpec]) -> Vec<GateResult> {
    let mut results = Vec::new();
    for g in gates {
        let spawned = Command::new("sh")
            .arg("-c")
            .arg(&g.cmd)
            .current_dir(&g.cwd)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let (rc, timeout) = match spawned {
            Err(_) => (127, false),
            Ok(mut child) => {
                let start = Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => break (status.code().unwrap_or(-1), false),
                        Ok(None) if start.elapsed() >= Duration::from_secs(g.timeout) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break (124, true);
                        }
                        Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                        Err(_) => break (-1, false),
                    }
                }
            }
        };
        results.push(GateResult {
            cmd: g.cmd.clone(),
            rc,
            timeout,
        });
        if rc != 0 || timeout {
            break;
        }
    }
    results
}

pub fn generate(
    text: &str,
    slug: &str,
    diff_stat: &[String],
    results: &[GateResult],
    behind: u64,
    repo: Option<&str>,
) -> String {
    let by_cmd: HashMap<&str, &GateResult> = results.iter().map(|r| (r.cmd.as_str(), r)).collect();
    let verified: Vec<String> = parse_gates(text)
        .iter()
        .map(|g| {
            let rc = match by_cmd.get(g.cmd.as_str()) {
                None => "não corrido".to_string(),
                Some(r) if r.timeout => "timeout".to_string(),
                Some(r) => r.rc.to_string(),
            };
            format!("`{}` rc={rc}", g.cmd)
        })
        .collect();
    let proofs: Vec<String> = splitlines(&section(text, "Prova"))
        .into_iter()
        .map(strip)
        .filter(|l| !l.is_empty())
        .map(|l| strip(l.trim_start_matches(['-', '*', ' '])).to_string())
        .collect();
    let open_rx = kf_core::rx!(r"(?m)^- \[ \]\s*(.+)$");
    let open: Vec<String> = open_rx
        .captures_iter(&section(text, "4."))
        .map(|m| strip(&m[1]).to_string())
        .collect();
    let diff = difficulties(text);
    let stat = if diff_stat.is_empty() {
        "- sem diff contra a base".to_string()
    } else {
        diff_stat
            .iter()
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let changed = format!(
        "## Alterado\n{}{}{stat}",
        repo.map(|r| format!("repo: {r}\n")).unwrap_or_default(),
        behind_warning(behind, "master")
    );
    let hard = if diff.is_empty() {
        "- SEM DIFICULDADES REGISTADAS: escrever «nenhuma» com a justificação ou correr `/reflect`"
            .to_string()
    } else {
        bullets(&diff, "")
    };
    let parts = [
        format!("# Report — {slug}"),
        changed,
        format!(
            "## Verificado\n{}",
            bullets(&verified, "sem gates no frontmatter")
        ),
        format!("## Provas\n{}", bullets(&proofs, "sem `## Prova` no SP")),
        "## Deliverables\n    | deliverable | evidência | estado |\n    |---|---|---|\n    | <preencher> | <caminho/output de comando> | PENDING |\n\n    Dry-run ou evidência ausente = `PENDING`; qualquer `PENDING` impede marcar Done (dono: `michi/references/michi-gates.md` §Fase 5)."
            .to_string(),
        format!("## Dificuldades\n{hard}"),
        format!("## Em aberto\n{}", bullets(&open, "nada")),
    ];
    format!("{}\n", parts.join("\n\n"))
}

pub fn git_out(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn git_line(cwd: &Path, args: &[&str]) -> String {
    git_out(cwd, args)
        .map(|s| strip(&s).to_string())
        .unwrap_or_default()
}

fn git_stat(base: &str, cwd: &Path, from_merge_base: bool) -> Vec<String> {
    let reference = if from_merge_base {
        format!("{base}...HEAD")
    } else {
        base.to_string()
    };
    git_out(cwd, &["diff", "--stat", &reference])
        .map(|s| splitlines(&s).into_iter().map(String::from).collect())
        .unwrap_or_default()
}

fn behind_count(base: &str, cwd: &Path) -> u64 {
    git_out(cwd, &["rev-list", "--count", &format!("HEAD..{base}")])
        .and_then(|s| strip(&s).parse().ok())
        .unwrap_or(0)
}

pub fn common_dir(cwd: &Path) -> Option<PathBuf> {
    let d = git_line(
        cwd,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    (!d.is_empty()).then(|| std::fs::canonicalize(&d).unwrap_or_else(|_| PathBuf::from(d)))
}

pub(crate) fn target_repo(gates: &[GateSpec], vault: &Path) -> Option<PathBuf> {
    let vault_common = common_dir(vault);
    for g in gates {
        let cwd = Path::new(&g.cwd);
        if !cwd.is_absolute() || !cwd.is_dir() {
            continue;
        }
        let top = git_line(cwd, &["rev-parse", "--show-toplevel"]);
        let common = common_dir(cwd);
        if !top.is_empty() && common.is_some() && common != vault_common {
            return Some(std::fs::canonicalize(&top).unwrap_or_else(|_| PathBuf::from(top)));
        }
    }
    None
}

fn base_of(repo: &Path, requested: Option<&str>) -> String {
    if let Some(b) = requested.filter(|b| !b.is_empty()) {
        return b.to_string();
    }
    ["main", "master"]
        .into_iter()
        .find(|b| git_out(repo, &["rev-parse", "--verify", "-q", b]).is_some())
        .unwrap_or("master")
        .to_string()
}

fn project_ok(sp: &Sp, project: &str) -> bool {
    if project.is_empty() {
        return true;
    }
    let project = project.replace('\\', "/");
    let project = project.trim_matches('/');
    sp.project == project
        || format!("/{}", sp.path.to_string_lossy()).contains(&format!("/{project}/sp/"))
}

fn drop_date(s: &str) -> String {
    kf_core::rx!(r"-[0-9]{4}-[0-9]{2}-[0-9]{2}$")
        .replace(s, "")
        .into_owned()
}

pub fn find<'a>(sps: &'a [Sp], reference: &str, project: &str) -> Vec<&'a Sp> {
    let name = Path::new(reference)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = name.strip_suffix(".md").unwrap_or(&name).to_string();
    let ok: Vec<&Sp> = sps.iter().filter(|s| project_ok(s, project)).collect();
    let exact: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|s| s.slug == reference || s.slug == base)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let undated = drop_date(&base);
    let matched: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|s| s.slug == undated || (undated == base && drop_date(&s.slug) == base))
        .collect();
    if !matched.is_empty() {
        return matched;
    }
    if base.chars().count() < FRAGMENT_MIN
        || base.contains('/')
        || kf_core::rx!(r"\d{4}-\d{2}-\d{2}").is_match(&base)
    {
        return Vec::new();
    }
    ok.into_iter().filter(|s| s.slug.contains(&base)).collect()
}

pub fn repo_root() -> Option<PathBuf> {
    kf_wt::root::repo_root()
}

pub fn sp_root_of(root: &Path) -> PathBuf {
    root.join(kf_config::sp_root(&kf_config::ler(root)))
}

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
        .map(|t| universal_newlines(&t))
}

fn error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-report: error: {msg}\n"),
        2,
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "base",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "gates",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["sp"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return error(&e),
    };
    let root = match a.get("root") {
        Some(r) => PathBuf::from(r),
        None => match kf_wt::root::git_toplevel_cwd() {
            Some(t) => t,
            None => {
                return (
                    "kf sp-report: not inside a git repository (use --root)\n".to_string(),
                    String::new(),
                    1,
                )
            }
        },
    };
    let reference = a.posicionais[0].as_str();
    let project = a.get("project").unwrap_or("");
    let (path, slug) = if reference.ends_with(".md") {
        let p = PathBuf::from(reference);
        if !p.is_file() {
            return (
                format!("SP não encontrado: {reference}\n"),
                String::new(),
                1,
            );
        }
        let slug = read_text(&p)
            .ok()
            .and_then(|t| parse(&t).ok())
            .map(|f| f.texto("slug").to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                p.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        (p, slug)
    } else {
        let sps = crate::sp_resolve::central_sps();
        let found = find(&sps, reference, project);
        if found.len() > 1 {
            let names: Vec<&str> = found.iter().map(|s| s.slug.as_str()).collect();
            return (
                format!(
                    "SP ambíguo: {reference} ({}); usar o slug completo ou --project\n",
                    names.join(", ")
                ),
                String::new(),
                1,
            );
        }
        match found.first() {
            Some(s) => (s.path.clone(), s.slug.clone()),
            None => {
                return (
                    format!(
                        "SP não encontrado: {reference}{}\n",
                        crate::sp_resolve::MIGRATE_HINT
                    ),
                    String::new(),
                    1,
                )
            }
        }
    };
    let text = match read_text(&path) {
        Ok(t) => t,
        Err(e) => return (String::new(), format!("kf sp-report: {e}\n"), 1),
    };
    let specs = parse_gate_specs(&text);
    let results = if a.flag("gates") {
        let repo = crate::sp_resolve::gates_repo_of(&path);
        let specs = specs
            .iter()
            .map(|g| {
                let mut g = g.clone();
                if let Some(repo) = &repo {
                    g.cwd = kf_wt::gates_repo::gate_cwd(&g.cwd, repo);
                }
                g
            })
            .collect::<Vec<_>>();
        run_gates(&specs)
    } else {
        Vec::new()
    };
    let report = match target_repo(&specs, &root) {
        Some(ext) => {
            let base = base_of(&ext, a.get("base"));
            generate(
                &text,
                &slug,
                &git_stat(&base, &ext, true),
                &results,
                0,
                Some(&format!("{} (base {base}...HEAD)", ext.display())),
            )
        }
        None => {
            let base = a
                .get("base")
                .filter(|b| !b.is_empty())
                .unwrap_or("master")
                .to_string();
            generate(
                &text,
                &slug,
                &git_stat(&base, &root, false),
                &results,
                behind_count(&base, &root),
                None,
            )
        }
    };
    (
        format!("{report}\n"),
        String::new(),
        if difficulties(&text).is_empty() { 3 } else { 0 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = "---\nslug: s-1\ngates:\n  - cmd: true\n---\n## 4. Success\n- [ ] one\n- [x] two\n## Prova\n- proof a\n## Reflect\nReflect da: sem patch\nReflect dp: cause x\n";

    #[test]
    fn five_sections() {
        let r = generate(SP, "s-1", &[], &[], 0, None);
        for h in [
            "# Report — s-1",
            "## Alterado",
            "## Verificado",
            "## Provas",
            "## Deliverables",
            "## Dificuldades",
            "## Em aberto",
        ] {
            assert!(r.contains(h), "{h}");
        }
        assert!(r.contains("| <preencher> | <caminho/output de comando> | PENDING |"));
        assert!(r.contains("- sem diff contra a base"));
        assert!(r.contains("`true` rc=não corrido"));
        assert!(r.contains("- one") && !r.contains("- two"));
        assert!(r.contains("- proof a"));
        assert!(r.contains("- Reflect dp: cause x") && !r.contains("Reflect da"));
    }

    #[test]
    fn empty_difficulties_flagged() {
        let t = "## Reflect\nReflect da: sem patch\n";
        assert!(difficulties(t).is_empty());
        assert!(generate(t, "s", &[], &[], 0, None).contains("SEM DIFICULDADES REGISTADAS"));
    }

    #[test]
    fn rc_and_timeout_from_results() {
        let ok = [GateResult {
            cmd: "true".into(),
            rc: 0,
            timeout: false,
        }];
        assert!(generate(SP, "s", &[], &ok, 0, None).contains("`true` rc=0"));
        let to = [GateResult {
            cmd: "true".into(),
            rc: 124,
            timeout: true,
        }];
        assert!(generate(SP, "s", &[], &to, 0, None).contains("`true` rc=timeout"));
    }

    #[test]
    fn behind_only_when_missing_commits() {
        assert_eq!(behind_warning(0, "master"), "");
        assert!(behind_warning(2, "master")
            .starts_with("AVISO: a worktree está 2 commit(s) atrás de master"));
    }

    #[test]
    fn gate_specs_fall_back_to_the_frontmatter_timeout() {
        let t =
            "---\ngates:\n  - cmd: a\n    timeout: 9\n  - cmd: b\ntimeout: 900\n---\ntimeout: 5\n";
        let g = parse_gate_specs(t);
        assert_eq!((g[0].timeout, g[1].timeout), (9, 900));
    }

    #[test]
    fn gate_specs_read_cwd_and_timeout() {
        let t = "---\ngates:\n  - cmd: a\n    cwd: '/x'\n    timeout: 9\n  - cmd: b\nz: 1\n---\n";
        let g = parse_gate_specs(t);
        assert_eq!((g[0].cwd.as_str(), g[0].timeout), ("/x", 9));
        assert_eq!((g[1].cwd.as_str(), g[1].timeout), (".", DEFAULT_TIMEOUT));
    }

    #[test]
    fn gates_stop_at_first_failure() {
        let specs = vec![
            GateSpec {
                cmd: "exit 3".into(),
                cwd: ".".into(),
                timeout: 5,
            },
            GateSpec {
                cmd: "true".into(),
                cwd: ".".into(),
                timeout: 5,
            },
        ];
        let r = run_gates(&specs);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].rc, 3);
    }

    #[test]
    fn section_prefix_and_boundary() {
        let t = "## 4. A\nx\n### sub\ny\n## 5. B\nz\n";
        assert_eq!(section(t, "4."), "x\n### sub\ny\n");
        assert_eq!(section(t, "9."), "");
    }

    #[test]
    fn repo_root_falls_back_to_the_marker_outside_git() {
        let _g = kf_test::env_guard::lock();
        let _kf = kf_test::env_guard::KfRootGuard::remove();
        let base = kf_test::env_guard::tempdir_isolada();
        std::fs::write(base.path().join("AGENTS.md"), "x").unwrap();
        std::fs::create_dir(base.path().join(".claude")).unwrap();
        let sub = base.path().join("x");
        std::fs::create_dir_all(&sub).unwrap();
        let got;
        {
            let _cwd = kf_test::env_guard::CwdGuard::new(&sub);
            got = repo_root();
        }
        assert_eq!(got, Some(base.path().to_path_buf()));
    }
}
