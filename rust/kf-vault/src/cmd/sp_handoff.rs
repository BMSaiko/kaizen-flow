use crate::cmd::handoff_pane::{self as pane, err, HandoffError, Inspect, Io, RealIo, Res, Timing};
use crate::models;
use crate::root;
use kf_config as config;
use kf_orq::sp_progress;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BACKENDS: [&str; 5] = ["wezterm", "tmux", "herdr", "clipboard", "background"];
pub const HARNESS_NAMES: [&str; 3] = ["claude", "codex", "pi"];

pub const HELP: &str = "kf sp-handoff --resolve [slug] | --write <path> --file <progress.md> | --launch <path> [--dry-run] [--auto] [--nivel L] | --ack <path> | --stats | --spawn <slug>... [--max N] [--backend B] [--json] [--dry-run] [--sem-registo] [--pane P] [--harness H] [--fase F] [--sem-reflect] [--estrito]";

pub(crate) fn harness_commands(harness: &str) -> Option<(&'static str, &'static str)> {
    match harness {
        "claude" => Some(("/new ", "/michi {sp}")),
        "codex" => Some(("/new", "Follow .agents/skills/michi/SKILL.md on {sp}")),
        "pi" => Some((
            "/new",
            "Lê .claude/skills/michi/SKILL.md e executa o michi sobre {sp}, a partir da secção ## Progresso.",
        )),
        _ => None,
    }
}

fn level_model_at(path: &Path, level: &str) -> Res<String> {
    let data = models::load(path)
        .map_err(|_| HandoffError("--nivel exige .claude/modelos.json".into()))?;
    let (model, _, warn) = models::michi(&data, level).map_err(HandoffError)?;
    if warn
        .as_deref()
        .is_some_and(|w| w.starts_with("aviso: nível michi"))
    {
        return err(format!("nível desconhecido '{level}'"));
    }
    Ok(model)
}

pub(crate) fn resume_commands(harness: &str, sp: &str, level: Option<&str>) -> Res<Vec<String>> {
    resume_commands_at(&models::default_path(), harness, sp, level)
}

fn resume_commands_at(
    models: &Path,
    harness: &str,
    sp: &str,
    level: Option<&str>,
) -> Res<Vec<String>> {
    let Some((clear, resume)) = harness_commands(harness) else {
        return err(format!(
            "harness desconhecido '{harness}' (válidos: {})",
            HARNESS_NAMES.join(", ")
        ));
    };
    if level.is_some() && harness != "claude" {
        return err("--nivel só com o harness claude");
    }
    let mut out = vec![clear.to_string()];
    if let Some(l) = level {
        out.push(format!("/model {}", level_model_at(models, l)?));
    }
    let mut line = resume.replace("{sp}", sp);
    if harness == "pi" {
        if let Some(extra) = inline_brief(sp) {
            line = format!("{line} {extra}");
        }
    }
    out.push(line);
    Ok(out)
}

pub fn inline_brief(sp: &str) -> Option<String> {
    let text = std::fs::read_to_string(sp).ok()?;
    let lines: Vec<String> = kf_sp::sp_state::section(&text, "Progresso")
        .lines()
        .map(str::to_string)
        .collect();
    let fase = kf_sp::sp_state::progress_field(&lines, "Fase")?;
    let next = kf_sp::sp_state::progress_field(&lines, "Próximo passo")?;
    let one = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(format!(
        "Fase: {}. Próximo passo: {}.",
        one(&fase),
        one(&next)
    ))
}

