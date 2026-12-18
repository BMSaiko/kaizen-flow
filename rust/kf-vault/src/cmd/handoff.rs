use crate::cmd::handoff_pane::{self as pane, err, HandoffError, Inspect, Io, RealIo, Res, Timing};
use crate::loop_state;
use crate::modelos;
use crate::root;
use kf_config as config;
use kf_orq::sp_progresso;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_AGE_DAYS: f64 = 7.0;
pub const DEFAULT_SLUG: &str = "conversa";
pub const PI_ROLE: &str = "michi-exec";
pub const CLAIMED_SUFFIX: &str = ".claimed";
pub const FORMAT_V2_LINE: &str = "format: 2";
pub const CLAIM_TIMEOUT_SECS: f64 = 60.0;

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed regex is valid")
}

pub(crate) fn has_verify_block(body: &str) -> bool {
    body.lines().any(|l| l.starts_with("## Verify"))
}

pub(crate) fn validate_v2(body: &str) -> Res<()> {
    let required: [(&str, &str); 4] = [
        ("SP", r"(?im)^\s*[-*]?\s*\**\s*SP\**\s*:\s*\S"),
        ("Fase", r"(?im)^\s*[-*]?\s*\**\s*Fase\**\s*:\s*\S"),
        (
            "Próximo comando",
            r"(?im)^\s*[-*]?\s*\**\s*Próximo (?:comando|passo)\**\s*:\s*\S",
        ),
        (
            "Jobs em fundo",
            r"(?im)^\s*[-*]?\s*\**\s*Jobs em fundo\**\s*:\s*\S",
        ),
    ];
    for (name, pattern) in required {
        if !rx(pattern).is_match(body) {
            return err(format!("handoff v2 sem o campo obrigatório {name}"));
        }
    }
    if verify_assertions(body).is_empty() {
        return err("handoff v2 sem bloco ## Verify com asserções");
    }
    Ok(())
}

pub(crate) struct Stamp {
    pub file: String,
    pub iso: String,
    pub human: String,
}

pub(crate) fn local_format(epoch: i64, fmt: &str) -> String {
    Command::new("date")
        .args(["-d", &format!("@{epoch}"), &format!("+{fmt}")])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub(crate) fn stamp(epoch: i64) -> Stamp {
    Stamp {
        file: local_format(epoch, "%Y-%m-%d-%H%M"),
        iso: local_format(epoch, "%Y-%m-%dT%H:%M:%S"),
        human: local_format(epoch, "%Y-%m-%d %H:%M"),
    }
}

pub(crate) fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending && !out.is_empty() {
                out.push('-');
            }
            pending = false;
            out.push(c);
        } else {
            pending = true;
        }
    }
    if out.is_empty() {
        DEFAULT_SLUG.to_string()
    } else {
        out
    }
}

fn is_handoff_file(p: &Path) -> bool {
    match p.extension().and_then(|x| x.to_str()) {
        Some("md") => true,
        Some("claimed") => p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(&format!(".md{CLAIMED_SUFFIX}"))),
        _ => false,
    }
}

pub fn cleanup(folder: &Path, keep: Option<&Path>, max_age_days: f64, now: f64) {
    let cutoff = now - max_age_days * 86400.0;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let keep = keep.and_then(|k| std::fs::canonicalize(k).ok());
    for e in entries.flatten() {
        let p = e.path();
        if !is_handoff_file(&p) {
            continue;
        }
        if let (Some(k), Ok(c)) = (&keep, std::fs::canonicalize(&p)) {
            if *k == c {
                continue;
            }
        }
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let m = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(f64::MAX);
        if m < cutoff {
            let _ = std::fs::remove_file(&p);
        }
    }
}

pub(crate) fn write(
    folder: &Path,
    body: &str,
    slug: &str,
    st: &Stamp,
    loops: &str,
    now: f64,
) -> Res<PathBuf> {
    sp_progresso::check_delta(body).map_err(HandoffError)?;
    std::fs::create_dir_all(folder).map_err(|e| HandoffError(e.to_string()))?;
    let slug = slugify(slug);
    let path = folder.join(format!("{}-{slug}.md", st.file));
    let format = if has_verify_block(body) {
        format!("{FORMAT_V2_LINE}\n")
    } else {
        String::new()
    };
    let head = format!("---\ntype: handoff\ncreated: {}\n{format}---\n", st.iso);
    let clean = body.replace("\r\n", "\n");
    let mut text = format!(
        "{head}# Handoff {} ({slug})\n\n{}\n",
        st.human,
        clean.trim_matches('\n')
    );
    if !loops.is_empty() {
        text.push_str(&format!("\n{loops}\n"));
    }
    std::fs::write(&path, text.as_bytes()).map_err(|e| HandoffError(e.to_string()))?;
    cleanup(folder, Some(&path), MAX_AGE_DAYS, now);
    Ok(path)
}

pub fn check(path: &Path) -> Res<PathBuf> {
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str());
    if !is_handoff_file(path) || parent != Some("handoffs") {
        return err(format!(
            "não é um ficheiro de handoff (esperado handoffs/*.md): {}",
            path.display()
        ));
    }
    if !path.is_file() {
        return err(format!("o handoff não existe: {}", path.display()));
    }
    Ok(path.to_path_buf())
}

pub fn claim(path: &Path, iso: &str) -> Res<PathBuf> {
    let path = check(path)?;
    let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", path.display()));
    std::fs::rename(&path, &claimed)
        .map_err(|e| HandoffError(format!("claim falhou em {}: {e}", path.display())))?;
    let bytes = std::fs::read(&claimed).map_err(|e| HandoffError(e.to_string()))?;
    let mut text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    if let Some(pos) = text.find("\n---\n") {
        text.insert_str(pos + 1, &format!("claimed: {iso}\n"));
        std::fs::write(&claimed, text.as_bytes()).map_err(|e| HandoffError(e.to_string()))?;
    }
    Ok(claimed)
}

#[derive(Default)]
pub(crate) struct VerifyReport {
    pub checked: usize,
    pub failures: Vec<String>,
}

pub(crate) fn verify_assertions(text: &str) -> Vec<String> {
    let mut in_block = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("## Verify") {
            in_block = true;
            continue;
        }
        if in_block && line.starts_with("## ") {
            break;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            if in_block {
                out.push(rest.trim().to_string());
            }
        }
    }
    out
}

pub(crate) fn proc_cmdline(pid: i64) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
        .unwrap_or_default()
        .replace('\0', " ")
        .trim()
        .to_string()
}

