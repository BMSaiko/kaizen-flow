use crate::cmd::handoff_pane::{
    self as pane, err, Caller, Delivery, HandoffError, Inspect, Io, Outlets, RealIo, Res, Timing,
};
use crate::models;
use crate::root;
use kf_config as config;
use kf_orq::handoff_policy as policy;
use kf_orq::sp_progress;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BACKENDS: [&str; 3] = ["herdr", "clipboard", "background"];
pub const HARNESS_NAMES: [&str; 2] = ["claude", "pi"];

pub const HELP: &str = "kf sp-handoff --resolve [slug] | --write <path> --file <progress.md> | --launch <path> [--dry-run] [--auto] [--allow-stalled] [--nivel L] | --ack <path> | --stats | --spawn <slug>... [--max N] [--backend B] [--json] [--dry-run] [--sem-registo] [--pane P] [--harness H] [--fase F] [--estrito]";

pub(crate) fn harness_commands(harness: &str) -> Option<(&'static str, &'static str)> {
    match harness {
        "claude" => Some(("/clear ", "/michi {sp}")),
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
    Ok(kf_modelos::load(path)
        .map(|d| kf_modelos::session_alias(&d, &model).to_string())
        .unwrap_or(model))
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
        "Fase: {}. Próximo passo: {}. {}",
        one(&fase),
        one(&next),
        policy::RESUME_RULE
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

pub(crate) fn send(
    io: &mut dyn Io,
    sp: &str,
    harness: &str,
    level: Option<&str>,
    to: &Delivery,
) -> Res<()> {
    let lines = resume_commands(harness, sp, level)?;
    pane::send_commands(io, &lines, to)
}

pub fn launch(
    sp: &str,
    caller: &Caller,
    harness: &str,
    level: Option<&str>,
    outlets: &mut Outlets,
) -> Res<Option<Vec<String>>> {
    let Caller {
        pane: pane_arg,
        backend,
        env,
    } = *caller;
    let Outlets { copy, spawn, out } = outlets;
    let explicit = backend;
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_own_pane(env),
    };
    let pane_arg = pane_arg.map(str::to_string).or(found);
    if let Some(target) = pane::remote_backend(env, explicit) {
        let model = level
            .map(|l| level_model_at(&models::default_path(), l))
            .transpose()?;
        let prompt = resume_commands(harness, sp, None)?
            .pop()
            .unwrap_or_default();
        spawn(
            &pane::new_pane_args(&target, model.as_deref(), &prompt),
            &[],
        )?;
        return Ok(None);
    }
    if backend == "clipboard" {
        deliver_clipboard(harness, sp, *copy, *out)?;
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
        id,
        "--backend".to_string(),
        backend,
    ];
    args.extend(["--harness".to_string(), harness.to_string()]);
    if let Some(l) = level {
        args.extend(["--nivel".to_string(), l.to_string()]);
    }
    spawn(&args, &[]).map(Some)
}

pub fn dry_run(
    sp: &str,
    pane_arg: Option<&str>,
    backend: Option<&str>,
    harness: &str,
    level: Option<&str>,
    env: &HashMap<String, String>,
) -> Res<Vec<String>> {
    let explicit = backend;
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_own_pane(env),
    };
    let commands = resume_commands(harness, sp, level)?;
    if let Some(target) = pane::remote_backend(env, explicit) {
        let model = level
            .map(|l| level_model_at(&models::default_path(), l))
            .transpose()?;
        let prompt = commands.last().cloned().unwrap_or_default();
        return Ok(vec![pane::new_pane_line(
            &target,
            model.as_deref(),
            &prompt,
        )]);
    }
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
        kf_git::command()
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
    pub dry_run: bool,
    pub strict: bool,
    pub auto: bool,
    pub allow_stalled: bool,
    pub nivel: Option<String>,
    pub fase: Option<String>,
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
            "--allow-stalled" => a.allow_stalled = true,
            "--sem-reflect" => {}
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

pub fn git_warnings(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Some(branch) = kf_git::trimmed_stdout_in(dir, &["rev-parse", "--abbrev-ref", "HEAD"])
    else {
        return out;
    };
    if kf_git::trimmed_stdout_in(dir, &["status", "--porcelain"]).is_some_and(|s| !s.is_empty()) {
        out.push("worktree suja: ficheiros por commitar não sobrevivem ao /new sem commit".into());
    }
    let ahead = kf_git::trimmed_stdout_in(dir, &["rev-list", "--count", "@{upstream}..HEAD"])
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

fn sp_key(sp: &str) -> String {
    Path::new(sp)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn sp_fingerprint(sp_text: &str, slug: &str, body: &str, cwd: &Path) -> Option<String> {
    let roots = match policy::sp_worktree(sp_text, slug, cwd) {
        Some(w) => vec![w],
        None => policy::roots(body, cwd),
    };
    let closed = policy::closed_steps(slug, &root::vault_root()).len();
    policy::fingerprint(&roots, &policy::sp_signature(sp_text, closed))
}

fn string_err(e: String) -> HandoffError {
    HandoffError(e)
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

fn check_launch_guards(a: &Args) -> Res<()> {
    if a.auto {
        let Some(target) = &a.launch else {
            return err("--auto só com --launch");
        };
        sp_progress::require_doing(Path::new(target)).map_err(string_err)?;
    }
    if let Some(target) = &a.launch {
        let folder = crate::cmd::handoff::default_dir();
        if !a.allow_stalled && policy::halted(&folder, &sp_key(target)) {
            return err(policy::halt_message());
        }
    }
    Ok(())
}

fn run_resolve(slug: &Option<String>, cwd: &Path, agent: Option<&str>, sp_root: &Path) -> Res<()> {
    let claims = sp_progress::agent_claims(cwd, agent);
    let path = sp_progress::resolve(
        sp_root,
        slug.as_deref().filter(|s| !s.is_empty()),
        claims.as_ref(),
        agent,
    )
    .map_err(string_err)?;
    println!("{}", path.display());
    Ok(())
}

fn check_warnings(cwd: &Path, body: &str, strict: bool) -> Res<()> {
    let mut warnings = git_warnings(cwd);
    warnings.extend(sp_progress::verify_warning(body));
    for w in &warnings {
        eprintln!("aviso: {w}");
    }
    if strict && !warnings.is_empty() {
        return Err(HandoffError(format!(
            "--estrito: {} aviso(s) antes de gravar",
            warnings.len()
        )));
    }
    Ok(())
}

fn checked_body(sp_text: &str, key: &str, body: &str, cwd: &Path) -> Res<String> {
    let mut bases = vec![cwd.to_path_buf()];
    bases.extend(policy::sp_worktree(sp_text, key, cwd));
    bases.extend(policy::roots(body, cwd));
    let body = policy::current_paths(body, &bases);
    let mut problems: Vec<String> = sp_progress::check_resume_fields(&body)
        .err()
        .filter(|_| !policy::nothing_left(&body))
        .into_iter()
        .collect();
    problems.extend(policy::problems(&body));
    if !policy::nothing_left(&body) {
        problems.extend(policy::read_problems(&body, &bases));
    }
    policy::report(problems).map_err(string_err)?;
    Ok(body)
}

fn report_program_sync(target: &str) -> Res<()> {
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
                        "aviso: {target} não está na pasta central; o programa não foi sincronizado (move o ficheiro do SP para a pasta central)"
                    );
            }
        }
    }
    Ok(())
}

