use super::discovery::frontmatter_field;
use super::discovery::precompact_run;
use super::file::{
    chain_of, check, claim, consume, default_dir, mark_launched, write_guarded, Guard,
};
use super::launch::{
    clear_command, continuation_prompt, dry_run, launch, pi_check, real_spawn, send,
};
use super::now_epoch;
use super::verify::{alert, has_verify_block, v2_problems, verify, wait_claim};
use crate::cmd::handoff_pane::{self as pane, err, HandoffError, Inspect, RealIo, Res, Timing};
use crate::cmd::handoff_pane::{Caller, Delivery, Outlets};
use crate::loop_state;
use crate::root;
use kf_orq::handoff_policy as policy;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const CLAIM_TIMEOUT_SECS: f64 = 60.0;

pub const HELP: &str = "kf handoff --write --slug <slug> --file <body.md> [--dir D] | --launch <file> [--auto] [--allow-stalled] [--dry-run] [--pane P] [--backend B] [--agent claude|pi] | --consume <file> | --claim <file> | --verify <file> | --wait <file> | --precompact [--slug <slug>] | --stats [--days N]";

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
    dry_run: bool,
    auto: bool,
    allow_stalled: bool,
    dir: Option<String>,
    precompact: bool,
    stats: bool,
    days: Option<u64>,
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
            "--stats" => {
                a.stats = true;
                modes += 1;
            }
            "--days" => {
                let v = value(&mut i, "--days")?;
                a.days = Some(v.parse().map_err(|_| format!("--days inválido: {v}"))?);
            }
            "--slug" => a.slug = value(&mut i, "--slug")?,
            "--file" => a.file = Some(value(&mut i, "--file")?),
            "--pane" => a.pane = Some(value(&mut i, "--pane")?),
            "--backend" => {
                let v = value(&mut i, "--backend")?;
                if !["tmux", "herdr", "clipboard"].contains(&v.as_str()) {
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
            "--dir" => a.dir = Some(value(&mut i, "--dir")?),
            "--dry-run" => a.dry_run = true,
            "--auto" => a.auto = true,
            "--allow-stalled" => a.allow_stalled = true,
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    if modes != 1 {
        return Err(
            "exactamente um de --write, --launch, --consume, --claim, --verify, --wait, --precompact, --stats".into(),
        );
    }
    Ok(a)
}

fn run_write(a: &Args, env: &HashMap<String, String>) -> Res<()> {
    let file = a
        .file
        .as_deref()
        .ok_or_else(|| HandoffError("--write exige --file".into()))?;
    let body = std::fs::read_to_string(file).map_err(|e| HandoffError(e.to_string()))?;
    let extra = if has_verify_block(&body) {
        v2_problems(&body)
    } else {
        Vec::new()
    };
    let epoch = crate::time::agora();
    let loops = loop_state::handoff_block(None, epoch, None);
    let dir = a.dir.clone().map(PathBuf::from).unwrap_or_else(default_dir);
    let session = crate::loops::session_id();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let guard = Guard {
        cwd: &cwd,
        session: session.as_deref(),
        epoch,
        pane: pane::current_pane(env),
    };
    let (path, halted) = write_guarded(&dir, &body, &a.slug, &loops, now_epoch(), &guard, extra)?;
    println!("{}", path.display());
    if halted {
        eprintln!("aviso: {}", policy::halt_message());
    }
    Ok(())
}

fn run_precompact(a: &Args) -> Res<()> {
    let search = a
        .dir
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(root::vault_root);
    let handoffs = default_dir();
    match precompact_run(&search, Some(&a.slug), &handoffs)? {
        Some(path) => println!("{}", path.display()),
        None => eprintln!("sem progresso para passar: handoff não escrito"),
    }
    Ok(())
}

fn run_verify(p: &str) -> Res<()> {
    let report = verify(Path::new(p))?;
    if report.failures.is_empty() {
        println!("verify ok: {} asserções", report.checked);
        return Ok(());
    }
    for f in &report.failures {
        eprintln!("verify: {f}");
    }
    err(format!(
        "verify falhou: {} de {} asserções",
        report.failures.len(),
        report.checked
    ))
}

fn run_wait(p: &str) -> Res<()> {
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
            Ok(())
        }
        Err(e) => {
            alert(&e.0, &log);
            Err(e)
        }
    }
}

fn run_consume(p: &str) -> Res<()> {
    let mut out = |t: &str| {
        use std::io::Write;
        let mut so = std::io::stdout();
        so.write_all(t.as_bytes())?;
        so.flush()
    };
    let chain = chain_of(Path::new(p));
    let result = consume(Path::new(p), &mut out);
    if result.is_ok() {
        if let (Some(key), Some(folder)) = (&chain, Path::new(p).parent()) {
            policy::remember_chain(folder, crate::loops::session_id().as_deref(), key);
        }
        kf_core::pending_handoff::clear_file(&crate::loops::base_dir(None), p);
    }
    result
}