pub(crate) fn run_job_assertion(a: &str) -> Result<(), String> {
    let mut pid: Option<i64> = None;
    let mut cmd: Option<String> = None;
    let mut log: Option<String> = None;
    for tok in a.split_whitespace() {
        if let Some(v) = tok.strip_prefix("pid=") {
            pid = v.parse::<i64>().ok();
        } else if let Some(v) = tok.strip_prefix("cmd=") {
            cmd = Some(v.to_string());
        } else if let Some(v) = tok.strip_prefix("log=") {
            log = Some(v.to_string());
        }
    }
    let (Some(pid), Some(log)) = (pid, log) else {
        return Err(format!(
            "asserção job malformada (pid= e log= obrigatórios): job {a}"
        ));
    };
    if !Path::new(&format!("/proc/{pid}")).exists() {
        return Err(format!("job morto: pid {pid}"));
    }
    if let Some(c) = &cmd {
        let cl = proc_cmdline(pid);
        if !cl.contains(c.as_str()) {
            return Err(format!(
                "job pid {pid} não corresponde a '{c}' (cmdline: {cl})"
            ));
        }
    }
    let lp = Path::new(&log);
    if !lp.exists() {
        return Err(format!("log em falta: {log}"));
    }
    if std::fs::metadata(lp).map(|m| m.len()).unwrap_or(0) == 0 {
        return Err(format!("log vazio: {log}"));
    }
    Ok(())
}

pub(crate) fn run_assertion(a: &str) -> Result<(), String> {
    if let Some(p) = a.strip_prefix("file: ") {
        if Path::new(p.trim()).exists() {
            Ok(())
        } else {
            Err(format!("file em falta: {}", p.trim()))
        }
    } else if let Some(rest) = a.strip_prefix("job: ") {
        run_job_assertion(rest)
    } else {
        Err(format!("asserção desconhecida: {a}"))
    }
}

pub(crate) fn verify(path: &Path) -> Res<VerifyReport> {
    let path = check(path)?;
    let bytes = std::fs::read(&path).map_err(|e| HandoffError(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    let assertions = verify_assertions(&text);
    if assertions.is_empty() {
        eprintln!(
            "aviso: handoff sem bloco Verify (formato v1): {}",
            path.display()
        );
        return Ok(VerifyReport::default());
    }
    let mut report = VerifyReport {
        checked: assertions.len(),
        failures: Vec::new(),
    };
    for a in &assertions {
        if let Err(e) = run_assertion(a) {
            report.failures.push(e);
        }
    }
    Ok(report)
}

pub(crate) fn wait_claim(
    path: &Path,
    timeout: f64,
    sleep: &mut dyn FnMut(f64),
    now: &dyn Fn() -> f64,
) -> Res<()> {
    check(path)?;
    let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", path.display()));
    let start = now();
    loop {
        if claimed.exists() || !path.exists() {
            return Ok(());
        }
        if now() - start >= timeout {
            return err(format!(
                "handoff não reclamado em {:.0}s: {}",
                timeout,
                path.display()
            ));
        }
        sleep(1.0);
    }
}

pub(crate) fn alert(text: &str, log: &Path) {
    eprintln!("handoff: {text}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        use std::io::Write;
        let _ = writeln!(f, "handoff: {text}");
    }
}

pub fn consume(path: &Path, out: &mut dyn FnMut(&str) -> std::io::Result<()>) -> Res<()> {
    let path = check(path)?;
    let epoch = crate::tempo::agora();
    let claimed = if path.to_string_lossy().ends_with(CLAIMED_SUFFIX) {
        path.to_path_buf()
    } else {
        claim(&path, &crate::tempo::iso_z(epoch))?
    };
    let bytes = std::fs::read(&claimed).map_err(|e| HandoffError(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    if let Err(e) = out(&text) {
        let _ = std::fs::rename(&claimed, &path);
        return Err(HandoffError(e.to_string()));
    }
    let report = verify(&claimed)?;
    if !report.failures.is_empty() {
        return err(format!(
            "verify falhou ({} de {} asserções): {}",
            report.failures.len(),
            report.checked,
            report.failures.join("; ")
        ));
    }
    std::fs::remove_file(&claimed).map_err(|e| HandoffError(e.to_string()))
}

pub(crate) fn continuation_prompt(path: &str) -> String {
    format!(
        "Continua a conversa anterior: corre `kf handoff --consume \"{path}\"` (lê o handoff e só depois o apaga) e segue o Próximo passo."
    )
}

pub(crate) fn clear_command(agent: &str) -> &'static str {
    let _ = agent;
    "/new"
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn send(
    io: &mut dyn Io,
    text: &str,
    pane_id: &str,
    backend: &str,
    agent: &str,
    t: &Timing,
    inspect: &Inspect,
    confirm: bool,
) -> Res<()> {
    let lines = vec![clear_command(agent).to_string(), text.to_string()];
    pane::send_commands(io, &lines, pane_id, backend, t, inspect, confirm)
}

pub type Spawn<'a> = &'a mut dyn FnMut(&[String], &[(String, String)]) -> Res<Vec<String>>;

#[allow(clippy::too_many_arguments)]
pub fn launch(
    io: &mut dyn Io,
    path: &str,
    pane_arg: Option<&str>,
    env: &HashMap<String, String>,
    backend: Option<&str>,
    agent: &str,
    copy: &mut dyn FnMut(&str) -> std::io::Result<()>,
    spawn: Spawn,
    out: &mut dyn FnMut(&str),
) -> Res<Option<Vec<String>>> {
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_backend(env),
    };
    let pane_arg = pane_arg.map(str::to_string).or(found);
    let prompt = continuation_prompt(path);
    if backend == "clipboard" {
        match copy(&prompt) {
            Ok(()) => out(&format!("copiado: {prompt}")),
            Err(_) => out(&format!("colar na sessão nova: {prompt}")),
        }
        return Ok(None);
    }
    let agent_args: Vec<String> = if agent != "claude" {
        vec!["--agent".into(), agent.into()]
    } else {
        vec![]
    };
    if backend != "wezterm" {
        let id = pane_arg.ok_or_else(|| {
            HandoffError(format!(
                "{} não definido",
                pane::pane_env_name(Some(&backend))
            ))
        })?;
        pane::text_argv(&backend, &id, &prompt)?;
        let mut args = vec![
            "--send".to_string(),
            path.to_string(),
            "--pane".into(),
            id,
            "--backend".into(),
            backend,
        ];
        args.extend(agent_args);
        return spawn(&args, &[]).map(Some);
    }
    let id = match pane_arg {
        Some(p) => p,
        None => pane::pane_id(env, None)?,
    };
    pane::send_argv(&id, &prompt)?;
    let Some(sock) = pane::live_socket(env, io, None) else {
        return err(format!(
            "nenhum GUI do WezTerm vivo: retoma à mão numa sessão nova com `kf handoff --consume \"{path}\"`"
        ));
    };
    let new_env = pane::socket_env(&sock);
    pane::pane_exists(io, &id, &new_env, Some(path))?;
    let mut args = vec![
        "--send".to_string(),
        path.to_string(),
        "--pane".into(),
        id,
        "--socket".into(),
        sock,
    ];
    args.extend(agent_args);
    spawn(&args, &new_env).map(Some)
}

pub fn dry_run(
    path: &str,
    pane_arg: Option<&str>,
    backend: Option<&str>,
    agent: &str,
    env: &HashMap<String, String>,
) -> Res<Vec<String>> {
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_backend(env),
    };
    if backend == "clipboard" {
        return Ok(vec![format!("clipboard: {}", continuation_prompt(path))]);
    }
    let id = match pane_arg.map(str::to_string).or(found) {
        Some(p) => p,
        None => pane::pane_id(env, None)?,
    };
    let mut lines = Vec::new();
    for text in [clear_command(agent).to_string(), continuation_prompt(path)] {
        lines.push(pane::quote(&pane::text_argv(&backend, &id, &text)?));
        lines.push(pane::quote(&pane::key_argv(&backend, &id)?));
    }
    Ok(lines)
}

pub fn default_dir() -> PathBuf {
    let repo = root::vault_root();
    let cfg = config::ler(&repo);
    repo.join(config::sp_root(&cfg)).join("handoffs")
}

pub(crate) fn central_sps_dir() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local/share/kaizen-flow/sps"))
}

fn walkable(name: &str) -> bool {
    !name.starts_with('.') && name != "node_modules" && name != "target"
}

pub(crate) fn find_sp_file(dir: &Path, slug: &str) -> Option<PathBuf> {
    let name = format!("{slug}.md");
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() {
                if p.file_name().and_then(|n| n.to_str()).is_some_and(walkable) {
                    stack.push(p);
                }
            } else if p.file_name().and_then(|n| n.to_str()) == Some(name.as_str()) {
                return Some(p);
            }
        }
    }
    None
}