pub(crate) fn deliver_clipboard(
    harness: &str,
    sp: &str,
    copy: &mut dyn FnMut(&str) -> std::io::Result<()>,
    out: &mut dyn FnMut(&str),
) -> Res<bool> {
    let commands = resume_commands(harness, sp, None)?;
    let resume = commands.last().cloned().unwrap_or_default();
    let copied = copy(&resume).is_ok();
    out(&format!(
        "{}{resume}",
        if copied {
            "copiado: "
        } else {
            "colar na sessão nova: "
        }
    ));
    Ok(copied)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn send(
    io: &mut dyn Io,
    sp: &str,
    pane_id: &str,
    backend: &str,
    harness: &str,
    level: Option<&str>,
    t: &Timing,
    inspect: &Inspect,
    confirm: bool,
) -> Res<()> {
    let lines = resume_commands(harness, sp, level)?;
    pane::send_commands(io, &lines, pane_id, backend, t, inspect, confirm)
}

pub type Spawn<'a> = &'a mut dyn FnMut(&[String], &[(String, String)]) -> Res<Vec<String>>;

#[allow(clippy::too_many_arguments)]
pub fn launch(
    io: &mut dyn Io,
    sp: &str,
    pane_arg: Option<&str>,
    env: &HashMap<String, String>,
    backend: Option<&str>,
    harness: &str,
    level: Option<&str>,
    copy: &mut dyn FnMut(&str) -> std::io::Result<()>,
    spawn: Spawn,
    out: &mut dyn FnMut(&str),
) -> Res<Option<Vec<String>>> {
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_backend(env),
    };
    let pane_arg = pane_arg.map(str::to_string).or(found);
    if backend == "clipboard" {
        deliver_clipboard(harness, sp, copy, out)?;
        return Ok(None);
    }
    let resume = resume_commands(harness, sp, level)?
        .last()
        .cloned()
        .unwrap_or_default();
    let id = match pane_arg {
        Some(p) => p,
        None => pane::pane_id(env, Some(&backend))?,
    };
    pane::text_argv(&backend, &id, &resume)?;
    let mut args = vec![
        "--send".to_string(),
        sp.to_string(),
        "--pane".into(),
        id.clone(),
    ];
    let mut spawn_env: Vec<(String, String)> = vec![];
    if backend == "wezterm" {
        let Some(sock) = pane::live_socket(env, io, None) else {
            return err(
                "nenhum GUI do WezTerm vivo: abre a sessão nova à mão com o /michi impresso",
            );
        };
        spawn_env = pane::socket_env(&sock);
        pane::pane_exists(io, &id, &spawn_env, None)?;
        args.extend(["--socket".to_string(), sock]);
    } else {
        args.extend(["--backend".to_string(), backend.clone()]);
    }
    args.extend(["--harness".to_string(), harness.to_string()]);
    if let Some(l) = level {
        args.extend(["--nivel".to_string(), l.to_string()]);
    }
    spawn(&args, &spawn_env).map(Some)
}

pub fn dry_run(
    sp: &str,
    pane_arg: Option<&str>,
    backend: Option<&str>,
    harness: &str,
    level: Option<&str>,
    env: &HashMap<String, String>,
) -> Res<Vec<String>> {
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_backend(env),
    };
    let commands = resume_commands(harness, sp, level)?;
    if backend == "clipboard" {
        return Ok(vec![format!(
            "clipboard: {}",
            commands.last().cloned().unwrap_or_default()
        )]);
    }
    let id = match pane_arg.map(str::to_string).or(found) {
        Some(p) => p,
        None => pane::pane_id(env, Some(&backend))?,
    };
    let mut lines = Vec::new();
    for text in &commands {
        lines.push(pane::quote(&pane::text_argv(&backend, &id, text)?));
        lines.push(pane::quote(&pane::key_argv(&backend, &id)?));
    }
    Ok(lines)
}

pub fn sp_root_for(agent: Option<&str>, cwd: &Path) -> PathBuf {
    let top = if agent.is_some() {
        Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(cwd)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    };
    let repo = top.map(PathBuf::from).unwrap_or_else(root::vault_root);
    repo.join(config::sp_root(&config::ler(&repo)))
}

#[derive(Default, Debug)]
pub struct Args {
    pub resolve: Option<Option<String>>,
    pub write: Option<String>,
    pub launch: Option<String>,
    pub send: Option<String>,
    pub ack: Option<String>,
    pub stats: bool,
    pub spawn: bool,
    pub file: Option<String>,
    pub pane: Option<String>,
    pub backend: Option<String>,
    pub harness: Option<String>,
    pub socket: Option<String>,
    pub dry_run: bool,
    pub strict: bool,
    pub auto: bool,
    pub nivel: Option<String>,
    pub fase: Option<String>,
    pub sem_reflect: bool,
    pub root: Option<String>,
    pub max: Option<usize>,
    pub slugs: Vec<String>,
    pub json: bool,
    pub sem_registo: bool,
}