fn run_send(a: &Args, p: &str, agent: &str, env: &HashMap<String, String>) -> Res<()> {
    let backend = a.backend.clone().unwrap_or_else(|| "herdr".into());
    let id = match a.pane.clone() {
        Some(x) => x,
        None => pane::pane_id(env, None)?,
    };
    let sent = send(
        &mut RealIo,
        &continuation_prompt(p),
        agent,
        &Delivery {
            pane: &id,
            backend: &backend,
            timing: &Timing::default(),
            inspect: &Inspect::ClearPrompt,
            confirm: true,
        },
    );
    pane::announce_failed_send(&id, sent)
}

fn run_launch(a: &Args, agent: &str, env: &HashMap<String, String>) -> Res<()> {
    let path = a.launch.clone().unwrap_or_default();
    if agent == "pi" {
        pi_check()?;
    }
    if a.auto {
        check(Path::new(&path))?;
    }
    let stalled = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| frontmatter_field(&t, "stalled"))
        .is_some();
    if stalled && !a.allow_stalled {
        return err(policy::halt_message());
    }
    if a.dry_run {
        for line in dry_run(&path, a.pane.as_deref(), a.backend.as_deref(), agent, env)? {
            println!("{line}");
        }
        return Ok(());
    }
    mark_launched(&check(Path::new(&path))?)?;
    let mut copy = |t: &str| pane::copy_text(t);
    let mut spawn = real_spawn;
    let mut out = |t: &str| println!("{t}");
    let launched = launch(
        &path,
        &Caller {
            pane: a.pane.as_deref(),
            backend: a.backend.as_deref(),
            env,
        },
        agent,
        &mut Outlets {
            copy: &mut copy,
            spawn: &mut spawn,
            out: &mut out,
        },
    )?;
    let _ = pane::launch_detached_sub(
        "handoff",
        &["--wait".into(), path.clone()],
        &pane::process_env().into_iter().collect::<Vec<_>>(),
    );
    if launched.is_some() {
        println!(
            "{}",
            pane::scheduled_msg(&format!("{} e a leitura de {path}", clear_command(agent)))
        );
    }
    Ok(())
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
        return run_write(&a, &env);
    }
    if a.stats {
        println!(
            "{}",
            super::stats::run(a.days.unwrap_or(super::stats::DEFAULT_DAYS))
        );
        return Ok(());
    }
    if a.precompact {
        return run_precompact(&a);
    }
    if let Some(p) = &a.claim {
        let epoch = crate::time::agora();
        let claimed = claim(Path::new(p), &crate::time::iso_z(epoch))?;
        println!("{}", claimed.display());
        return Ok(());
    }
    if let Some(p) = &a.verify {
        return run_verify(p);
    }
    if let Some(p) = &a.wait {
        return run_wait(p);
    }
    if let Some(p) = &a.consume {
        return run_consume(p);
    }
    if let Some(p) = &a.send {
        return run_send(&a, p, &agent, &env);
    }
    run_launch(&a, &agent, &env)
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
    use crate::cmd::handoff::testutil::*;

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
        let files = written
            .into_iter()
            .flatten()
            .filter(|e| e.path().is_file())
            .count();
        assert_eq!(files, 1);
    }

    #[test]
    fn launch_refuses_a_stalled_handoff_unless_allowed() {
        let d = dir("stalled").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "---\ntype: handoff\nstalled: true\n---\nx\n").unwrap();
        let args = |extra: &[&str]| {
            let mut v = vec!["--launch".to_string(), p.display().to_string()];
            v.extend(["--dry-run", "--backend", "clipboard"].map(String::from));
            v.extend(extra.iter().map(|s| s.to_string()));
            parse(&v).unwrap()
        };
        assert!(execute(args(&[])).unwrap_err().0.contains("sem progresso"));
        execute(args(&["--allow-stalled"])).unwrap();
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
    fn cli_write_reports_v2_and_body_problems_together_and_writes_nothing() {
        let d = dir("cliwrite-all");
        let file = d.join("body.md");
        let broken = BODY_V2
            .replace("**SP**: kaizenflow-x\n", "")
            .replace("**Fase**", "**Passo**");
        let body = format!("Ler: nao-existe.rs\nFactos: {}\n{broken}", "a".repeat(2000));
        std::fs::write(&file, body).unwrap();
        let a = parse(&[
            "--write".into(),
            "--file".into(),
            file.display().to_string(),
            "--dir".into(),
            d.join("handoffs").display().to_string(),
        ])
        .unwrap();
        let e = execute(a).unwrap_err().0;
        for part in [
            "obrigatório SP",
            "obrigatório Fase",
            "caracteres",
            "nao-existe.rs",
        ] {
            assert!(e.contains(part), "{part}: {e}");
        }
        assert!(!d.join("handoffs").exists());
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
    fn parse_accepts_wait_mode() {
        let a = parse(&["--wait".into(), "x".into()]).unwrap();
        assert_eq!(a.wait.as_deref(), Some("x"));
    }

    #[test]
    fn parse_accepts_precompact_mode() {
        let a = parse(&["--precompact".into()]).unwrap();
        assert!(a.precompact);
    }
}