fn is_sp_doing(dir: &Path) -> bool {
    let parent_sp = dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("sp");
    parent_sp || dir.to_string_lossy().contains("/sps/")
}

pub(crate) fn latest_doing_sp(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(PathBuf, f64)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if !ft.is_dir() {
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !walkable(name) {
                continue;
            }
            if name == "Doing" && is_sp_doing(&p) {
                if let Ok(sub) = std::fs::read_dir(&p) {
                    for f in sub.flatten() {
                        let fp = f.path();
                        if fp.extension().and_then(|x| x.to_str()) != Some("md") {
                            continue;
                        }
                        let m = f
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs_f64())
                            .unwrap_or(0.0);
                        if best.as_ref().is_none_or(|(_, bm)| m > *bm) {
                            best = Some((fp, m));
                        }
                    }
                }
            }
            stack.push(p);
        }
    }
    best.map(|(p, _)| p)
}

pub(crate) fn last_section(text: &str, prefix: &str) -> Option<String> {
    let mut found: Option<String> = None;
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("## ") {
            if let Some(s) = current.take() {
                if s.starts_with(prefix) {
                    found = Some(s);
                }
            }
            current = Some(format!("{line}\n"));
        } else if let Some(s) = current.as_mut() {
            s.push_str(line);
            s.push('\n');
        }
    }
    if let Some(s) = current {
        if s.starts_with(prefix) {
            found = Some(s);
        }
    }
    found
}

