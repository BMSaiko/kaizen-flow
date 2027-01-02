use crate::cmd::handoff;
use crate::cmd::handoff_pane::{
    self as pane, err, Caller, HandoffError, Inspect, Io, Outlets, RealIo, Res, Timing,
};
use crate::json::Json;
use crate::loop_state;
use std::path::{Path, PathBuf};

pub const HELP: &str = "kf loop-handoff --loop <skill> --slug <slug> --file <body.md> [--dry-run] [--pane P] [--backend B] [--dir D] [--allow-stalled]";

pub(crate) fn require_loop(skill: &str, base: Option<&Path>, now: i64) -> Res<Json> {
    loop_state::get_state(skill, base, now).ok_or_else(|| {
        HandoffError(format!(
            "/{skill} não tem loop ativo: loop-handoff é só para skills de loop (usar /handoff)"
        ))
    })
}

pub(crate) fn skill_of(key: &str) -> &str {
    if key.starts_with("sp-loop-") {
        "sp-loop"
    } else {
        key
    }
}

pub(crate) fn resume_prompt(key: &str, path: &str) -> String {
    let skill = skill_of(key);
    format!(
        "/{skill} --retoma \"{path}\": corre `kf handoff --consume \"{path}\"` (lê o handoff e só depois o apaga), `kf loop-state adotar {key}` (esta sessão passa a dona) e continua o loop na ação a seguir à última, com as permissões e alvos já definidos, sem grill nem perguntas. {}",
        kf_orq::handoff_policy::RESUME_RULE
    )
}

pub fn launch(
    skill: &str,
    path: &str,
    dry_run: bool,
    caller: &Caller,
    loops_dir: &Path,
    now: i64,
    outlets: &mut Outlets,
) -> Res<()> {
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
    let prompt = resume_prompt(skill, path);
    if let Some(target) = pane::remote_backend(env, explicit) {
        if dry_run {
            out(&pane::new_pane_line(&target, None, &prompt));
            return Ok(());
        }
        spawn(&pane::new_pane_args(&target, None, &prompt), &[])?;
        let _ = kf_core::pending_handoff::write(loops_dir, skill, path, now as f64);
        return Ok(());
    }
    if backend == "clipboard" {
        match copy(&prompt) {
            Ok(()) => out(&format!("copiado: {prompt}")),
            Err(_) => out(&format!("colar na sessão nova: {prompt}")),
        }
        return Ok(());
    }
    if dry_run {
        let shown = pane_arg.clone().unwrap_or_else(|| "None".into());
        out(&format!(
            "{backend} {shown}: {}",
            handoff::clear_command(pane::pane_agent(env))
        ));
        out(&format!("{backend} {shown}: {prompt}"));
        return Ok(());
    }
    let id = match pane_arg {
        Some(p) => p,
        None => pane::pane_id(env, None)?,
    };
    let args = vec![
        "--send".to_string(),
        path.to_string(),
        "--loop".into(),
        skill.to_string(),
        "--pane".into(),
        id,
        "--backend".into(),
        backend,
    ];
    spawn(&args, &[])?;
    let _ = kf_core::pending_handoff::write(loops_dir, skill, path, now as f64);
    out(&pane::scheduled_msg(&format!("a retoma de /{skill}")));
    Ok(())
}

pub(crate) fn send_resume(
    io: &mut dyn Io,
    skill: &str,
    path: &str,
    pane_id: &str,
    backend: &str,
) -> Res<()> {
    let inspect = Inspect::None;
    let clear = handoff::clear_command(pane::pane_agent(&pane::process_env()));
    let lines = vec![clear.to_string(), resume_prompt(skill, path)];
    pane::send_commands(
        io,
        &lines,
        &pane::Delivery {
            pane: pane_id,
            backend,
            timing: &Timing::default(),
            inspect: &inspect,
            confirm: true,
        },
    )
}