fn run_write(a: &Args, target: &str, cwd: &Path) -> Res<()> {
    let file = a
        .file
        .as_deref()
        .ok_or_else(|| HandoffError("--write exige --file".into()))?;
    let body = std::fs::read_to_string(file).map_err(|e| HandoffError(e.to_string()))?;
    check_warnings(cwd, &body, a.strict)?;
    let sp_text = std::fs::read_to_string(target).map_err(|e| HandoffError(e.to_string()))?;
    let key = sp_key(target);
    let folder = crate::cmd::handoff::default_dir();
    let session_id = crate::loops::session_id();
    let session = policy::Session {
        id: session_id.as_deref(),
        now: crate::time::agora(),
    };
    let mark = sp_fingerprint(&sp_text, &key, &body, cwd);
    let body = checked_body(&sp_text, &key, &body, cwd)?;
    let verdict =
        policy::evaluate(&folder, &key, &body, mark.as_deref(), &session).map_err(string_err)?;
    sp_progress::write(Path::new(target), &body, None).map_err(string_err)?;
    policy::commit(&folder, &key, &verdict).map_err(string_err)?;
    if verdict.halted {
        eprintln!("aviso: {}", policy::halt_message());
    }
    report_program_sync(target)
}

fn run_send(a: &Args, sp: &str, harness: &str, env: &HashMap<String, String>) -> Res<()> {
    let backend = a.backend.clone().unwrap_or_else(|| "herdr".into());
    let id = match a.pane.clone() {
        Some(x) => x,
        None => pane::pane_id(env, Some(&backend))?,
    };
    let ack_dir = crate::cmd::handoff::default_dir();
    crate::cmd::sp_ack::mark_pending(&ack_dir, sp, crate::cmd::handoff::now_epoch())
        .map_err(string_err)?;
    send(
        &mut RealIo,
        sp,
        harness,
        a.nivel.as_deref(),
        &Delivery {
            pane: &id,
            backend: &backend,
            timing: &Timing::default(),
            inspect: &Inspect::CheckPrompt,
            confirm: true,
        },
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
    Ok(())
}

fn run_launch(a: &Args, harness: &str, env: &HashMap<String, String>) -> Res<()> {
    let sp = a.launch.clone().unwrap_or_default();
    let mut copy = |t: &str| pane::copy_text(t);
    let mut spawn = |args: &[String], env: &[(String, String)]| {
        pane::launch_detached_sub("sp-handoff", args, env)
    };
    let mut out = |t: &str| println!("{t}");
    let launched = launch(
        &sp,
        &Caller {
            pane: a.pane.as_deref(),
            backend: a.backend.as_deref(),
            env,
        },
        harness,
        a.nivel.as_deref(),
        &mut Outlets {
            copy: &mut copy,
            spawn: &mut spawn,
            out: &mut out,
        },
    )?;
    if launched.is_some() {
        let cmds = resume_commands(harness, &sp, a.nivel.as_deref())?;
        println!(
            "a continuar neste painel em {:.0}s: {}",
            pane::SEND_DELAY,
            cmds.join(" e ")
        );
    }
    Ok(())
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
    check_launch_guards(&a)?;
    if a.spawn {
        return Ok(run_spawn(&a));
    }
    if let Some(slug) = &a.resolve {
        run_resolve(slug, &cwd, agent.as_deref(), &sp_root)?;
    } else if let Some(target) = &a.write {
        run_write(&a, target, &cwd)?;
    } else if let Some(sp) = &a.send {
        run_send(&a, sp, &harness, &env)?;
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
        run_launch(&a, &harness, &env)?;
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
    fn harness_claude_resume() {
        assert_eq!(
            resume_commands("claude", "sp.md", None).unwrap(),
            sv(&["/clear ", "/michi sp.md"])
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
        assert_eq!(c[0], "/clear ");
        assert_eq!(c[1], "/model sonnet");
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
            "sp.md",
            &Caller {
                pane: None,
                backend: None,
                env: &env(&[]),
            },
            "claude",
            None,
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |l| lines.push(l.to_string()),
            },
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
            "sp.md",
            &Caller {
                pane: None,
                backend: None,
                env: &env(&[("TMUX_PANE", "%3")]),
            },
            "claude",
            None,
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |_| {},
            },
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
        assert!(lines[0].contains("send-keys") && lines[0].contains("/clear"));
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
            "claude",
            None,
            &Delivery {
                pane: "%1",
                backend: "tmux",
                timing: &Timing::default(),
                inspect: &Inspect::None,
                confirm: false,
            },
        )
        .unwrap();
        let sent: Vec<&Vec<String>> = io
            .calls
            .iter()
            .filter(|c| c.iter().any(|x| x == "-l"))
            .collect();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].iter().any(|x| x == "/clear "));
        assert!(sent[1].iter().any(|x| x == "/michi sp.md"));
    }

    #[test]
    fn send_aborts_before_clear_when_prompt_has_text() {
        let mut io = Fake::new(&["❯ texto por enviar"]);
        let r = send(
            &mut io,
            "sp.md",
            "claude",
            None,
            &Delivery {
                pane: "%1",
                backend: "tmux",
                timing: &Timing::default(),
                inspect: &Inspect::CheckPrompt,
                confirm: false,
            },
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
        assert_eq!(
            b,
            format!("Fase: da. Próximo passo: kf gate. {}", policy::RESUME_RULE)
        );
        assert!(inline_brief("/nonexistent/x.md").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn git_warnings_flags_dirty_and_clean() {
        let d = std::env::temp_dir().join(format!("kfgw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| {
            kf_test::git_command_in(&d).args(a).output().unwrap();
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

    #[test]
    fn help_works() {
        assert_eq!(run(&sv(&["--help"])), 0);
    }
}