pub fn parse(args: &[String]) -> Result<Args, String> {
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
            "--resolve" => {
                let slug = match args.get(i + 1) {
                    Some(n) if !n.starts_with("--") => {
                        i += 1;
                        Some(n.clone())
                    }
                    _ => None,
                };
                a.resolve = Some(slug);
                modes += 1;
            }
            "--write" => {
                a.write = Some(value(&mut i, "--write")?);
                modes += 1;
            }
            "--launch" => {
                a.launch = Some(value(&mut i, "--launch")?);
                modes += 1;
            }
            "--stats" => {
                a.stats = true;
                modes += 1;
            }
            "--ack" => {
                a.ack = Some(value(&mut i, "--ack")?);
                modes += 1;
            }
            "--send" => {
                a.send = Some(value(&mut i, "--send")?);
                modes += 1;
            }
            "--spawn" => {
                a.spawn = true;
                modes += 1;
                while args.get(i + 1).is_some_and(|n| !n.starts_with("--")) {
                    i += 1;
                    a.slugs.push(args[i].clone());
                }
            }
            "--file" => a.file = Some(value(&mut i, "--file")?),
            "--pane" => a.pane = Some(value(&mut i, "--pane")?),
            "--backend" => {
                let v = value(&mut i, "--backend")?;
                if !BACKENDS.contains(&v.as_str()) {
                    return Err(format!("--backend inválido: {v}"));
                }
                a.backend = Some(v);
            }
            "--harness" => {
                let v = value(&mut i, "--harness")?;
                if !HARNESS_NAMES.contains(&v.as_str()) {
                    return Err(format!("--harness inválido: {v}"));
                }
                a.harness = Some(v);
            }
            "--socket" => a.socket = Some(value(&mut i, "--socket")?),
            "--nivel" => a.nivel = Some(value(&mut i, "--nivel")?),
            "--fase" => a.fase = Some(value(&mut i, "--fase")?),
            "--root" => a.root = Some(value(&mut i, "--root")?),
            "--max" => {
                let v = value(&mut i, "--max")?;
                a.max = Some(v.parse().map_err(|_| format!("--max inválido: {v}"))?);
            }
            "--dry-run" => a.dry_run = true,
            "--estrito" => a.strict = true,
            "--auto" => a.auto = true,
            "--sem-reflect" => a.sem_reflect = true,
            "--sem-registo" => a.sem_registo = true,
            "--json" => a.json = true,
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    if modes != 1 {
        return Err(
            "exatamente um de --resolve, --write, --launch, --spawn, --ack, --stats".into(),
        );
    }
    Ok(a)
}