#[derive(Default)]
struct Args {
    skill: String,
    slug: String,
    file: Option<String>,
    send: Option<String>,
    pane: Option<String>,
    backend: Option<String>,
    dry_run: bool,
    allow_stalled: bool,
    dir: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut have_loop = false;
    let mut i = 0;
    let value = |i: &mut usize, flag: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .ok_or_else(|| format!("{flag} exige um valor"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--loop" => {
                a.skill = value(&mut i, "--loop")?;
                have_loop = true;
            }
            "--slug" => a.slug = value(&mut i, "--slug")?,
            "--file" => a.file = Some(value(&mut i, "--file")?),
            "--send" => a.send = Some(value(&mut i, "--send")?),
            "--pane" => a.pane = Some(value(&mut i, "--pane")?),
            "--backend" => {
                let v = value(&mut i, "--backend")?;
                if !["tmux", "herdr", "clipboard"].contains(&v.as_str()) {
                    return Err(format!("--backend inválido: {v}"));
                }
                a.backend = Some(v);
            }
            "--dir" => a.dir = Some(value(&mut i, "--dir")?),
            "--dry-run" => a.dry_run = true,
            "--allow-stalled" => a.allow_stalled = true,
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    if !have_loop {
        return Err("--loop é obrigatório".into());
    }
    Ok(a)
}

fn execute(a: Args) -> Res<()> {
    let env = pane::process_env();
    require_loop(&a.skill, None, crate::time::agora())?;
    if let Some(path) = &a.send {
        let backend = a.backend.clone().unwrap_or_else(|| "herdr".into());
        let id = match a.pane.clone() {
            Some(p) => p,
            None => pane::pane_id(&env, None)?,
        };
        let sent = send_resume(&mut RealIo, &a.skill, path, &id, &backend);
        return pane::announce_failed_send(&id, sent);
    }
    let Some(file) = &a.file else {
        return err("exige --file com o corpo do handoff");
    };
    let body = std::fs::read_to_string(file).map_err(|e| HandoffError(e.to_string()))?;
    let epoch = crate::time::agora();
    let loops = loop_state::handoff_block(None, epoch, None);
    let loops_dir = crate::loops::base_dir(None);
    let dir = a
        .dir
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(handoff::default_dir);
    let slug = if a.slug.is_empty() {
        a.skill.clone()
    } else {
        a.slug.clone()
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let session = crate::loops::session_id();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let guard = handoff::Guard {
        cwd: &cwd,
        session: session.as_deref(),
        epoch,
        pane: pane::current_pane(&env),
    };
    let (path, halted) =
        handoff::write_guarded(&dir, &body, &slug, &loops, now, &guard, Vec::new())?;
    println!("{}", path.display());
    if halted && !a.allow_stalled && !a.dry_run {
        let shown = path.display().to_string();
        let _ = kf_core::pending_handoff::write(&loops_dir, &a.skill, &shown, now);
        return err(kf_orq::handoff_policy::halt_message());
    }
    if !a.dry_run {
        handoff::mark_launched(&path)?;
    }
    let mut copy = |t: &str| pane::copy_text(t);
    let mut spawn = |args: &[String], env: &[(String, String)]| {
        pane::launch_detached_sub("loop-handoff", args, env)
    };
    let mut out = |t: &str| println!("{t}");
    launch(
        &a.skill,
        &path.to_string_lossy(),
        a.dry_run,
        &Caller {
            pane: a.pane.as_deref(),
            backend: a.backend.as_deref(),
            env: &env,
        },
        &loops_dir,
        epoch,
        &mut Outlets {
            copy: &mut copy,
            spawn: &mut spawn,
            out: &mut out,
        },
    )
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
    use std::collections::HashMap;

    fn dir(name: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-ronda-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resume_prompt_targets_a_shipped_skill() {
        let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/skills");
        for key in ["sp-loop-poda-v1", "sp-loop"] {
            let file = core.join(skill_of(key)).join("SKILL.md");
            let text = std::fs::read_to_string(&file)
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            assert!(text.contains("--retoma"), "{}", file.display());
        }
    }

    #[test]
    fn refuses_without_active_loop() {
        let d = dir("none");
        assert!(require_loop("manutencao", Some(&d), 1).is_err());
    }

    #[test]
    fn accepts_active_loop() {
        let d = dir("active");
        loop_state::set_state("manutencao", 4_102_444_800, Some(&d), &[]).unwrap();
        let s = require_loop("manutencao", Some(&d), 1).unwrap();
        assert_eq!(s.get("skill").and_then(Json::as_str), Some("manutencao"));
    }

    #[test]
    fn prompt_starts_with_skill() {
        let p = resume_prompt("ronda", "/x/handoffs/a.md");
        assert!(p.starts_with("/ronda --retoma \"/x/handoffs/a.md\"") && p.contains("sem grill"));
    }

    #[test]
    fn skill_of_maps_sp_loop_keys() {
        assert_eq!(skill_of("sp-loop-kf-p1"), "sp-loop");
        assert_eq!(skill_of("sp-loop"), "sp-loop");
        assert_eq!(skill_of("ronda"), "ronda");
        assert_eq!(skill_of("manutencao"), "manutencao");
    }

    #[test]
    fn prompt_uses_real_skill_for_sp_loop_key() {
        let p = resume_prompt("sp-loop-kf-p1", "/x/a.md");
        assert!(p.starts_with("/sp-loop --retoma \"/x/a.md\""));
        assert!(p.contains("loop-state adotar sp-loop-kf-p1"));
    }

    #[test]
    fn prompt_adopts_the_loop() {
        assert!(resume_prompt("manutencao", "h.md").contains("loop-state adotar manutencao"));
    }

    #[test]
    fn launch_dry_run_prints_clear_and_prompt() {
        let env = HashMap::new();
        let d = dir("launch-dry-run");
        let mut lines: Vec<String> = vec![];
        let mut copy = |_: &str| Ok(());
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let mut out = |t: &str| lines.push(t.to_string());
        launch(
            "ronda",
            "h.md",
            true,
            &Caller {
                pane: Some("%1"),
                backend: Some("tmux"),
                env: &env,
            },
            &d,
            1,
            &mut Outlets {
                copy: &mut copy,
                spawn: &mut spawn,
                out: &mut out,
            },
        )
        .unwrap();
        assert_eq!(lines[0], "tmux %1: /clear");
        assert!(lines[1].starts_with("tmux %1: /ronda --retoma"));
    }

    #[test]
    fn launch_clipboard_copies() {
        let env = HashMap::new();
        let d = dir("launch-clipboard");
        let mut lines: Vec<String> = vec![];
        let mut copied = String::new();
        let mut copy = |t: &str| {
            copied = t.to_string();
            Ok(())
        };
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let mut out = |t: &str| lines.push(t.to_string());
        launch(
            "ronda",
            "h.md",
            false,
            &Caller {
                pane: None,
                backend: Some("clipboard"),
                env: &env,
            },
            &d,
            1,
            &mut Outlets {
                copy: &mut copy,
                spawn: &mut spawn,
                out: &mut out,
            },
        )
        .unwrap();
        assert!(lines[0].starts_with("copiado: /ronda"));
        assert!(copied.starts_with("/ronda"));
    }

    #[test]
    fn launch_spawns_detached_send() {
        let env = HashMap::new();
        let d = dir("launch-detached");
        let mut got: Vec<String> = vec![];
        let mut copy = |_: &str| Ok(());
        let mut spawn = |a: &[String], _: &[(String, String)]| -> Res<Vec<String>> {
            got = a.to_vec();
            Ok(vec![])
        };
        let mut out = |_: &str| {};
        launch(
            "ronda",
            "h.md",
            false,
            &Caller {
                pane: Some("%2"),
                backend: Some("tmux"),
                env: &env,
            },
            &d,
            1,
            &mut Outlets {
                copy: &mut copy,
                spawn: &mut spawn,
                out: &mut out,
            },
        )
        .unwrap();
        assert_eq!(
            kf_core::pending_handoff::status(&d, "ronda", 1.0),
            kf_core::pending_handoff::Status::Recent("h.md".into())
        );
        assert_eq!(
            got,
            [
                "--send",
                "h.md",
                "--loop",
                "ronda",
                "--pane",
                "%2",
                "--backend",
                "tmux"
            ]
        );
    }

    #[test]
    fn remote_session_opens_a_new_pane() {
        let env = HashMap::from([
            ("HERDR_PANE_ID".to_string(), "h".to_string()),
            ("CLAUDE_CODE_ENTRYPOINT".to_string(), "sdk-cli".to_string()),
        ]);
        let d = dir("launch-remote");
        let mut got: Vec<String> = vec![];
        let mut spawn = |a: &[String], _: &[(String, String)]| -> Res<Vec<String>> {
            got = a.to_vec();
            Ok(vec![])
        };
        launch(
            "ronda",
            "h.md",
            false,
            &Caller {
                pane: None,
                backend: None,
                env: &env,
            },
            &d,
            1,
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |_| {},
            },
        )
        .unwrap();
        assert_eq!(got[..3], ["--new-pane", "herdr", "claude"]);
        assert!(got[3].contains("h.md"));
    }

    #[test]
    fn parse_requires_loop() {
        assert!(parse(&["--slug".to_string(), "x".to_string()]).is_err());
    }
}
