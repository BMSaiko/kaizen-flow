use crate::sp_move::{advance, move_sp, Env};
use kf_sp::chaining::civil_de_dias;
use kf_sp::pyargs::{parse as parse_args, Opt, AJUDA};
use kf_sp::sp_gates::{
    gate_problems, parse_run_gates, run_gates as run_sp_gates, succeeded, summary, RunGate,
};
use kf_sp::sp_list::Sp;
use kf_sp::sp_proofs::{preview_package, requires_package, validate, write_package, GateRes};
use kf_sp::sp_report::{repo_root, sp_root_of};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const USAGE: &str = "usage: kf sp-fechar [-h] [--slug SLUG_OPT] [--project PROJECT] [--next] [--msg MSG] [--sem-budget] [--sem-testes] [--sem-commit] [--sem-fases MOTIVO] [--auto-evidencia] [--sem-reflect] [--sem-prova MOTIVO] [--commit-dir DIR] [--root ROOT] [--check] [slug]\n--check: corre todas as verificações do fecho sem escrever no SP e termina em READY (rc 0) ou BLOCKED (rc 1)\nnota: --root não afeta a resolução de SPs (sempre a pasta central, KF_SP_ROOT); só afeta os caminhos de estado e o commit_dir.\n";
const SECRETS: [&str; 10] = [
    ".env", ".key", ".pem", ".p12", ".pfx", "id_rsa", ".kdbx", "secrets.", ".secrets", ".secret",
];
const KF_PROJECT: &str = "kaizen-flow";

pub use kf_wt::gates_repo::{front_value, gates_repo};

fn in_repo(gates: Vec<RunGate>, repo: Option<&Path>) -> Vec<RunGate> {
    gates
        .into_iter()
        .map(|mut g| {
            if let Some(r) = repo {
                g.cwd = kf_wt::gates_repo::gate_cwd(&g.cwd, r);
            }
            g
        })
        .collect()
}

fn body(text: &str, title: &str) -> String {
    kf_core::rx::built(&format!(
        r"(?ms)^## {}[^\n]*\n(.*?)(?:^## |\z)",
        regex::escape(title)
    ))
    .captures(text)
    .map(|c| c[1].to_string())
    .unwrap_or_default()
}

pub fn avisos(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if body(text, "Prova de done").trim().is_empty() {
        out.push(
            "FALTA: sem '## Prova de done' no SP (registar a prova como cliente final)".to_string(),
        );
    }
    if !kf_core::rx!(r"(?m)^[ \t]*(?:[-*][ \t]+)?Reflect \S").is_match(&body(text, "Reflect")) {
        out.push("FALTA: sem linhas 'Reflect <fase>:' no SP (correr /reflect)".to_string());
    }
    out
}

pub fn reflect_pendentes(text: &str) -> Vec<String> {
    let open = kf_core::rx!(r"(?i)por aplicar|por resolver|a aplicar|sem destino|pendente");
    let line = kf_core::rx!(r"^[ \t]*(?:[-*][ \t]+)?Reflect \S");
    let done = kf_core::rx!(
        r"(?i)sem patch|patch aplicado|aplicado já|backlog|changelog|\b\S+\.(?:rs|md|toml|ts|json|sh)\b"
    );
    body(text, "Reflect")
        .lines()
        .filter(|l| line.is_match(l) && open.is_match(l) && !done.is_match(l))
        .map(|l| l.trim().to_string())
        .collect()
}

pub fn falta_docs(text: &str) -> Vec<String> {
    let proof = body(text, "Prova de done");
    if let Some(c) = kf_core::rx!(r"(?mi)^Docs:\s*skip\b(.*)$").captures(&proof) {
        let reason = c[1].trim_matches(|ch: char| " \t—–-:".contains(ch));
        return if reason.is_empty() {
            vec!["FALTA: 'Docs: skip' sem motivo (escrever 'Docs: skip — <motivo>')".to_string()]
        } else {
            Vec::new()
        };
    }
    if !body(text, "Docs").trim().is_empty() || kf_core::rx!(r"(?m)^Docs:\s*\S").is_match(&proof) {
        return Vec::new();
    }
    vec![
        "FALTA: sem prova da fase Docs (registar '## Docs' ou 'Docs: skip — <motivo>')".to_string(),
    ]
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_de_dias(secs.div_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}")
}

fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_de_dias(secs.div_euclid(86400));
    let r = secs.rem_euclid(86400);
    format!(
        "{y:04}{m:02}{d:02}_{:02}{:02}{:02}",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

pub fn register_waiver(path: &Path, reason: &str) -> std::io::Result<()> {
    use std::io::Write;
    let nl = if std::fs::read(path)?.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let line = format!(
        "{nl}## Dispensa de prova/reflect{nl}{nl}{}: {reason}{nl}",
        today()
    );
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

pub fn register_phase_waiver(path: &Path, reason: &str, missing: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    let text = std::fs::read_to_string(path)?;
    let entry = format!("{} (faltavam: {})", reason.trim(), missing.join(", "));
    if body(&text, "Dispensa de fases").contains(&entry) {
        return Ok(());
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = format!(
        "{nl}{}{nl}{nl}{}: {entry}{nl}",
        kf_sp::sp_metrics::PHASE_WAIVER,
        today()
    );
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

pub fn changed_paths(cwd: &Path) -> Vec<String> {
    let Ok(out) = kf_git::command_in(cwd)
        .args(["status", "--porcelain", "-uall"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut paths: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.starts_with("D ") {
            continue;
        }
        let raw = line.get(3..).unwrap_or("");
        let p = raw
            .rsplit(" -> ")
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .to_string();
        let name = Path::new(&p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with("COMMIT_")
            || name.starts_with("_PLAN_")
            || SECRETS.iter().any(|s| name.contains(s))
        {
            continue;
        }
        paths.push(p);
    }
    paths.sort();
    paths.dedup();
    paths
}

fn cites(text: &str, path: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | '.');
    text.match_indices(path).any(|(i, m)| {
        let before = text[..i].chars().next_back();
        let mut rest = text[i + m.len()..].chars();
        let after = match rest.next() {
            Some('.') => rest.next(),
            c => c,
        };
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

pub fn split_owned(
    paths: Vec<String>,
    slug: &str,
    text: &str,
    linked_worktree: bool,
) -> (Vec<String>, Vec<String>) {
    paths
        .into_iter()
        .partition(|p| linked_worktree || p.contains(slug) || cites(text, p))
}

pub(crate) fn write_commit(
    cwd: &Path,
    slug: &str,
    subject: &str,
    paths: &[String],
    foreign: &[String],
) -> std::io::Result<PathBuf> {
    let out = cwd.join(format!("COMMIT_{}.md", stamp()));
    let stage: Vec<String> = paths.iter().map(|p| format!("git add {p}")).collect();
    let outside = if foreign.is_empty() {
        "Nada.".to_string()
    } else {
        let list: Vec<String> = foreign.iter().map(|p| format!("- {p}")).collect();
        format!(
            "Alterados mas não citados no SP; rever antes de confirmar:\n\n{}",
            list.join("\n")
        )
    };
    std::fs::write(
        &out,
        format!(
            "## Mensagem\n\n```\n{subject}\n\nFecha o SP {slug} (gates verdes, kf sp-fechar).\n```\n\n## Stage\n\n```\n{}\n```\n\n## Fora do commit\n\n{outside}\n",
            stage.join("\n")
        ),
    )?;
    Ok(out)
}

pub fn worktree_hint(cwd: &Path, slug: &str, merged_pr: Option<&str>) -> Option<String> {
    let gd = kf_git::trimmed_stdout_in(cwd, &["rev-parse", "--path-format=absolute", "--git-dir"])?;
    let common = kf_git::trimmed_stdout_in(
        cwd,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    if gd == common {
        return None;
    }
    let main = merged_pr.and_then(|url| Some((url, kf_wt::sb_worktree::main_worktree(cwd)?)));
    Some(match main {
        Some((url, main)) => {
            let main = main.display();
            format!("WORKTREE: PR {url} já fundido: git -C \"{main}\" pull --ff-only && kf sb-worktree clean {slug} --repo \"{main}\"")
        }
        None => format!("WORKTREE: depois do commit: kf sb-worktree merge {slug} && kf sb-worktree clean {slug}"),
    })
}

pub(crate) fn state_roots(root: &Path, commit_dir: &Path, slug: &str) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf(), commit_dir.to_path_buf()];
    if let Some(main) = kf_wt::sb_worktree::main_worktree(root) {
        if !roots.contains(&main) {
            roots.push(main);
        }
    }
    if let Ok(Some(wt)) = kf_wt::sb_worktree::worktree_for_slug(root, slug) {
        if !roots.contains(&wt) {
            roots.push(wt);
        }
    }
    roots
}

pub fn clear_state(slug: &str, roots: &[&Path]) -> Vec<String> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    for r in roots {
        let base = kf_disco::state_dir(r);
        if seen.contains(&base) {
            continue;
        }
        seen.push(base.clone());
        for name in [format!("{slug}.json"), format!("{slug}.journal.jsonl")] {
            let f = base.join(&name);
            if f.exists() {
                match std::fs::remove_file(&f) {
                    Ok(()) => gone.push(name),
                    Err(e) => gone.push(format!("{name} (falhou: {e})")),
                }
            }
        }
        let lock = base.join(format!("{slug}.lock.json"));
        if lock.exists() {
            let dono = kf_disco::dono(r, slug, None);
            let estado = dono
                .get("estado")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if estado != "vivo" {
                match std::fs::remove_file(&lock) {
                    Ok(()) => gone.push(format!("{slug}.lock.json")),
                    Err(e) => gone.push(format!("{slug}.lock.json (falhou: {e})")),
                }
            }
        }
    }
    if gone.is_empty() {
        Vec::new()
    } else {
        vec![format!("ESTADO: limpo {}", gone.join(", "))]
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

pub fn in_queue_at(slug: &str, home: &Path) -> bool {
    let base = home.join(".claude").join("sp-fila");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&base)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("fila.json"))
        .collect();
    files.push(home.join(".claude").join("sp-fila-estado.json"));
    files.iter().any(|f| {
        std::fs::read_to_string(f)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("sessoes").and_then(|s| s.get(slug)).map(|_| true))
            .unwrap_or(false)
    })
}

pub fn mother_children(sps: &[Sp], kid: &Sp) -> Vec<String> {
    let Some(mother) = sps
        .iter()
        .find(|s| s.slug == kid.parent && s.project == kid.project)
    else {
        return Vec::new();
    };
    kf_sp::chaining::listed_children_of(mother)
}

pub fn next_step(slug: &str, project: &str, queue: bool) -> String {
    if queue {
        return format!("FILA: {slug} feito; só reportar e fechar, o driver lança o seguinte");
    }
    let sps = kf_sp::sp_resolve::central_sps();
    let Some(kid) = sps
        .iter()
        .find(|s| s.slug == slug && (project.is_empty() || s.project == project))
    else {
        return String::new();
    };
    if kid.parent.is_empty() {
        return String::new();
    }
    let order = mother_children(&sps, kid);
    let mut siblings: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.project == kid.project && s.parent == kid.parent && s.slug != slug)
        .collect();
    siblings.sort_by_key(|s| kf_sp::chaining::child_rank(&order, &s.slug));
    let done =
        |d: &String| d == slug || siblings.iter().any(|s| &s.slug == d && s.status == "Done");
    if let Some(p) = siblings
        .iter()
        .find(|s| s.status == "TODO" && s.depends_on.iter().all(done))
    {
        return format!(
            "PRÓXIMO FILHO: {} (manual: AskUserQuestion «abrir?»; auto: sp-fechar --next)",
            p.slug
        );
    }
    let unseen: Vec<String> = order
        .into_iter()
        .filter(|c| c != slug && !siblings.iter().any(|s| &s.slug == c))
        .collect();
    if !unseen.is_empty() {
        return format!(
            "SEGUINTE: {} lista filhos que este ramo não vê ({}); `git merge master` e repetir antes de fechar a mãe",
            kid.parent,
            unseen.join(", ")
        );
    }
    if siblings.iter().all(|s| s.status == "Done") {
        return format!(
            "ÚLTIMO FILHO: fechar a mãe {p} numa worktree, nunca no checkout principal: kf sb-worktree ensure {p} → kf sp-move {p} done → commit → kf sb-worktree merge {p} (manual: AskUserQuestion «fechar?»; auto: fechar sozinho)",
            p = kid.parent
        );
    }
    format!(
        "SEGUINTE: nenhum filho elegível de {} (os restantes dependem de SPs por fechar)",
        kid.parent
    )
}

pub(crate) fn source_dirs() -> (PathBuf, PathBuf) {
    let pkg = match std::env::var("KAIZEN_SOURCE") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => kf_ligados::package(),
    };
    (pkg.clone(), pkg.join("core"))
}

pub(crate) fn pending_links(core: &Path, vault: &Path) -> Vec<(String, &'static str)> {
    kf_link::estado(core, vault)
}

fn same_repo(a: &Path, b: &Path) -> bool {
    let common = |dir: &Path| {
        let text = kf_git::trimmed_stdout_in(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        std::fs::canonicalize(text).ok()
    };
    matches!((common(a), common(b)), (Some(x), Some(y)) if x == y)
}

pub fn out_of_sync(commit_dir: &Path, all: bool) -> String {
    let (pkg, core) = source_dirs();
    if !core.join("scripts").is_dir() {
        return String::new();
    }
    let dirty = kf_git::command_in(&pkg)
        .args(["status", "--porcelain"])
        .output();
    if let Ok(o) = dirty {
        if o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty() {
            return format!(
                "clone kaizen-flow sujo ({}): commitar ou limpar, `git pull --ff-only` e repetir o fecho",
                pkg.display()
            );
        }
    }
    if same_repo(commit_dir, &pkg) {
        return String::new();
    }
    let vault = kf_git::trimmed_stdout_in(commit_dir, &["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .unwrap_or_else(|| commit_dir.to_path_buf());
    let mut pend = pending_links(&core, &vault);
    if !all {
        let touched = changed_paths(commit_dir);
        pend.retain(|(p, _)| touched.contains(p));
    }
    if pend.is_empty() {
        return String::new();
    }
    let mut names: Vec<String> = pend.into_iter().map(|(p, _)| p).collect();
    names.sort();
    format!(
        "kaizen-flow por ligar ({}): `git pull --ff-only` no clone, `kf link --apply` no vault e repetir o fecho",
        names.join(", ")
    )
}

fn step<T>(name: &str, f: impl FnOnce() -> T) -> T {
    eprintln!("[sp-fechar] > {name} ...");
    let t0 = std::time::Instant::now();
    let r = f();
    eprintln!("[sp-fechar] {name} {:.1}s", t0.elapsed().as_secs_f64());
    r
}

fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

pub fn budget_report(commit_dir: &Path, env: impl Fn(&str) -> Option<String>) -> (String, i32) {
    kf_core::context_budget::run(|k| {
        env(k)
            .filter(|v| !v.is_empty())
            .or_else(|| (k == "KF_BUDGET_ROOT").then(|| commit_dir.to_string_lossy().into_owned()))
    })
}

fn run_budget(commit_dir: &Path) -> (i32, String) {
    let (text, rc) = budget_report(commit_dir, |k| std::env::var(k).ok());
    (rc, format!("context-budget rc={rc}\n{}", tail(&text, 3)))
}

fn run_fast(dir: &Path) -> (i32, String) {
    let script = dir.join("scripts").join("test-fast.py");
    let native = dir.join("rust").join("sb").join("src").join("test_fast.rs");
    let mut cmd = if script.is_file() {
        let mut c = Command::new("python3");
        c.arg("-I").arg(&script).arg("fast");
        c
    } else if native.is_file() {
        let mut c = Command::new("sb");
        c.arg("test-fast").arg("fast");
        c
    } else {
        return (0, "test-fast: ausente (ignorado)".to_string());
    };
    match cmd.current_dir(dir).output() {
        Ok(o) => {
            let rc = o.status.code().unwrap_or(1);
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (rc, format!("test-fast rc={rc}\n{}", tail(&text, 8)))
        }
        Err(e) => (1, format!("test-fast rc=1\n{e}")),
    }
}

fn read_sp(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("falha ao ler SP {}: {e}", path.display()))
}

struct GateRun {
    lines: Vec<String>,
    results: Vec<GateRes>,
    blocker: Option<(i32, String)>,
}

fn gate_phase(sp: &Sp, slug: &str, text: &str, tests: bool, dir: &Path, record: bool) -> GateRun {
    let repo = kf_wt::gates_repo::gates_repo_for_sp(&sp.path);
    let mut gates = in_repo(parse_run_gates(text), repo.as_deref());
    if gates.is_empty() {
        if let Some(r) = repo.as_deref() {
            gates = kf_sp::sp_gates::detect_gates(r)
                .iter()
                .map(|c| RunGate::new(c, &r.to_string_lossy(), 300))
                .collect();
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut results = Vec::new();
    let commands: Vec<String> = gates.iter().map(|g| g.cmd.clone()).collect();
    let proven = kf_wt::gates_repo::repo_of_sp(&sp.path)
        .as_deref()
        .zip(pr_url(text))
        .filter(|(r, url)| crate::ci_proof::proven_by_merged_pr(r, slug, url, &commands))
        .map(|(_, url)| url);
    if let Some(url) = &proven {
        lines.push(format!("gates: provados pelo CI do PR fundido {url}"));
        results = commands
            .iter()
            .map(|cmd| GateRes {
                cmd: cmd.clone(),
                rc: 0,
                tail: format!("proven by CI of {url}"),
            })
            .collect();
    } else if gates.is_empty() {
        lines.push("gates: nenhum declarado".to_string());
    } else {
        let bad = gate_problems(&gates);
        if !bad.is_empty() {
            lines.push(bad.join("\n"));
            return GateRun {
                lines,
                results,
                blocker: Some((2, format!("{slug}: gate vermelho, SP continua em Doing"))),
            };
        }
        let reusable: Vec<RunGate> = gates
            .iter()
            .cloned()
            .map(|mut g| {
                g.cache &= g.inputs.is_empty();
                g
            })
            .collect();
        let cache = kf_sp::sp_gates::default_cache_path();
        let out = step("gates", || run_sp_gates(&reusable, Some(&cache)));
        lines.push(summary(&out));
        let green = succeeded(&out, &gates);
        if record {
            if let Err(e) = kf_sp::sp_gates::record_gate_run(&sp.path, green) {
                lines.push(format!("gate run not recorded: {e}"));
            }
        }
        if !green {
            return GateRun {
                lines,
                results,
                blocker: Some((1, format!("{slug}: gate vermelho, SP continua em Doing"))),
            };
        }
        results = out
            .iter()
            .map(|r| GateRes {
                cmd: r.cmd.clone(),
                rc: r.rc as i64,
                tail: r.tail.clone(),
            })
            .collect();
    }
    if tests && gates.is_empty() {
        let (rc, t) = step("test-fast", || run_fast(dir));
        lines.push(t);
        if rc != 0 {
            return GateRun {
                lines,
                results,
                blocker: Some((
                    1,
                    format!("{slug}: test-fast vermelho, SP continua em Doing"),
                )),
            };
        }
    }
    GateRun {
        lines,
        results,
        blocker: None,
    }
}

fn verify(
    sp: &Sp,
    slug: &str,
    tests: bool,
    waiver: Option<&str>,
    dir: &Path,
) -> Result<Vec<String>, (i32, Vec<String>)> {
    let text = read_sp(&sp.path).map_err(|e| (2, vec![e]))?;
    let GateRun {
        mut lines,
        results,
        blocker,
    } = gate_phase(sp, slug, &text, tests, dir, true);
    if let Some((rc, message)) = blocker {
        lines.push(message);
        return Err((rc, lines));
    }
    let docs = falta_docs(&text);
    if !docs.is_empty() {
        lines.extend(docs);
        lines.push(format!(
            "{slug}: SP continua em Doing (registar a fase Docs; --sem-prova não a dispensa)"
        ));
        return Err((1, lines));
    }
    let missing = avisos(&text);
    if !missing.is_empty() && waiver.is_none() {
        lines.extend(missing);
        lines.push(format!(
            "{slug}: sem prova/reflect, SP continua em Doing (registar, ou --sem-prova \"motivo\")"
        ));
        return Err((1, lines));
    }
    if !missing.is_empty() {
        let _ = register_waiver(&sp.path, waiver.unwrap_or(""));
        lines.extend(missing.iter().map(|f| f.replace("AVISO", "DISPENSADO")));
    }
    if waiver.is_none() && requires_package(sp) {
        match step("pacote de provas", || {
            write_package(sp, Some(dir), None, &results, "")
        }) {
            Ok((folder, d)) => {
                let probs = validate(&d, kf_sp::sp_proofs::has_ui(sp), Some(&folder));
                if probs.is_empty() {
                    lines.push(format!("PROVAS: {}", folder.join("provas.json").display()));
                } else {
                    lines.extend(probs.iter().map(|p| format!("PACOTE: {p}")));
                    lines.push(format!("{}: pacote de provas inválido (anexar com kf sp-provas --imagem, ou --sem-prova \"motivo\")", sp.slug));
                    return Err((1, lines));
                }
            }
            Err(e) => {
                lines.push(format!("PACOTE: {e}"));
                return Err((1, lines));
            }
        }
    }
    Ok(lines)
}

fn find_sp(slug: &str, project: Option<&str>) -> Result<Sp, String> {
    let sps = kf_sp::sp_resolve::central_sps();
    let found = kf_sp::sp_find::find(&sps, slug, project.unwrap_or(""));
    match found.len() {
        0 => Err(format!(
            "SP '{slug}' não encontrado na pasta central; move o ficheiro do SP para a pasta central"
        )),
        1 => Ok(found[0].clone()),
        _ => Err(format!("SP '{slug}' ambíguo; usar --project")),
    }
}

fn missing_phases(root: &Path, commit_dir: &Path, slug: &str) -> Result<Vec<String>, String> {
    let journals = kf_sp::phases::journals_for(root, Some(commit_dir), slug);
    Ok(if journals.is_empty() {
        kf_sp::phases::REQUIRED
            .into_iter()
            .map(String::from)
            .collect()
    } else {
        kf_sp::phases::missing_in_journals(&journals)
    })
}

pub fn faltas_texto(text: &str, waived: bool) -> Vec<String> {
    let mut out = falta_docs(text);
    if !waived {
        out.extend(avisos(text));
    }
    if let Ok(fm) = kf_sp::frontmatter::parse(text) {
        out.extend(
            kf_sp::schema::errors_new(&fm, text)
                .into_iter()
                .filter(|e| e.contains("Decisões"))
                .map(|e| format!("FALTA: {e}")),
        );
    }
    out
}

pub fn preflight(
    root: &Path,
    slug: &str,
    project: Option<&str>,
    commit_dir: &Path,
    sem_fases: bool,
    waived: bool,
) -> Result<Vec<String>, String> {
    let sp = find_sp(slug, project)?;
    if sp.status != "Doing" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if !sem_fases {
        let falta = missing_phases(root, commit_dir, &sp.slug)?;
        if !falta.is_empty() {
            out.push(format!(
                "FALTA: fases {}\n{}",
                falta.join(", "),
                phase_hints(commit_dir, &sp.slug, &falta)
            ));
        }
    }
    out.extend(faltas_texto(&read_sp(&sp.path)?, waived));
    Ok(out)
}

pub struct Opts {
    pub auto_evidencia: bool,
    pub project: Option<String>,
    pub next: bool,
    pub msg: Option<String>,
    pub budget: bool,
    pub commit: bool,
    pub tests: bool,
    pub sem_fases: Option<String>,
    pub sem_reflect: bool,
    pub waiver: Option<String>,
    pub commit_dir: PathBuf,
}

pub fn report_heading(text: &str) -> Option<usize> {
    if text.starts_with("## Report") {
        return Some(0);
    }
    text.find("\n## Report").map(|at| at + 1)
}

pub fn pr_url(text: &str) -> Option<String> {
    let re = kf_core::rx!(r"https://github\.com/[^\s)>\]]+/pull/\d+");
    let at = report_heading(text).unwrap_or(0);
    re.find(&text[at..]).map(|m| m.as_str().to_string())
}

pub fn gh_pr_checks(url: &str) -> Result<(), String> {
    let out = Command::new("gh")
        .args(["pr", "checks", url])
        .output()
        .map_err(|e| format!("gh indisponível: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "CI não está verde em {url}: {}",
            String::from_utf8_lossy(&out.stdout).trim()
        ))
    }
}

pub fn proven_pr(
    text: &str,
    view: impl Fn(&str) -> Result<String, String>,
    checks: impl Fn(&str) -> Result<(), String>,
) -> Result<String, String> {
    if front_value(text, "modo") == "manual" {
        return Err("--auto-evidencia não vale para SPs com modo: manual".to_string());
    }
    let Some(url) = pr_url(text) else {
        return Err("--auto-evidencia exige o URL do PR em '## Report'".to_string());
    };
    let json = view(&url).map_err(|e| format!("PR {url} não verificável: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| format!("PR {url}: resposta ilegível ({e})"))?;
    let merged = v.get("state").and_then(|x| x.as_str()) == Some("MERGED")
        && v.get("mergedAt")
            .and_then(|x| x.as_str())
            .is_some_and(|m| !m.is_empty());
    if !merged {
        return Err(format!("sem prova de fecho: PR {url} não está fundido"));
    }
    checks(&url)?;
    Ok(url)
}

fn phase_hints(commit_dir: &Path, slug: &str, missing: &[String]) -> String {
    let method = kf_config::desenvolvimento(&kf_config::ler(commit_dir));
    let mut text = kf_sp::phases::hints(missing);
    if method["metodo"] != "worktree-pr" {
        text = text.replace(
            kf_sp::phases::how_to_satisfy("fechar"),
            &format!(
                "close fechar with the merged PR URL in ## Report: kf sp-fechar {slug} --auto-evidencia\n  without PRs: kf sp-journal passo fechar/commit, then kf sp-journal fim"
            ),
        );
    }
    text.trim_end().to_string()
}

pub fn auto_evidence(
    root: &Path,
    slug: &str,
    text: &str,
    missing: &[String],
    view: impl Fn(&str) -> Result<String, String>,
    checks: impl Fn(&str) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let url = proven_pr(text, view, checks)?;
    let mut lines = Vec::new();
    for phase in missing {
        let steps: &[Option<&str>] = if phase == "fechar" {
            &[Some("gates"), Some("pr")]
        } else {
            &[None]
        };
        for step in steps {
            kf_sp::sp_journal::evidence_step(root, slug, (phase, *step), "gh pr checks", 0, &url)?;
        }
        lines.push(format!(
            "fase {phase}: auto-evidencia (PR fundido, CI verde, {url})"
        ));
    }
    Ok(lines)
}

pub fn gh_pr_json(url: &str) -> Result<String, String> {
    let out = Command::new("gh")
        .args(["pr", "view", url, "--json", "state,mergedAt,files"])
        .output()
        .map_err(|e| format!("gh indisponível: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "gh pr view falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn merged_pr_url(text: &str, view: impl Fn(&str) -> Result<String, String>) -> Option<String> {
    let url = pr_url(text)?;
    let v: serde_json::Value = serde_json::from_str(&view(&url).ok()?).ok()?;
    (v.get("state").and_then(|x| x.as_str()) == Some("MERGED")).then_some(url)
}

pub fn ship_blocker(
    text: &str,
    project: &str,
    view: impl Fn(&str) -> Result<String, String>,
) -> Option<String> {
    use kf_sp::schema::{is_code_project, SHIP_OBRIGATORIO_DESDE};
    if !is_code_project(project)
        || front_value(text, "kind") == "program"
        || front_value(text, "date").as_str() < SHIP_OBRIGATORIO_DESDE
    {
        return None;
    }
    let Some(url) = pr_url(text) else {
        return Some(
            "SP de repo de código sem URL do PR em '## Report': faz /kf-ship e regista o PR".into(),
        );
    };
    let json = match view(&url) {
        Ok(j) => j,
        Err(e) => return Some(format!("PR {url} não verificável: {e}")),
    };
    let v: serde_json::Value = match serde_json::from_str(&json) {
        Ok(v) => v,
        Err(e) => return Some(format!("PR {url}: resposta ilegível ({e})")),
    };
    let state = v.get("state").and_then(|x| x.as_str()).unwrap_or("");
    let merged = v
        .get("mergedAt")
        .and_then(|x| x.as_str())
        .is_some_and(|m| !m.is_empty());
    if state == "MERGED" && merged {
        None
    } else {
        Some(format!(
            "PR {url} não está merged (estado {}): SP fica em Doing até ao merge",
            if state.is_empty() {
                "desconhecido"
            } else {
                state
            }
        ))
    }
}

pub fn register_reflect_waiver(path: &Path, lines: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    let mut text = format!("\n## Dispensa de reflect\n\n{}:\n", today());
    for l in lines {
        text.push_str(&format!("- {l}\n"));
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

fn still_doing(mut lines: Vec<String>, note: String) -> Result<(), Vec<String>> {
    lines.push(note);
    Err(lines)
}

fn state_lines(root: &Path, commit_dir: &Path, slug: &str) -> Vec<String> {
    let roots = state_roots(root, commit_dir, slug);
    let refs: Vec<&Path> = roots.iter().map(|p| p.as_path()).collect();
    clear_state(slug, &refs)
}

fn phase_gate(
    root: &Path,
    sp: &Sp,
    slug: &str,
    o: &Opts,
    missing: &[String],
) -> Result<Result<(), Vec<String>>, String> {
    if o.sem_fases.is_some() || missing.is_empty() {
        return Ok(Ok(()));
    }
    if o.auto_evidencia {
        let text = read_sp(&sp.path)?;
        let proven = auto_evidence(root, slug, &text, missing, gh_pr_json, gh_pr_checks);
        return Ok(match proven {
            Ok(_) => Ok(()),
            Err(e) => still_doing(vec![e], format!("{slug}: SP continua em Doing")),
        });
    }
    Ok(Err(vec![
        format!("faltam fases: {}", missing.join(", ")),
        phase_hints(&o.commit_dir, slug, missing),
        format!(
            "{slug}: SP continua em Doing (kf sp-journal skip --fase F --motivo M, ou --sem-fases \"motivo\")"
        ),
    ]))
}

fn record_gate(sp: &Sp, slug: &str, o: &Opts) -> Result<Result<(), Vec<String>>, String> {
    let early = faltas_texto(&read_sp(&sp.path)?, o.waiver.is_some());
    if !early.is_empty() {
        return Ok(still_doing(
            early,
            format!(
                "{slug}: sem prova/reflect/docs/decisões, SP continua em Doing, nada foi executado (registar, ou --sem-prova \"motivo\")"
            ),
        ));
    }
    let pending = reflect_pendentes(&read_sp(&sp.path)?);
    if pending.is_empty() {
        return Ok(Ok(()));
    }
    if o.sem_reflect {
        let _ = register_reflect_waiver(&sp.path, &pending);
        return Ok(Ok(()));
    }
    let mut lines =
        vec!["Reflect por resolver (patch aplicado, 'sem patch' ou backlog):".to_string()];
    lines.extend(pending.iter().map(|l| format!("  {l}")));
    Ok(still_doing(
        lines,
        format!("{slug}: SP continua em Doing (resolver as linhas, ou --sem-reflect)"),
    ))
}

fn ship_gate(sp: &Sp, slug: &str, o: &Opts) -> Result<Result<(), Vec<String>>, String> {
    let kept = || format!("{slug}: SP continua em Doing");
    if o.waiver.is_none() {
        if let Some(weak) = kf_guard::mutate::weak_marker(slug) {
            return Ok(still_doing(vec![weak], kept()));
        }
    }
    if let Some(b) = ship_blocker(&read_sp(&sp.path)?, &sp.project, gh_pr_json) {
        return Ok(still_doing(vec![b], kept()));
    }
    if o.waiver.is_none() {
        let text = read_sp(&sp.path)?;
        let lines = crate::close_proof::blockers(&o.commit_dir, sp, &text, gh_pr_json);
        if !lines.is_empty() {
            return Ok(still_doing(
                lines,
                format!("{slug}: SP continua em Doing, nada foi executado"),
            ));
        }
    }
    Ok(Ok(()))
}

fn entry_gates(
    root: &Path,
    sp: &Sp,
    slug: &str,
    o: &Opts,
    missing: &[String],
) -> Result<Result<(), Vec<String>>, String> {
    if let Err(lines) = phase_gate(root, sp, slug, o, missing)? {
        return Ok(Err(lines));
    }
    if let Err(lines) = record_gate(sp, slug, o)? {
        return Ok(Err(lines));
    }
    ship_gate(sp, slug, o)
}

fn repo_gates(
    sp: &Sp,
    slug: &str,
    o: &Opts,
    queued: bool,
    lines: Vec<String>,
) -> Result<Vec<String>, Vec<String>> {
    let mut lines = lines;
    if o.commit {
        let block = out_of_sync(&o.commit_dir, sp.project == KF_PROJECT);
        if !block.is_empty() {
            lines.push(block);
            lines.push(format!(
                "{slug}: kaizen-flow por sincronizar, SP continua em Doing"
            ));
            return Err(lines);
        }
    }
    if o.budget {
        let (rc, text) = step("context-budget", || run_budget(&o.commit_dir));
        lines.push(text);
        if rc != 0 {
            lines.push(format!(
                "{slug}: orçamento de contexto excedido, SP continua em Doing"
            ));
            return Err(lines);
        }
    }
    if o.next && queued {
        lines.push(format!(
            "{slug}: sessão da fila, --next não se aplica (o driver lança o seguinte)"
        ));
        return Err(lines);
    }
    Ok(lines)
}

fn move_out_of_doing(
    root: &Path,
    sp: &Sp,
    slug: &str,
    o: &Opts,
    queued: bool,
) -> Result<Vec<String>, String> {
    let env = Env {
        root: root.to_path_buf(),
        repo: o.commit_dir.clone(),
    };
    let project = Some(sp.project.as_str());
    if o.next {
        return Ok(vec![advance(&env, slug, project)?]);
    }
    let mut lines = vec![move_sp(&env, slug, "done", project)?];
    lines.extend(state_lines(root, &o.commit_dir, slug));
    let next = next_step(slug, &sp.project, queued);
    if !next.is_empty() {
        lines.push(next);
    }
    Ok(lines)
}

fn commit_line(slug: &str, o: &Opts, sp_text: &str) -> Result<String, String> {
    let linked = worktree_hint(&o.commit_dir, slug, None).is_some();
    let (paths, foreign) = split_owned(changed_paths(&o.commit_dir), slug, sp_text, linked);
    if paths.is_empty() && foreign.is_empty() {
        return Ok("COMMIT: nada para stage (sem alterações ou fora de repo git)".to_string());
    }
    if paths.is_empty() {
        return Ok(format!(
            "COMMIT: nada do SP para stage; alterados e não citados no SP: {}",
            foreign.join(", ")
        ));
    }
    let subject = o.msg.clone().unwrap_or_else(|| default_subject(slug));
    let file =
        write_commit(&o.commit_dir, slug, &subject, &paths, &foreign).map_err(|e| e.to_string())?;
    Ok(format!("COMMIT: {}", file.display()))
}

pub fn close(root: &Path, slug: &str, o: &Opts) -> Result<(i32, Vec<String>), String> {
    let sp = find_sp(slug, o.project.as_deref())?;
    if sp.status == "Done" {
        let mut lines = vec![format!("{slug}: SP já está Done; nada a fechar")];
        lines.extend(state_lines(root, &o.commit_dir, slug));
        return Ok((0, lines));
    }
    if sp.status != "Doing" {
        return Err(format!(
            "SP '{slug}' está em {}, não em Doing; corre kf sp-move {slug} doing",
            sp.status
        ));
    }
    let slug = sp.slug.clone();
    let missing = missing_phases(root, &o.commit_dir, &slug)?;
    if let Err(lines) = entry_gates(root, &sp, &slug, o, &missing)? {
        return Ok((1, lines));
    }
    let verified = match verify(&sp, &slug, o.tests, o.waiver.as_deref(), &o.commit_dir) {
        Ok(l) => l,
        Err((rc, l)) => return Ok((rc, l)),
    };
    let queued = in_queue_at(&slug, &home());
    let mut lines = match repo_gates(&sp, &slug, o, queued, verified) {
        Ok(l) => l,
        Err(l) => return Ok((1, l)),
    };
    if let Some(reason) = o.sem_fases.as_ref().filter(|_| !missing.is_empty()) {
        register_phase_waiver(&sp.path, reason, &missing).map_err(|e| e.to_string())?;
    }
    let sp_text = read_sp(&sp.path)?;
    lines.extend(move_out_of_doing(root, &sp, &slug, o, queued)?);
    if o.commit {
        lines.push(commit_line(&slug, o, &sp_text)?);
    }
    let merged_pr = merged_pr_url(&sp_text, gh_pr_json);
    if let Some(h) = worktree_hint(&o.commit_dir, &slug, merged_pr.as_deref()) {
        lines.push(h);
    }
    Ok((0, lines))
}

fn default_subject(slug: &str) -> String {
    let prefix = "vault: fecha ";
    let room = 72 - prefix.chars().count();
    let short: String = slug.chars().take(room).collect();
    format!("{prefix}{short}")
}

pub fn readiness(root: &Path, slug: &str, o: &Opts) -> Result<(i32, Vec<String>), String> {
    let sp = find_sp(slug, o.project.as_deref())?;
    if sp.status == "Done" {
        return Ok((
            0,
            vec![
                format!("{slug}: SP já está Done; nada a fechar"),
                "READY".to_string(),
            ],
        ));
    }
    let slug = sp.slug.clone();
    let text = read_sp(&sp.path)?;
    let mut blockers = Vec::new();
    if sp.status != "Doing" {
        blockers.push(format!("SP está em {}, não em Doing", sp.status));
    }
    if o.sem_fases.is_none() {
        let missing = missing_phases(root, &o.commit_dir, &slug)?;
        if !missing.is_empty() && o.auto_evidencia {
            blockers.extend(proven_pr(&text, gh_pr_json, gh_pr_checks).err());
        } else if !missing.is_empty() {
            blockers.push(format!("faltam fases: {}", missing.join(", ")));
        }
    }
    blockers.extend(faltas_texto(&text, o.waiver.is_some()));
    if !o.sem_reflect {
        blockers.extend(
            reflect_pendentes(&text)
                .into_iter()
                .map(|l| format!("Reflect por resolver: {l}")),
        );
    }
    if o.waiver.is_none() {
        blockers.extend(kf_guard::mutate::weak_marker(&slug));
    }
    blockers.extend(ship_blocker(&text, &sp.project, gh_pr_json));
    if o.waiver.is_none() {
        blockers.extend(crate::close_proof::blockers(
            &o.commit_dir,
            &sp,
            &text,
            gh_pr_json,
        ));
    }
    let GateRun {
        mut lines,
        results,
        blocker,
    } = gate_phase(&sp, &slug, &text, o.tests, &o.commit_dir, false);
    let gates_green = blocker.is_none();
    blockers.extend(blocker.map(|(_, message)| message));
    if gates_green && o.waiver.is_none() && requires_package(&sp) {
        match step("pacote de provas", || {
            preview_package(&sp, Some(&o.commit_dir), &results)
        }) {
            Ok(problems) => blockers.extend(problems.into_iter().map(|p| format!("PACOTE: {p}"))),
            Err(e) => blockers.push(format!("PACOTE: {e}")),
        }
    }
    if o.commit {
        let block = out_of_sync(&o.commit_dir, sp.project == KF_PROJECT);
        if !block.is_empty() {
            blockers.push(block);
        }
    }
    if o.budget {
        let (rc, report) = step("context-budget", || run_budget(&o.commit_dir));
        if rc != 0 {
            blockers.push(format!("orçamento de contexto excedido\n{report}"));
        }
    }
    if o.next && in_queue_at(&slug, &home()) {
        blockers.push("sessão da fila, --next não se aplica".to_string());
    }
    if blockers.is_empty() {
        lines.push("READY".to_string());
        return Ok((0, lines));
    }
    lines.push("BLOQUEIOS:".to_string());
    lines.extend(blockers.iter().map(|b| format!("- {b}")));
    lines.push(format!("BLOCKED: {}", blockers.len()));
    Ok((1, lines))
}

type Parsed = (PathBuf, String, Opts, bool);

fn parse(args: &[String]) -> Result<Parsed, (String, String, i32)> {
    let flag = |n: &'static str| Opt {
        nome: n,
        valor: false,
        obrigatoria: false,
    };
    let val = |n: &'static str| Opt {
        nome: n,
        valor: true,
        obrigatoria: false,
    };
    let opts = [
        val("slug"),
        val("project"),
        flag("next"),
        val("msg"),
        flag("sem-budget"),
        flag("sem-testes"),
        flag("sem-commit"),
        val("sem-prova"),
        val("sem-fases"),
        flag("auto-evidencia"),
        flag("sem-reflect"),
        val("commit-dir"),
        val("root"),
        flag("check"),
    ];
    let a = match parse_args(args, &opts, &["slug"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return Err((USAGE.to_string(), String::new(), 0)),
        Err(e) => {
            return Err((
                String::new(),
                format!("{USAGE}kf sp-fechar: error: {e}\n"),
                2,
            ))
        }
    };
    let Some(raw) = a
        .get("slug")
        .map(str::to_string)
        .or_else(|| a.posicionais.first().cloned())
    else {
        return Err((
            String::new(),
            format!(
                "{USAGE}kf sp-fechar: error: falta o slug (posicional ou --slug); ver kf sp-list\n"
            ),
            2,
        ));
    };
    if a.get("sem-fases")
        .is_some_and(|m| m.trim().is_empty() || m.starts_with("--"))
    {
        return Err((
            String::new(),
            format!("{USAGE}kf sp-fechar: error: --sem-fases exige um motivo\n"),
            2,
        ));
    }
    let explicit = a.get("root").map(PathBuf::from);
    let repo = repo_root().unwrap_or_else(|| PathBuf::from("."));
    if explicit.is_some() {
        eprintln!("aviso: --root não afeta a resolução de SPs (sempre a pasta central, KF_SP_ROOT); só afeta os caminhos de estado e o commit_dir");
    }
    let root = explicit.unwrap_or_else(|| sp_root_of(&repo));
    let slug = kf_sp::sp_summary::normalize_ref(&kf_sp::sp_resolve::central_sps(), &raw);
    let o = Opts {
        project: a.get("project").map(str::to_string),
        next: a.flag("next"),
        msg: a.get("msg").map(str::to_string),
        budget: !a.flag("sem-budget"),
        commit: !a.flag("sem-commit"),
        tests: !a.flag("sem-testes"),
        sem_fases: a.get("sem-fases").map(str::to_string),
        auto_evidencia: a.flag("auto-evidencia"),
        sem_reflect: a.flag("sem-reflect"),
        waiver: a.get("sem-prova").map(str::to_string),
        commit_dir: PathBuf::from(a.get("commit-dir").unwrap_or(".")),
    };
    Ok((root, slug, o, a.flag("check")))
}

pub fn check(args: &[String]) -> Result<Vec<String>, String> {
    let (root, slug, o, _) = parse(args).map_err(|(_, e, _)| e)?;
    preflight(
        &root,
        &slug,
        o.project.as_deref(),
        &o.commit_dir,
        o.sem_fases.is_some() || o.auto_evidencia,
        o.waiver.is_some(),
    )
}

fn update_installed_kf(slug: &str, project: Option<&str>) -> Option<String> {
    let repo = crate::self_update::default_repo();
    let closed = find_sp(slug, project).ok()?;
    if closed.project != KF_PROJECT || !repo.join(".git").exists() {
        return None;
    }
    let args = [
        "--slug".to_string(),
        "kaizenflow-close".to_string(),
        "--repo".to_string(),
        repo.display().to_string(),
    ];
    let (out, err, _) = crate::self_update::run(&args);
    Some(format!("{out}{err}").trim_end().to_string())
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let (root, slug, o, dry) = match parse(args) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let outcome = if dry {
        readiness(&root, &slug, &o)
    } else {
        close(&root, &slug, &o)
    };
    match outcome {
        Ok((rc, mut lines)) => {
            if rc == 0 && !dry {
                lines.extend(update_installed_kf(&slug, o.project.as_deref()));
            }
            (format!("{}\n", lines.join("\n")), String::new(), rc)
        }
        Err(e) => (String::new(), format!("erro: {e}\n"), 2),
    }
}

#[cfg(test)]
mod subject_tests {
    use super::default_subject;

    #[test]
    fn short_slug_is_kept() {
        assert_eq!(
            default_subject("abc-2026-12-05"),
            "vault: fecha abc-2026-12-05"
        );
    }

    #[test]
    fn long_slug_fits_72_chars() {
        let s = default_subject(&"a".repeat(120));
        assert_eq!(s.chars().count(), 72);
        assert!(s.starts_with("vault: fecha a"));
    }

    #[test]
    fn multibyte_slug_is_cut_on_char_boundary() {
        let s = default_subject(&"ã".repeat(100));
        assert_eq!(s.chars().count(), 72);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn unreadable_sp_is_reported_not_defaulted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("sp.md");
        std::fs::write(&f, "---\nslug: s\nmichi_modelo: simples\n---\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
        let e = read_sp(&f).unwrap_err();
        assert!(e.contains("sp.md"), "erro nomeia o ficheiro: {e}");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    #[test]
    fn state_roots_include_main_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        kf_test::git(dir, &["init", "-b", "master"]);
        kf_test::git(dir, &["config", "user.email", "t@t"]);
        kf_test::git(dir, &["config", "user.name", "t"]);
        std::fs::write(dir.join("f.md"), "x").unwrap();
        kf_test::git(dir, &["add", "f.md"]);
        kf_test::git(dir, &["commit", "-m", "init"]);
        let wt = dir.join("wt");
        kf_test::git(
            dir,
            &["worktree", "add", "-b", "agent/x", wt.to_str().unwrap()],
        );

        let roots = state_roots(&wt, dir, "x");
        assert!(roots.contains(&wt));
        assert!(roots.iter().any(|r| r == dir));
    }

    #[test]
    fn state_roots_include_slug_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        kf_test::git(dir, &["init", "-b", "master"]);
        kf_test::git(dir, &["config", "user.email", "t@t"]);
        kf_test::git(dir, &["config", "user.name", "t"]);
        std::fs::write(dir.join("f.md"), "x").unwrap();
        kf_test::git(dir, &["add", "f.md"]);
        kf_test::git(dir, &["commit", "-m", "init"]);
        let wt = dir.join("wt");
        kf_test::git(
            dir,
            &["worktree", "add", "-b", "agent/x", wt.to_str().unwrap()],
        );
        kf_test::git(dir, &["config", "sbwt.x.slug", "proj-x-2026-12-14"]);

        let roots = state_roots(dir, dir, "proj-x-2026-12-14");
        assert!(roots.contains(&wt));
    }
}

#[cfg(test)]
mod ship_tests {
    use super::*;

    const HEAD: &str = "---\nproject: kaizen-flow\ndate: 2026-12-20\n---\n# x\n\n## Report\n";

    fn ok(_: &str) -> Result<String, String> {
        Ok(r#"{"state":"MERGED","mergedAt":"2026-12-20T10:00:00Z"}"#.into())
    }

    #[test]
    fn merged_pr_passes() {
        let t = format!("{HEAD}PR https://github.com/o/r/pull/7\n");
        assert_eq!(ship_blocker(&t, "kaizen-flow", ok), None);
    }

    #[test]
    fn missing_pr_blocks() {
        assert!(ship_blocker(HEAD, "kaizen-flow", ok)
            .unwrap()
            .contains("sem URL do PR"));
    }

    #[test]
    fn open_and_closed_pr_block() {
        let t = format!("{HEAD}https://github.com/o/r/pull/7\n");
        for st in ["OPEN", "CLOSED"] {
            let v = move |_: &str| Ok(format!(r#"{{"state":"{st}","mergedAt":null}}"#));
            assert!(ship_blocker(&t, "kaizen-flow", v).unwrap().contains(st));
        }
    }

    #[test]
    fn gh_failure_blocks() {
        let t = format!("{HEAD}https://github.com/o/r/pull/7\n");
        let v = |_: &str| Err("boom".to_string());
        assert!(ship_blocker(&t, "kaizen-flow", v).unwrap().contains("boom"));
    }

    #[test]
    fn non_code_old_and_program_are_exempt() {
        let t = HEAD.to_string();
        assert_eq!(ship_blocker(&t, "demo", ok), None);
        let old = t.replace("2026-12-20", "2026-12-01");
        assert_eq!(ship_blocker(&old, "kaizen-flow", ok), None);
        let prog = t.replace("date:", "kind: program\ndate:");
        assert_eq!(ship_blocker(&prog, "kaizen-flow", ok), None);
    }
}

#[cfg(test)]
mod changed_paths_tests {
    use super::*;

    #[test]
    fn plans_and_commit_files_are_never_listed() {
        let dir = std::env::temp_dir().join(format!("kf-changed-paths-{}", std::process::id()));
        let plans = dir.join("plans/_draft");
        std::fs::create_dir_all(&plans).unwrap();
        assert!(kf_test::git_command_in(&dir)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success());
        std::fs::write(plans.join("_PLAN_x.md"), "a").unwrap();
        std::fs::write(dir.join("COMMIT_x.md"), "a").unwrap();
        std::fs::write(dir.join("notes.md"), "a").unwrap();
        let found = changed_paths(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, vec!["notes.md".to_string()]);
    }
}