fn git_out(dir: &Path, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

pub fn git_warnings(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Some(branch) = git_out(dir, &["rev-parse", "--abbrev-ref", "HEAD"]) else {
        return out;
    };
    if git_out(dir, &["status", "--porcelain"]).is_some_and(|s| !s.is_empty()) {
        out.push("worktree suja: ficheiros por commitar não sobrevivem ao /new sem commit".into());
    }
    let ahead = git_out(dir, &["rev-list", "--count", "@{upstream}..HEAD"])
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    if ahead > 0 {
        out.push(format!("{ahead} commit(s) locais por empurrar"));
    }
    if let Some(agent) = sp_progress::worktree_agent(dir) {
        if branch != format!("agent/{agent}") {
            out.push(format!(
                "ramo {branch} difere do da worktree (agent/{agent})"
            ));
        }
    }
    out
}

fn string_err(e: String) -> HandoffError {
    HandoffError(e)
}

fn check_reflect(a: &Args) -> Res<bool> {
    let Some(target) = a.write.as_ref().or(a.launch.as_ref()) else {
        return Ok(false);
    };
    let extra = match (&a.write, &a.file) {
        (Some(_), Some(f)) => {
            std::fs::read_to_string(f).map_err(|e| HandoffError(e.to_string()))?
        }
        _ => String::new(),
    };
    match sp_progress::require_reflect(Path::new(target), a.fase.as_deref(), &extra) {
        Ok(_) => Ok(false),
        Err(e) => {
            if !a.sem_reflect {
                return Err(string_err(e));
            }
            let exception = !a.dry_run;
            if exception && a.launch.is_some() {
                sp_progress::record_reflect_exception(Path::new(target), "--sem-reflect", None)
                    .map_err(string_err)?;
            }
            Ok(exception)
        }
    }
}

fn run_spawn(a: &Args) -> u8 {
    super::handoff_spawn::run(
        &super::handoff_spawn::SpawnArgs {
            slugs: a.slugs.clone(),
            backend: a.backend.clone(),
            max: a.max.unwrap_or(super::handoff_spawn::MAX_SPAWN),
            dry_run: a.dry_run,
            register: !a.sem_registo,
            json: a.json,
        },
        &root::vault_root(),
    )
}

fn execute(a: Args) -> Res<u8> {
    let env = pane::process_env();
    let harness = a
        .harness
        .clone()
        .unwrap_or_else(|| pane::pane_agent(&env).to_string());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let agent = sp_progress::worktree_agent(&cwd);
    let sp_root = a
        .root
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| sp_root_for(agent.as_deref(), &cwd));
    if a.auto {
        let Some(target) = &a.launch else {
            return err("--auto só com --launch");
        };
        sp_progress::require_doing(Path::new(target)).map_err(string_err)?;
    }
    if a.spawn {
        return Ok(run_spawn(&a));
    }
    let exception = check_reflect(&a)?;
    if let Some(slug) = &a.resolve {
        let claims = sp_progress::agent_claims(&cwd, agent.as_deref());
        let path = sp_progress::resolve(
            &sp_root,
            slug.as_deref().filter(|s| !s.is_empty()),
            claims.as_ref(),
            agent.as_deref(),
        )
        .map_err(string_err)?;
        println!("{}", path.display());
    } else if let Some(target) = &a.write {
        let file = a
            .file
            .as_deref()
            .ok_or_else(|| HandoffError("--write exige --file".into()))?;
        let body = std::fs::read_to_string(file).map_err(|e| HandoffError(e.to_string()))?;
        sp_progress::check_resume_fields(&body).map_err(string_err)?;
        let mut warnings = git_warnings(&cwd);
        warnings.extend(sp_progress::verify_warning(&body));
        for w in &warnings {
            eprintln!("aviso: {w}");
        }
        if a.strict && !warnings.is_empty() {
            return Err(HandoffError(format!(
                "--estrito: {} aviso(s) antes de gravar",
                warnings.len()
            )));
        }
        sp_progress::write(Path::new(target), &body, None).map_err(string_err)?;
        if exception {
            sp_progress::record_reflect_exception(Path::new(target), "--sem-reflect", None)
                .map_err(string_err)?;
        }
        println!("progresso registado em {target}");
        match sp_progress::sync_program(Path::new(target)).map_err(string_err)? {
            Some(next) => println!("{next}"),
            None => {
                let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                let target_canon = canon(Path::new(target));
                let in_central = kf_sp::sp_resolve::central_sps()
                    .iter()
                    .any(|s| canon(&s.path) == target_canon);
                if !in_central {
                    eprintln!(
                        "aviso: {target} não está na pasta central; o programa não foi sincronizado (corre kf sp-migrate)"
                    );
                }
            }
        }
    } else if let Some(sp) = &a.send {
        if let Some(sock) = &a.socket {
            std::env::set_var("WEZTERM_UNIX_SOCKET", sock);
        }
        let backend = a.backend.clone().unwrap_or_else(|| "wezterm".into());
        let id = match a.pane.clone() {
            Some(x) => x,
            None => pane::pane_id(&env, Some(&backend))?,
        };
        let ack_dir = crate::cmd::handoff::default_dir();
        crate::cmd::sp_ack::mark_pending(&ack_dir, sp, crate::cmd::handoff::now_epoch())
            .map_err(string_err)?;
        send(
            &mut RealIo,
            sp,
            &id,
            &backend,
            &harness,
            a.nivel.as_deref(),
            &Timing::default(),
            &Inspect::CheckPrompt,
            true,
        )?;
        let waited = crate::cmd::sp_ack::wait_ack(
            &ack_dir,
            sp,
            crate::cmd::sp_ack::ACK_TIMEOUT,
            &mut |s| std::thread::sleep(std::time::Duration::from_secs_f64(s)),
            &crate::cmd::handoff::now_epoch,
        );
        if let Err(msg) = waited {
            eprintln!("sp-handoff: {msg}");
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(ack_dir.join("ack-alerts.log"))
            {
                use std::io::Write;
                let _ = writeln!(f, "sp-handoff: {msg}");
            }
            let _ = Command::new("notify-send")
                .arg("sp-handoff")
                .arg(&msg)
                .status();
        }
    } else if a.stats {
        println!(
            "{}",
            crate::cmd::sp_ack::stats(&crate::cmd::handoff::default_dir())
        );
    } else if let Some(sp) = &a.ack {
        let dir = crate::cmd::handoff::default_dir();
        match crate::cmd::sp_ack::ack(&dir, sp, crate::cmd::handoff::now_epoch())
            .map_err(string_err)?
        {
            Some(l) => println!("ack registado ({l:.1}s)"),
            None => println!("sem pedido pendente"),
        }
    } else if a.dry_run {
        let sp = a.launch.clone().unwrap_or_default();
        for line in dry_run(
            &sp,
            a.pane.as_deref(),
            a.backend.as_deref(),
            &harness,
            a.nivel.as_deref(),
            &env,
        )? {
            println!("{line}");
        }
    } else {
        let sp = a.launch.clone().unwrap_or_default();
        let mut copy = |t: &str| pane::copy_text(t);
        let mut spawn = |args: &[String], env: &[(String, String)]| {
            pane::launch_detached_sub("sp-handoff", args, env)
        };
        let mut out = |t: &str| println!("{t}");
        let launched = launch(
            &mut RealIo,
            &sp,
            a.pane.as_deref(),
            &env,
            a.backend.as_deref(),
            &harness,
            a.nivel.as_deref(),
            &mut copy,
            &mut spawn,
            &mut out,
        )?;
        if launched.is_some() {
            let cmds = resume_commands(&harness, &sp, a.nivel.as_deref())?;
            println!(
                "a continuar neste painel em {:.0}s: {}",
                pane::SEND_DELAY,
                cmds.join(" e ")
            );
        }
    }
    Ok(0)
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
        Ok(rc) => rc,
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

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn harness_claude_and_codex_resume() {
        assert_eq!(
            resume_commands("claude", "sp.md", None).unwrap(),
            sv(&["/new ", "/michi sp.md"])
        );
        assert_eq!(
            resume_commands("codex", "sp.md", None).unwrap(),
            sv(&["/new", "Follow .agents/skills/michi/SKILL.md on sp.md"])
        );
    }

    #[test]
    fn harness_pi_resume_and_level_fails() {
        let c = resume_commands("pi", "sp.md", None).unwrap();
        assert_eq!(c[0], "/new");
        assert!(c[1].contains(".claude/skills/michi/SKILL.md") && c[1].contains("sp.md"));
        assert!(resume_commands("pi", "sp.md", Some("complexo")).is_err());
    }

    #[test]
    fn unknown_harness_errors() {
        assert!(resume_commands("zzz", "sp.md", None)
            .unwrap_err()
            .0
            .contains("harness desconhecido"));
    }

    #[test]
    fn level_changes_model_before_michi() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/modelos.json");
        let c = resume_commands_at(&fixture, "claude", "sp.md", Some("default")).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], "/new ");
        assert!(c[1].starts_with("/model "));
        assert_eq!(c[2], "/michi sp.md");
        assert!(
            resume_commands_at(&fixture, "claude", "sp.md", Some("inexistente"))
                .unwrap_err()
                .0
                .contains("nível desconhecido")
        );
    }

    #[test]
    fn clipboard_copies_and_prints() {
        let mut got = String::new();
        let mut lines = vec![];
        let ok = deliver_clipboard(
            "claude",
            "sp.md",
            &mut |t| {
                got = t.to_string();
                Ok(())
            },
            &mut |l| lines.push(l.to_string()),
        )
        .unwrap();
        assert!(ok);
        assert_eq!(got, "/michi sp.md");
        assert_eq!(lines, vec!["copiado: /michi sp.md".to_string()]);
    }

    #[test]
    fn clipboard_without_tool_only_prints() {
        let mut lines = vec![];
        let ok = deliver_clipboard(
            "claude",
            "sp.md",
            &mut |_| Err(std::io::Error::new(std::io::ErrorKind::NotFound, "x")),
            &mut |l| lines.push(l.to_string()),
        )
        .unwrap();
        assert!(!ok);
        assert_eq!(
            lines,
            vec!["colar na sessão nova: /michi sp.md".to_string()]
        );
    }

    #[test]
    fn launch_without_multiplexer_falls_to_clipboard() {
        let mut lines = vec![];
        let mut spawned = false;
        let mut spawn = |_: &[String], _: &[(String, String)]| {
            spawned = true;
            Ok(vec![])
        };
        let r = launch(
            &mut Fake::new(&[]),
            "sp.md",
            None,
            &env(&[]),
            None,
            "claude",
            None,
            &mut |_| Ok(()),
            &mut spawn,
            &mut |l| lines.push(l.to_string()),
        )
        .unwrap();
        assert!(r.is_none() && !spawned);
        assert_eq!(lines, vec!["copiado: /michi sp.md".to_string()]);
    }

    #[test]
    fn launch_tmux_spawns_detached_send() {
        let mut captured: Vec<String> = vec![];
        let mut spawn = |a: &[String], _: &[(String, String)]| {
            captured = a.to_vec();
            Ok(a.to_vec())
        };
        launch(
            &mut Fake::new(&[]),
            "sp.md",
            None,
            &env(&[("TMUX_PANE", "%3")]),
            None,
            "claude",
            None,
            &mut |_| Ok(()),
            &mut spawn,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(
            captured,
            sv(&[
                "--send",
                "sp.md",
                "--pane",
                "%3",
                "--backend",
                "tmux",
                "--harness",
                "claude"
            ])
        );
    }

    #[test]
    fn dry_run_tmux_shows_commands() {
        let lines = dry_run("sp.md", Some("%1"), Some("tmux"), "claude", None, &env(&[])).unwrap();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("send-keys") && lines[0].contains("/new"));
        assert!(lines[2].contains("/michi sp.md"));
    }

    #[test]
    fn dry_run_clipboard() {
        let lines = dry_run("sp.md", None, None, "claude", None, &env(&[])).unwrap();
        assert_eq!(lines, vec!["clipboard: /michi sp.md".to_string()]);
    }

    #[test]
    fn send_tmux_order_clear_then_michi() {
        let mut io = Fake::new(&["❯ "]);
        send(
            &mut io,
            "sp.md",
            "%1",
            "tmux",
            "claude",
            None,
            &Timing::default(),
            &Inspect::None,
            false,
        )
        .unwrap();
        let sent: Vec<&Vec<String>> = io
            .calls
            .iter()
            .filter(|c| c.iter().any(|x| x == "-l"))
            .collect();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].iter().any(|x| x == "/new "));
        assert!(sent[1].iter().any(|x| x == "/michi sp.md"));
    }

    #[test]
    fn send_aborts_before_clear_when_prompt_has_text() {
        let mut io = Fake::new(&["❯ texto por enviar"]);
        let r = send(
            &mut io,
            "sp.md",
            "%1",
            "tmux",
            "claude",
            None,
            &Timing::default(),
            &Inspect::CheckPrompt,
            false,
        );
        assert!(r.is_err());
        assert!(!io.calls.iter().any(|c| c.iter().any(|x| x == "-l")));
    }

    #[test]
    fn pi_resume_inlines_phase_and_next_step() {
        let d = std::env::temp_dir().join(format!("kfib-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("sp.md");
        std::fs::write(
            &f,
            "# SP\n\n## Progresso\n\nFase: da\nPróximo passo: kf gate\n",
        )
        .unwrap();
        let b = inline_brief(f.to_str().unwrap()).unwrap();
        assert_eq!(b, "Fase: da. Próximo passo: kf gate.");
        assert!(inline_brief("/nonexistent/x.md").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn git_warnings_flags_dirty_and_clean() {
        let d = std::env::temp_dir().join(format!("kfgw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&d)
                .args(a)
                .output()
                .unwrap();
        };
        g(&["init", "-q"]);
        g(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "i",
        ]);
        assert!(git_warnings(&d).is_empty());
        std::fs::write(d.join("f"), "x").unwrap();
        assert!(git_warnings(&d).iter().any(|w| w.contains("suja")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parse_stats_is_a_mode() {
        assert!(parse(&sv(&["--stats"])).unwrap().stats);
    }

    #[test]
    fn parse_estrito_flag() {
        let a = parse(&sv(&["--write", "a", "--file", "b", "--estrito"])).unwrap();
        assert!(a.strict);
    }

    #[test]
    fn parse_requires_one_mode() {
        assert!(parse(&sv(&[])).is_err());
        assert!(parse(&sv(&["--launch", "a", "--write", "b"])).is_err());
        assert!(parse(&sv(&["--launch", "a"])).is_ok());
    }

    #[test]
    fn parse_resolve_optional_slug() {
        assert_eq!(parse(&sv(&["--resolve"])).unwrap().resolve, Some(None));
        assert_eq!(
            parse(&sv(&["--resolve", "x"])).unwrap().resolve,
            Some(Some("x".into()))
        );
        assert_eq!(
            parse(&sv(&["--resolve", "--fase", "da"])).unwrap().resolve,
            Some(None)
        );
    }

    #[test]
    fn parse_spawn_takes_slugs_and_flags() {
        let a = parse(&sv(&["--spawn", "a", "b", "--max", "2", "--json"])).unwrap();
        assert!(a.spawn);
    }

    #[test]
    fn parse_rejects_bad_backend_and_harness() {
        assert!(parse(&sv(&["--launch", "a", "--backend", "x"])).is_err());
        assert!(parse(&sv(&["--launch", "a", "--harness", "x"])).is_err());
    }

    fn tmp_sp(name: &str, body: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-sph-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("sp.md");
        std::fs::write(&p, body).unwrap();
        p
    }

    const SP: &str = "---\nstatus: Doing\nupdated: 2020-01-01T00:00:00Z\nslug: x\n---\n# SP\n\n## Progresso (sessão 2026-01-01)\nFase: da\n\n## Reflect\n";

    fn base_args(target: &Path) -> Args {
        Args {
            launch: Some(target.to_string_lossy().into()),
            ..Args::default()
        }
    }

    #[test]
    fn launch_refuses_without_phase_reflect() {
        let p = tmp_sp("noreflect", SP);
        assert!(check_reflect(&base_args(&p))
            .unwrap_err()
            .0
            .contains("falta Reflect da fase da"));
    }

    #[test]
    fn launch_accepts_with_phase_reflect() {
        let p = tmp_sp("reflect", &format!("{SP}Reflect da: correu bem · x\n"));
        assert!(!check_reflect(&base_args(&p)).unwrap());
    }

    #[test]
    fn without_reflect_flag_records_exception_on_launch() {
        let p = tmp_sp("exc", SP);
        let mut a = base_args(&p);
        a.sem_reflect = true;
        assert!(check_reflect(&a).unwrap());
        assert!(std::fs::read_to_string(&p)
            .unwrap()
            .contains("exceção: handoff sem Reflect de fase"));
    }

    #[test]
    fn without_reflect_dry_run_records_nothing() {
        let p = tmp_sp("excdry", SP);
        let mut a = base_args(&p);
        a.sem_reflect = true;
        a.dry_run = true;
        assert!(!check_reflect(&a).unwrap());
        assert!(!std::fs::read_to_string(&p).unwrap().contains("exceção"));
    }

    #[test]
    fn explicit_phase_beats_progress() {
        let p = tmp_sp("explicit", &format!("{SP}Reflect da: ok · x\n"));
        let mut a = base_args(&p);
        a.fase = Some("dp".into());
        assert!(check_reflect(&a).is_err());
    }

    #[test]
    fn unknown_phase_requires_nothing() {
        let p = tmp_sp("nophase", "---\nstatus: Doing\n---\n# SP\n");
        assert!(!check_reflect(&base_args(&p)).unwrap());
    }

    #[test]
    fn help_works() {
        assert_eq!(run(&sv(&["--help"])), 0);
    }
}