pub(crate) fn frontmatter_field(text: &str, key: &str) -> Option<String> {
    let mut in_fm = false;
    for line in text.lines() {
        if line.trim() == "---" {
            if in_fm {
                break;
            }
            in_fm = true;
            continue;
        }
        if in_fm {
            if let Some(v) = line.strip_prefix(&format!("{key}:")) {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn precompact_body(sp_text: &str, sp_path: &Path) -> String {
    let slug = frontmatter_field(sp_text, "slug").unwrap_or_else(|| {
        sp_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let progress = last_section(sp_text, "## Progresso");
    let fase = progress.as_deref().and_then(|s| {
        rx(r"(?im)^\s*[-*]?\s*\**Fase\**\s*:\s*(\S+)")
            .captures(s)
            .map(|c| c[1].to_string())
    });
    let mut body = format!(
        "**SP**: {slug}\n**Fase**: {}\n**Próximo comando**: kf sp-estado {slug}\n**Jobs em fundo**: nenhum\n\n**Estado**\n- PreCompact: a sessão atingiu o limiar de contexto (~70%)\n",
        fase.unwrap_or_else(|| "(sem progresso registado)".into())
    );
    if let Some(p) = &progress {
        for line in p.lines().skip(1) {
            let t = line.trim().trim_start_matches("- ").trim();
            if !t.is_empty() {
                body.push_str(&format!("- {t}\n"));
            }
        }
    }
    if let Some(u) = last_section(sp_text, "## Último passo") {
        let t: Vec<&str> = u
            .lines()
            .skip(1)
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if !t.is_empty() {
            body.push_str(&format!("- Último passo: {}\n", t.join(" ")));
        }
    }
    body.push_str(&format!("\n## Verify\n- file: {}\n", sp_path.display()));
    body
}

fn resolve_stub(path: &Path) -> PathBuf {
    let Ok(text) = std::fs::read_to_string(path) else {
        return path.to_path_buf();
    };
    let slug = frontmatter_field(&text, "slug").unwrap_or_default();
    let status = frontmatter_field(&text, "status").unwrap_or_default();
    if slug.is_empty() || status.is_empty() {
        return path.to_path_buf();
    }
    kf_sp::sp_resolve::stub_real(path, &status, &slug).unwrap_or_else(|| path.to_path_buf())
}

pub(crate) fn precompact_run(dir: &Path, slug: Option<&str>, handoffs: &Path) -> Res<PathBuf> {
    let slug = slug.map(str::trim).filter(|s| !s.is_empty());
    let sp_path = match slug {
        Some(s) => {
            find_sp_file(dir, s).or_else(|| central_sps_dir().and_then(|c| find_sp_file(&c, s)))
        }
        None => {
            latest_doing_sp(dir).or_else(|| central_sps_dir().and_then(|c| latest_doing_sp(&c)))
        }
    };
    let sp_path =
        sp_path.ok_or_else(|| HandoffError("SP não encontrado para --precompact".into()))?;
    let sp_path = resolve_stub(&sp_path);
    let text = std::fs::read_to_string(&sp_path).map_err(|e| HandoffError(e.to_string()))?;
    let body = precompact_body(&text, &sp_path);
    let slug = frontmatter_field(&text, "slug").unwrap_or_else(|| {
        sp_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let epoch = crate::tempo::agora();
    write(handoffs, &body, &slug, &stamp(epoch), "", now_epoch())
}

#[derive(Default)]
struct Args {
    write: bool,
    launch: Option<String>,
    consume: Option<String>,
    claim: Option<String>,
    verify: Option<String>,
    wait: Option<String>,
    send: Option<String>,
    slug: String,
    file: Option<String>,
    pane: Option<String>,
    backend: Option<String>,
    agent: Option<String>,
    socket: Option<String>,
    dry_run: bool,
    auto: bool,
    dir: Option<String>,
    precompact: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut modes = 0;
    let mut i = 0;
    let value = |i: &mut usize, flag: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .ok_or_else(|| format!("{flag} exige um valor"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--write" => {
                a.write = true;
                modes += 1;
            }
            "--launch" => {
                a.launch = Some(value(&mut i, "--launch")?);
                modes += 1;
            }
            "--consume" => {
                a.consume = Some(value(&mut i, "--consume")?);
                modes += 1;
            }
            "--claim" => {
                a.claim = Some(value(&mut i, "--claim")?);
                modes += 1;
            }
            "--verify" => {
                a.verify = Some(value(&mut i, "--verify")?);
                modes += 1;
            }
            "--wait" => {
                a.wait = Some(value(&mut i, "--wait")?);
                modes += 1;
            }
            "--send" => {
                a.send = Some(value(&mut i, "--send")?);
                modes += 1;
            }
            "--precompact" => {
                a.precompact = true;
                modes += 1;
            }
            "--slug" => a.slug = value(&mut i, "--slug")?,
            "--file" => a.file = Some(value(&mut i, "--file")?),
            "--pane" => a.pane = Some(value(&mut i, "--pane")?),
            "--backend" => {
                let v = value(&mut i, "--backend")?;
                if !["wezterm", "tmux", "herdr", "clipboard"].contains(&v.as_str()) {
                    return Err(format!("--backend inválido: {v}"));
                }
                a.backend = Some(v);
            }
            "--agent" => {
                let v = value(&mut i, "--agent")?;
                if !["claude", "pi"].contains(&v.as_str()) {
                    return Err(format!("--agent inválido: {v}"));
                }
                a.agent = Some(v);
            }
            "--socket" => a.socket = Some(value(&mut i, "--socket")?),
            "--dir" => a.dir = Some(value(&mut i, "--dir")?),
            "--dry-run" => a.dry_run = true,
            "--auto" => a.auto = true,
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    if modes != 1 {
        return Err(
            "exactamente um de --write, --launch, --consume, --claim, --verify, --wait, --precompact".into(),
        );
    }
    Ok(a)
}

pub const HELP: &str = "kf handoff --write --slug <slug> --file <body.md> | --launch <file> [--auto] [--dry-run] [--pane P] [--backend B] [--agent claude|pi] | --consume <file> | --claim <file> | --verify <file> | --precompact [--slug <slug>]";

fn now_epoch() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn pi_check() -> Res<()> {
    let data = modelos::load(&modelos::default_path()).map_err(HandoffError)?;
    let env = |k: &str| std::env::var(k).ok();
    modelos::pi_cmd(&data, PI_ROLE, &env)
        .map(|_| ())
        .map_err(HandoffError)
}

fn real_spawn(args: &[String], env: &[(String, String)]) -> Res<Vec<String>> {
    pane::launch_detached(args, env)
}

fn execute(a: Args) -> Res<()> {
    let env = pane::process_env();
    let agent = a
        .agent
        .clone()
        .unwrap_or_else(|| pane::pane_agent(&env).to_string());
    if a.auto && a.launch.is_none() {
        return err("--auto só com --launch");
    }
    if a.write {
        let file = a
            .file
            .as_deref()
            .ok_or_else(|| HandoffError("--write exige --file".into()))?;
        let body = std::fs::read_to_string(file).map_err(|e| HandoffError(e.to_string()))?;
        if has_verify_block(&body) {
            validate_v2(&body)?;
        }
        let epoch = crate::tempo::agora();
        let loops = loop_state::handoff_block(None, epoch, None);
        let dir = a.dir.map(PathBuf::from).unwrap_or_else(default_dir);
        let path = write(&dir, &body, &a.slug, &stamp(epoch), &loops, now_epoch())?;
        println!("{}", path.display());
        return Ok(());
    }
    if a.precompact {
        let search = a
            .dir
            .clone()
            .map(PathBuf::from)
            .unwrap_or_else(root::vault_root);
        let handoffs = default_dir();
        let path = precompact_run(&search, Some(&a.slug), &handoffs)?;
        println!("{}", path.display());
        return Ok(());
    }
    if let Some(p) = &a.claim {
        let epoch = crate::tempo::agora();
        let claimed = claim(Path::new(p), &crate::tempo::iso_z(epoch))?;
        println!("{}", claimed.display());
        return Ok(());
    }
    if let Some(p) = &a.verify {
        let report = verify(Path::new(p))?;
        if report.failures.is_empty() {
            println!("verify ok: {} asserções", report.checked);
            return Ok(());
        }
        for f in &report.failures {
            eprintln!("verify: {f}");
        }
        return err(format!(
            "verify falhou: {} de {} asserções",
            report.failures.len(),
            report.checked
        ));
    }
    if let Some(p) = &a.wait {
        let path = check(Path::new(p))?;
        let log = std::env::temp_dir().join("handoff-wait.log");
        let result = wait_claim(
            &path,
            CLAIM_TIMEOUT_SECS,
            &mut |s| std::thread::sleep(std::time::Duration::from_secs_f64(s)),
            &now_epoch,
        );
        match result {
            Ok(()) => {
                println!("claim em tempo: {}", path.display());
                return Ok(());
            }
            Err(e) => {
                alert(&e.0, &log);
                return Err(e);
            }
        }
    } else if let Some(p) = &a.consume {
        let mut out = |t: &str| {
            use std::io::Write;
            let mut so = std::io::stdout();
            so.write_all(t.as_bytes())?;
            so.flush()
        };
        let result = consume(Path::new(p), &mut out);
        if result.is_ok() {
            kf_core::pending_handoff::clear_file(&crate::loops::base_dir(None), p);
        }
        return result;
    }
    if let Some(p) = &a.send {
        if let Some(sock) = &a.socket {
            std::env::set_var("WEZTERM_UNIX_SOCKET", sock);
        }
        let backend = a.backend.clone().unwrap_or_else(|| "wezterm".into());
        let id = match a.pane.clone() {
            Some(x) => x,
            None => pane::pane_id(&env, None)?,
        };
        let inspect = if backend == "wezterm" {
            Inspect::CheckPrompt
        } else {
            Inspect::ClearPrompt
        };
        return send(
            &mut RealIo,
            &continuation_prompt(p),
            &id,
            &backend,
            &agent,
            &Timing::default(),
            &inspect,
            true,
        );
    }
    let path = a.launch.clone().unwrap_or_default();
    if agent == "pi" {
        pi_check()?;
    }
    if a.auto {
        check(Path::new(&path))?;
    }
    if a.dry_run {
        for line in dry_run(&path, a.pane.as_deref(), a.backend.as_deref(), &agent, &env)? {
            println!("{line}");
        }
        return Ok(());
    }
    let mut copy = |t: &str| pane::copy_text(t);
    let mut spawn = real_spawn;
    let mut out = |t: &str| println!("{t}");
    let launched = launch(
        &mut RealIo,
        &path,
        a.pane.as_deref(),
        &env,
        a.backend.as_deref(),
        &agent,
        &mut copy,
        &mut spawn,
        &mut out,
    )?;
    let _ = pane::launch_detached_sub(
        "handoff",
        &["--wait".into(), path.clone()],
        &pane::process_env().into_iter().collect::<Vec<_>>(),
    );
    if launched.is_some() {
        println!(
            "a continuar neste painel em {:.0}s: {} e a leitura de {path}",
            pane::SEND_DELAY,
            clear_command(&agent)
        );
    }
    Ok(())
}

pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|x| x == "--help" || x == "-h") {
        println!("{HELP}");
        return 0;
    }
    let parsed = match parse(args) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{HELP}\nerro: {e}");
            return 2;
        }
    };
    match execute(parsed) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erro: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff_pane::tests::Fake;

    const BODY: &str = "**Feito**\n- a\n\n**Por fazer**\n- b\n\n**Próximo passo**\nc\n";

    const BODY_V2: &str = "**SP**: kaizenflow-x\n**Fase**: da\n**Próximo comando**: cargo test\n**Jobs em fundo**: nenhum\n\n**Estado**\n- a\n\n## Verify\n- file: /tmp/x\n";

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-ho-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn st(file: &str) -> Stamp {
        Stamp {
            file: file.into(),
            iso: "2026-10-18T09:05:00".into(),
            human: "2026-10-18 09:05".into(),
        }
    }

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn set_age(p: &Path, days: u64) {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86400);
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn write_names_file_with_date_time_slug() {
        let d = dir("name");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "Conversa Livre!",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        assert_eq!(p.file_name().unwrap(), "2026-10-18-0905-conversa-livre.md");
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.starts_with("---\n")
                && text.contains("type: handoff")
                && text.contains("**Próximo passo**")
        );
        assert!(text.contains("# Handoff 2026-10-18 09:05 (conversa-livre)"));
    }

    #[test]
    fn write_empty_slug_uses_default() {
        let d = dir("slug");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        assert_eq!(p.file_name().unwrap(), "2026-10-18-0905-conversa.md");
    }

    #[test]
    fn write_keeps_new_and_recent_files() {
        let d = dir("keep").join("handoffs");
        let a = write(&d, BODY, "a", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let b = write(&d, BODY, "b", &st("2026-10-18-0906"), "", now_epoch()).unwrap();
        assert!(a.exists() && b.exists());
    }

    #[test]
    fn write_cleans_only_old_md() {
        let d = dir("clean").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let (old, fresh, other) = (d.join("velho.md"), d.join("novo.md"), d.join("notas.txt"));
        for f in [&old, &fresh, &other] {
            std::fs::write(f, "x").unwrap();
        }
        set_age(&old, 8);
        set_age(&other, 8);
        write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        assert!(!old.exists() && fresh.exists() && other.exists());
    }

    #[test]
    fn write_rejects_long_handoff() {
        let d = dir("long");
        let body = "linha\n".repeat(61);
        let e = write(&d.join("handoffs"), &body, "z", &st("x"), "", now_epoch()).unwrap_err();
        assert!(e.0.contains("linhas"));
    }

    #[test]
    fn write_accepts_60_lines_and_rejects_copied_section() {
        let d = dir("lines");
        write(
            &d.join("h"),
            &"linha\n".repeat(60),
            "z",
            &st("x"),
            "",
            now_epoch(),
        )
        .unwrap();
        let e = write(
            &d.join("h"),
            "## 3. Objective\nx\n",
            "z",
            &st("y"),
            "",
            now_epoch(),
        )
        .unwrap_err();
        assert!(e.0.contains("repete uma secção do SP"));
    }

    #[test]
    fn write_appends_loops_block_outside_limit() {
        let d = dir("loops");
        let p = write(
            &d.join("h"),
            BODY,
            "a",
            &st("x"),
            "## Loops ativos\n- /ronda",
            now_epoch(),
        )
        .unwrap();
        assert!(std::fs::read_to_string(p)
            .unwrap()
            .contains("## Loops ativos"));
    }

    #[test]
    fn loops_block_only_for_own_session() {
        let base = dir("loopstate");
        let now = crate::tempo::agora();
        loop_state::set_state(
            "ronda",
            now + 3600,
            Some(&base),
            &[
                ("perm", crate::json::Json::Str("SB: commit,merge".into())),
                ("sessao", crate::json::Json::Str("dono".into())),
                ("pid", crate::json::Json::Int(999_999_991)),
            ],
        )
        .unwrap();
        assert_eq!(
            loop_state::handoff_block(Some(&base), now, Some(Some("alheia"))),
            ""
        );
        let own = loop_state::handoff_block(Some(&base), now, Some(Some("dono")));
        assert!(
            own.contains("## Loops ativos")
                && own.contains("/ronda")
                && own.contains("SB: commit,merge")
        );
    }

    #[test]
    fn consume_prints_then_deletes() {
        let d = dir("consume").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let mut seen = Vec::new();
        consume(&p, &mut |t| {
            seen.push((t.to_string(), claimed.exists()));
            Ok(())
        })
        .unwrap();
        assert!(seen[0].0.contains("**Próximo passo**") && seen[0].1);
        assert!(!p.exists() && !claimed.exists());
    }

    #[test]
    fn claim_renames_to_claimed_and_records_timestamp() {
        let d = dir("claim").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = claim(&p, "2026-10-18T09:05:00").unwrap();
        assert_eq!(claimed.file_name().unwrap(), "2026-10-18-0905-z.md.claimed");
        assert!(!p.exists());
        let text = std::fs::read_to_string(&claimed).unwrap();
        assert!(text.contains("claimed: 2026-10-18T09:05:00"));
    }

    #[test]
    fn claim_twice_fails_second() {
        let d = dir("claim2").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        claim(&p, "2026-10-18T09:05:00").unwrap();
        let e = claim(&p, "2026-10-18T09:06:00").unwrap_err();
        assert!(e.0.contains("claim"));
    }

    #[test]
    fn claim_missing_file_fails() {
        let d = dir("claim3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        assert!(claim(&d.join("handoffs").join("nao.md"), "x").is_err());
    }

    #[test]
    fn verify_passes_on_existing_file() {
        let d = dir("verify1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 1);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn verify_fails_on_missing_file() {
        let d = dir("verify2").join("handoffs");
        let body = format!(
            "{BODY}\n## Verify\n- file: {}\n",
            d.join("nao.md").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
    }

    #[test]
    fn verify_v1_without_block_warns_and_passes() {
        let d = dir("verify3").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 0);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn consume_claims_prints_verifies_and_deletes() {
        let d = dir("consume2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let mut seen = Vec::new();
        consume(&p, &mut |t| {
            seen.push(t.to_string());
            Ok(())
        })
        .unwrap();
        assert!(seen[0].contains("**Próximo passo**"));
        assert!(!p.exists() && !claimed.exists());
    }

    #[test]
    fn consume_already_claimed_file_works() {
        let d = dir("consume4").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = claim(&p, "2026-10-18T090500Z").unwrap();
        let mut seen = Vec::new();
        consume(&claimed, &mut |t| {
            seen.push(t.to_string());
            Ok(())
        })
        .unwrap();
        assert!(seen[0].contains("**Próximo passo**"));
        assert!(!claimed.exists());
    }

    #[test]
    fn consume_verify_failure_keeps_claimed() {
        let d = dir("consume3").join("handoffs");
        let body = format!(
            "{BODY}\n## Verify\n- file: {}\n",
            d.join("nao.md").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let r = consume(&p, &mut |_| Ok(())).unwrap_err();
        assert!(r.0.contains("verify"));
        assert!(claimed.exists());
    }

    #[test]
    fn consume_print_failure_keeps_file() {
        let d = dir("boom").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let r = consume(&p, &mut |_| Err(std::io::Error::other("sem saída")));
        assert!(r.is_err() && p.exists());
    }

    #[test]
    fn consume_rejects_non_handoff_and_missing() {
        let d = dir("reject");
        let outside = d.join("outros").join("x.md");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, "x").unwrap();
        assert!(check(&outside)
            .unwrap_err()
            .0
            .contains("não é um ficheiro de handoff"));
        assert!(outside.exists());
        assert!(check(&d.join("handoffs").join("nao.md"))
            .unwrap_err()
            .0
            .contains("não existe"));
    }

    #[test]
    fn prompt_is_one_line_with_consume() {
        let t = continuation_prompt("h/handoffs/x.md");
        assert!(
            t.contains("--consume") && t.contains("h/handoffs/x.md") && !t.contains(['\n', '\r'])
        );
    }

    #[test]
    fn dry_run_wezterm_shows_clear_and_prompt() {
        let lines = dry_run(
            "h/handoffs/x.md",
            Some("7"),
            None,
            "claude",
            &env(&[("WEZTERM_PANE", "7")]),
        )
        .unwrap();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("/new") && lines[0].contains("--pane-id 7"));
        assert!(lines[2].contains("--consume") && lines[2].contains("h/handoffs/x.md"));
    }

    #[test]
    fn dry_run_herdr_uses_herdr_commands() {
        let lines = dry_run(
            "h/handoffs/x.md",
            None,
            None,
            "claude",
            &env(&[("HERDR_PANE_ID", "w3:p1")]),
        )
        .unwrap();
        assert!(lines.len() == 4 && lines.iter().all(|l| l.starts_with("herdr ")));
        assert!(
            lines[0].contains("/new")
                && lines[0].contains("w3:p1")
                && lines[2].contains("h/handoffs/x.md")
        );
    }

    #[test]
    fn dry_run_pi_sends_new_not_clear() {
        let lines = dry_run(
            "h/x.md",
            None,
            None,
            "pi",
            &env(&[("HERDR_PANE_ID", "w3:p1")]),
        )
        .unwrap();
        assert!(lines[0].contains("/new") && !lines.join("").contains("/clear"));
    }

    #[test]
    fn dry_run_clipboard_prints_prompt() {
        let lines = dry_run("h/x.md", None, None, "claude", &env(&[])).unwrap();
        assert!(lines[0].starts_with("clipboard: "));
    }

    #[test]
    fn auto_rejects_missing_or_outside_handoffs() {
        let d = dir("auto");
        assert!(check(&d.join("handoffs").join("nao.md")).is_err());
        let other = d.join("x.md");
        std::fs::write(&other, "x").unwrap();
        assert!(check(&other).is_err());
    }

    #[test]
    fn send_sends_clear_then_prompt() {
        let mut io = Fake::new(&[]);
        let t = Timing {
            delay: 0.0,
            gap: 0.0,
            enter_gap: 0.0,
            settle: 0.0,
            tries: 1,
        };
        send(
            &mut io,
            "continua",
            "7",
            "wezterm",
            "claude",
            &t,
            &Inspect::None,
            false,
        )
        .unwrap();
        let texts: Vec<&str> = io
            .calls
            .iter()
            .map(|c| c.last().unwrap().as_str())
            .collect();
        assert_eq!(texts, ["/new", "\r", "continua", "\r"]);
    }

    #[test]
    fn send_pi_sends_new_then_prompt() {
        let mut io = Fake::new(&[]);
        let t = Timing {
            delay: 0.0,
            gap: 0.0,
            enter_gap: 0.0,
            settle: 0.0,
            tries: 1,
        };
        send(
            &mut io,
            "continua",
            "7",
            "wezterm",
            "pi",
            &t,
            &Inspect::None,
            false,
        )
        .unwrap();
        let texts: Vec<&str> = io
            .calls
            .iter()
            .map(|c| c.last().unwrap().as_str())
            .collect();
        assert_eq!(texts, ["/new", "\r", "continua", "\r"]);
    }

    #[test]
    fn launch_herdr_schedules_send_with_backend() {
        let mut io = Fake::new(&[]);
        let mut got: Vec<Vec<String>> = Vec::new();
        let mut spawn = |a: &[String], _e: &[(String, String)]| -> Res<Vec<String>> {
            got.push(a.to_vec());
            Ok(a.to_vec())
        };
        let r = launch(
            &mut io,
            "h.md",
            None,
            &env(&[("HERDR_PANE_ID", "w3:p1")]),
            None,
            "claude",
            &mut |_| Ok(()),
            &mut spawn,
            &mut |_| {},
        )
        .unwrap();
        let expect: Vec<String> = ["--send", "h.md", "--pane", "w3:p1", "--backend", "herdr"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(r, Some(expect.clone()));
        assert_eq!(got, vec![expect]);
    }

    #[test]
    fn launch_pi_propagates_agent() {
        let mut io = Fake::new(&[]);
        let mut spawn =
            |a: &[String], _e: &[(String, String)]| -> Res<Vec<String>> { Ok(a.to_vec()) };
        let r = launch(
            &mut io,
            "h.md",
            None,
            &env(&[("HERDR_PANE_ID", "w3:p1")]),
            None,
            "pi",
            &mut |_| Ok(()),
            &mut spawn,
            &mut |_| {},
        )
        .unwrap()
        .unwrap();
        assert_eq!(&r[r.len() - 2..], ["--agent", "pi"]);
    }

    #[test]
    fn launch_without_pane_copies_prompt() {
        let mut io = Fake::new(&[]);
        let mut copied = Vec::new();
        let mut printed = Vec::new();
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let r = launch(
            &mut io,
            "h.md",
            None,
            &env(&[]),
            None,
            "claude",
            &mut |t| {
                copied.push(t.to_string());
                Ok(())
            },
            &mut spawn,
            &mut |t| printed.push(t.to_string()),
        )
        .unwrap();
        assert!(r.is_none());
        assert_eq!(copied, vec![continuation_prompt("h.md")]);
        assert!(printed[0].starts_with("copiado:"));
    }

    #[test]
    fn launch_without_live_gui_mentions_consume() {
        let mut io = Fake::new(&[]);
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let e = launch(
            &mut io,
            "h/x.md",
            None,
            &env(&[("WEZTERM_PANE", "36"), ("HOME", "/nonexistent-kf-home")]),
            None,
            "claude",
            &mut |_| Ok(()),
            &mut spawn,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(e.0.contains("nenhum GUI do WezTerm vivo") && e.0.contains("--consume \"h/x.md\""));
    }

    #[test]
    fn parse_requires_one_mode_and_validates_choices() {
        let a = |v: &[&str]| parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(a(&[]).is_err());
        assert!(a(&["--write", "--consume", "x"]).is_err());
        assert!(a(&["--launch", "x", "--backend", "zzz"]).is_err());
        assert!(a(&["--launch", "x", "--agent", "zzz"]).is_err());
        assert!(a(&["--launch", "x", "--auto", "--dry-run"]).is_ok());
    }

    #[test]
    fn auto_without_launch_fails() {
        let a = parse(&["--consume".into(), "x".into(), "--auto".into()]).unwrap();
        assert!(execute(a).unwrap_err().0.contains("--auto só com --launch"));
    }

    #[test]
    fn write_requires_file() {
        let a = parse(&["--write".into()]).unwrap();
        assert!(execute(a).unwrap_err().0.contains("--write exige --file"));
    }

    #[test]
    fn write_v2_body_emits_format_2_frontmatter() {
        let d = dir("fmt2");
        let p = write(
            &d.join("handoffs"),
            BODY_V2,
            "z",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("format: 2"));
    }

    #[test]
    fn write_v1_body_has_no_format_key() {
        let d = dir("fmt1");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "z",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        let head: String = text.lines().take(6).collect::<Vec<_>>().join("\n");
        assert!(!head.contains("format:"));
    }

    #[test]
    fn validate_v2_accepts_complete_body() {
        validate_v2(BODY_V2).unwrap();
    }

    #[test]
    fn validate_v2_accepts_proximo_passo_alias() {
        let body = BODY_V2.replace("**Próximo comando**", "**Próximo passo**");
        validate_v2(&body).unwrap();
    }

    #[test]
    fn validate_v2_rejects_missing_fields() {
        for (label, drop) in [
            ("SP", "**SP**: kaizenflow-x\n"),
            ("Fase", "**Fase**: da\n"),
            ("Próximo", "**Próximo comando**: cargo test\n"),
            ("Jobs", "**Jobs em fundo**: nenhum\n"),
        ] {
            let body = BODY_V2.replace(drop, "");
            let e = validate_v2(&body).unwrap_err();
            assert!(e.0.contains(label), "esperado {label}: {}", e.0);
        }
    }

    #[test]
    fn validate_v2_rejects_missing_verify_block() {
        let body = BODY_V2.replace("- file: /tmp/x\n", "");
        let e = validate_v2(&body).unwrap_err();
        assert!(e.0.contains("Verify"));
    }

    #[test]
    fn validate_v2_accepts_jobs_with_pid_and_log() {
        let body = BODY_V2.replace(
            "**Jobs em fundo**: nenhum",
            "**Jobs em fundo**: pid=4242 log=/tmp/job.log",
        );
        validate_v2(&body).unwrap();
    }

    #[test]
    fn cli_write_accepts_v1_body() {
        let d = dir("cliwrite");
        let file = d.join("body.md");
        std::fs::write(&file, BODY).unwrap();
        let dir_arg = d.join("handoffs");
        let a = parse(&[
            "--write".into(),
            "--file".into(),
            file.display().to_string(),
            "--dir".into(),
            dir_arg.display().to_string(),
        ])
        .unwrap();
        execute(a).unwrap();
        let written: Vec<_> = std::fs::read_dir(&dir_arg).unwrap().collect();
        assert_eq!(written.len(), 1);
    }

    #[test]
    fn cli_write_rejects_v2_body_missing_required_field() {
        let d = dir("cliwrite-v2");
        let file = d.join("body.md");
        std::fs::write(&file, BODY_V2.replace("**SP**: kaizenflow-x\n", "")).unwrap();
        let a = parse(&[
            "--write".into(),
            "--file".into(),
            file.display().to_string(),
            "--dir".into(),
            d.join("handoffs").display().to_string(),
        ])
        .unwrap();
        let e = execute(a).unwrap_err();
        assert!(e.0.contains("SP"));
    }

    #[test]
    fn cli_write_accepts_v2_body() {
        let d = dir("cliwrite2");
        let file = d.join("body.md");
        std::fs::write(&file, BODY_V2).unwrap();
        let a = parse(&[
            "--write".into(),
            "--file".into(),
            file.display().to_string(),
            "--dir".into(),
            d.join("handoffs").display().to_string(),
        ])
        .unwrap();
        execute(a).unwrap();
    }

    #[test]
    fn wait_claim_times_out_without_claim() {
        let d = dir("wait1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let t = std::cell::Cell::new(0.0);
        let e = wait_claim(&p, 60.0, &mut |_| t.set(t.get() + 1.0), &|| t.get()).unwrap_err();
        assert!(e.0.contains("não reclamado") && e.0.contains("60s"));
        assert!(p.exists());
    }

    #[test]
    fn wait_claim_ok_when_claimed_in_time() {
        let d = dir("wait2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", p.display()));
        let t = std::cell::Cell::new(0.0);
        wait_claim(
            &p,
            60.0,
            &mut |_| {
                t.set(t.get() + 5.0);
                std::fs::rename(&p, &claimed).unwrap();
            },
            &|| t.get(),
        )
        .unwrap();
    }

    #[test]
    fn wait_claim_ok_when_consumed() {
        let d = dir("wait3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let t = std::cell::Cell::new(0.0);
        wait_claim(
            &p,
            60.0,
            &mut |_| {
                t.set(t.get() + 5.0);
                std::fs::remove_file(&p).unwrap();
            },
            &|| t.get(),
        )
        .unwrap();
    }

    #[test]
    fn wait_claim_missing_file_fails() {
        let d = dir("wait4");
        std::fs::create_dir_all(&d).unwrap();
        let e = wait_claim(
            &d.join("handoffs").join("nao.md"),
            60.0,
            &mut |_| {},
            &|| 0.0,
        )
        .unwrap_err();
        assert!(e.0.contains("não existe"));
    }

    #[test]
    fn alert_writes_log_line() {
        let d = dir("alert");
        let log = d.join("handoff-wait.log");
        alert("boom", &log);
        assert!(std::fs::read_to_string(&log).unwrap().contains("boom"));
    }

    #[test]
    fn parse_accepts_wait_mode() {
        let a = parse(&["--wait".into(), "x".into()]).unwrap();
        assert_eq!(a.wait.as_deref(), Some("x"));
    }

    fn base_v2() -> String {
        BODY_V2.replace("## Verify\n- file: /tmp/x\n", "")
    }

    #[test]
    fn verify_job_dead_pid_fails() {
        let d = dir("job1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!(
            "{}## Verify\n- job: pid=1073741824 log=/tmp/x.log\n",
            base_v2()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("morto"));
    }

    #[test]
    fn verify_job_empty_log_fails() {
        let d = dir("job2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "").unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} log={}\n",
            base_v2(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("vazio"));
    }

    #[test]
    fn verify_job_missing_log_fails() {
        let d = dir("job3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} log={}\n",
            base_v2(),
            std::process::id(),
            d.join("nao-existe.log").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("log em falta"));
    }

    #[test]
    fn verify_job_live_with_content_passes() {
        let d = dir("job4").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "a fazer coisas\n").unwrap();
        let body = format!(
            "{}## Verify\n- file: {}\n- job: pid={} log={}\n",
            base_v2(),
            log.display(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 2);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn verify_job_cmd_mismatch_fails() {
        let d = dir("job5").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "x\n").unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} cmd=kf-comando-xyz-inexistente log={}\n",
            base_v2(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("não corresponde"));
    }

    #[test]
    fn verify_job_malformed_fails() {
        let d = dir("job6").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!("{}## Verify\n- job: sem campos\n", base_v2());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("malformada"));
    }

    const SP_FIXTURE: &str = "---\nstatus: Doing\nslug: fixture-x\n---\n# SP\n\n## Progresso (sessão 2026-12-15)\n\n- Fase: da\n\n## Último passo\n\nfez A\n\n## Reflect\n\nReflect da: ok\n";

    #[test]
    fn precompact_body_builds_v2_from_sp() {
        let d = dir("pc1");
        let sp = d.join("fixture-x.md");
        std::fs::write(&sp, SP_FIXTURE).unwrap();
        let body = precompact_body(SP_FIXTURE, &sp);
        assert!(body.contains("**SP**: fixture-x"));
        assert!(body.contains("**Fase**: da"));
        assert!(body.contains("**Próximo comando**: kf sp-estado fixture-x"));
        assert!(body.contains("**Jobs em fundo**: nenhum"));
        assert!(body.contains("fez A"));
        assert!(body.contains("## Verify"));
        assert!(body.contains(&format!("- file: {}", sp.display())));
        validate_v2(&body).unwrap();
    }

    #[test]
    fn precompact_body_without_progresso_uses_placeholder() {
        let d = dir("pc2");
        let sp = d.join("fixture-y.md");
        std::fs::write(&sp, "---\nstatus: Doing\n---\n# SP\n").unwrap();
        let body = precompact_body("---\nstatus: Doing\n---\n# SP\n", &sp);
        assert!(body.contains("(sem progresso registado)"));
        validate_v2(&body).unwrap();
    }

    #[test]
    fn precompact_run_fixture_writes_v2_handoff() {
        let d = dir("pc3");
        let sp_dir = d.join("x").join("sp").join("kaizenflow").join("Doing");
        std::fs::create_dir_all(&sp_dir).unwrap();
        let sp = sp_dir.join("fixture-x.md");
        std::fs::write(&sp, SP_FIXTURE).unwrap();
        let handoffs = d.join("handoffs");
        let path = precompact_run(&d, Some("fixture-x"), &handoffs).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("format: 2"));
        assert!(text.contains("**SP**: fixture-x"));
        assert!(text.contains("## Verify"));
        assert!(path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .contains("fixture-x"));
    }

    #[test]
    fn parse_accepts_precompact_mode() {
        let a = parse(&["--precompact".into()]).unwrap();
        assert!(a.precompact);
    }
}
