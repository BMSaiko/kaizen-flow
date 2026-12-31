use crate::cmd::handoff_pane::{self as pane, Caller, Delivery, Io, Outlets, Res};
use crate::models;
use std::collections::HashMap;

pub const PI_ROLE: &str = "michi-exec";

pub(crate) fn continuation_prompt(path: &str) -> String {
    format!(
        "Continua a conversa anterior: corre `kf handoff --consume \"{path}\"` (lê o handoff e só depois o apaga). {}",
        kf_orq::handoff_policy::RESUME_RULE
    )
}

pub(crate) fn clear_command(agent: &str) -> &'static str {
    if agent == "pi" {
        "/new"
    } else {
        "/clear"
    }
}

pub(crate) fn send(io: &mut dyn Io, text: &str, agent: &str, to: &Delivery) -> Res<()> {
    let lines = vec![clear_command(agent).to_string(), text.to_string()];
    pane::send_commands(io, &lines, to)
}

pub fn launch(
    path: &str,
    caller: &Caller,
    agent: &str,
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
    let prompt = continuation_prompt(path);
    if let Some(target) = pane::remote_backend(env, explicit) {
        spawn(&pane::new_pane_args(&target, None, &prompt), &[])?;
        return Ok(None);
    }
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
    let id = match pane_arg {
        Some(p) => p,
        None => pane::pane_id(env, Some(&backend))?,
    };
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
    spawn(&args, &[]).map(Some)
}

pub fn dry_run(
    path: &str,
    pane_arg: Option<&str>,
    backend: Option<&str>,
    agent: &str,
    env: &HashMap<String, String>,
) -> Res<Vec<String>> {
    let explicit = backend;
    let (backend, found) = match backend {
        Some(b) => (b.to_string(), None),
        None => pane::detect_own_pane(env),
    };
    if let Some(target) = pane::remote_backend(env, explicit) {
        return Ok(vec![pane::new_pane_line(
            &target,
            None,
            &continuation_prompt(path),
        )]);
    }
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

pub(super) fn pi_check() -> Res<()> {
    pi_check_at(&models::default_path())
}

pub(super) fn pi_check_at(path: &std::path::Path) -> Res<()> {
    let env = |k: &str| std::env::var(k).ok();
    let data = models::load(path).unwrap_or_else(|_| crate::json::Json::Obj(vec![]));
    match models::pi_cmd(&data, PI_ROLE, &env) {
        Ok(_) => Ok(()),
        Err(e) => {
            eprintln!("aviso: sem perfil pi para '{PI_ROLE}' ({e}); a usar o modelo da sessao");
            Ok(())
        }
    }
}

pub(super) fn real_spawn(args: &[String], env: &[(String, String)]) -> Res<Vec<String>> {
    pane::launch_detached(args, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff::testutil::*;
    use crate::cmd::handoff_pane::tests::Fake;
    use crate::cmd::handoff_pane::{Inspect, Timing};

    #[test]
    fn prompt_is_one_line_with_consume() {
        let t = continuation_prompt("h/handoffs/x.md");
        assert!(
            t.contains("--consume") && t.contains("h/handoffs/x.md") && !t.contains(['\n', '\r'])
        );
    }

    #[test]
    fn dry_run_with_pane_shows_clear_and_prompt() {
        let lines = dry_run(
            "h/handoffs/x.md",
            Some("7"),
            Some("herdr"),
            "claude",
            &env(&[]),
        )
        .unwrap();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("/clear") && lines[0].contains("7"));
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
            lines[0].contains("/clear")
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
            "claude",
            &Delivery {
                pane: "7",
                backend: "herdr",
                timing: &t,
                inspect: &Inspect::None,
                confirm: false,
            },
        )
        .unwrap();
        let texts: Vec<&str> = io
            .calls
            .iter()
            .map(|c| c.last().unwrap().as_str())
            .collect();
        assert_eq!(texts, ["/clear", "Enter", "continua", "Enter"]);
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
            "pi",
            &Delivery {
                pane: "7",
                backend: "herdr",
                timing: &t,
                inspect: &Inspect::None,
                confirm: false,
            },
        )
        .unwrap();
        let texts: Vec<&str> = io
            .calls
            .iter()
            .map(|c| c.last().unwrap().as_str())
            .collect();
        assert_eq!(texts, ["/new", "Enter", "continua", "Enter"]);
    }

    #[test]
    fn launch_herdr_schedules_send_with_backend() {
        let mut got: Vec<Vec<String>> = Vec::new();
        let mut spawn = |a: &[String], _e: &[(String, String)]| -> Res<Vec<String>> {
            got.push(a.to_vec());
            Ok(a.to_vec())
        };
        let r = launch(
            "h.md",
            &Caller {
                pane: None,
                backend: None,
                env: &env(&[("HERDR_PANE_ID", "w3:p1")]),
            },
            "claude",
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |_| {},
            },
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
        let mut spawn =
            |a: &[String], _e: &[(String, String)]| -> Res<Vec<String>> { Ok(a.to_vec()) };
        let r = launch(
            "h.md",
            &Caller {
                pane: None,
                backend: None,
                env: &env(&[("HERDR_PANE_ID", "w3:p1")]),
            },
            "pi",
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |_| {},
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(&r[r.len() - 2..], ["--agent", "pi"]);
    }

    #[test]
    fn launch_without_pane_copies_prompt() {
        let mut copied = Vec::new();
        let mut printed = Vec::new();
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let r = launch(
            "h.md",
            &Caller {
                pane: None,
                backend: None,
                env: &env(&[]),
            },
            "claude",
            &mut Outlets {
                copy: &mut |t| {
                    copied.push(t.to_string());
                    Ok(())
                },
                spawn: &mut spawn,
                out: &mut |t| printed.push(t.to_string()),
            },
        )
        .unwrap();
        assert!(r.is_none());
        assert_eq!(copied, vec![continuation_prompt("h.md")]);
        assert!(printed[0].starts_with("copiado:"));
    }

    #[test]
    fn launch_without_pane_env_errors_names_the_variable() {
        let mut spawn =
            |_: &[String], _: &[(String, String)]| -> Res<Vec<String>> { panic!("no spawn") };
        let e = launch(
            "h/x.md",
            &Caller {
                pane: None,
                backend: Some("tmux"),
                env: &env(&[]),
            },
            "claude",
            &mut Outlets {
                copy: &mut |_| Ok(()),
                spawn: &mut spawn,
                out: &mut |_| {},
            },
        )
        .unwrap_err();
        assert!(e.0.contains("TMUX_PANE não definido"));
    }

    fn tmp_cfg(nome: &str, corpo: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "kf-handoff-pi-check-{}-{}-{nome}",
            std::process::id(),
            nome
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("modelos.json");
        std::fs::write(&p, corpo).unwrap();
        p
    }

    #[test]
    fn pi_check_sem_config_avisa_e_ok() {
        let p = std::env::temp_dir().join(format!(
            "kf-handoff-pi-check-{}-ausente.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&p);
        assert!(super::pi_check_at(&p).is_ok());
    }

    #[test]
    fn pi_check_sem_perfil_pi_avisa_e_ok() {
        let p = tmp_cfg("sempifil", r#"{"papeis": {"michi-exec": {"model": "m"}}}"#);
        assert!(super::pi_check_at(&p).is_ok());
    }

    #[test]
    fn pi_check_com_perfil_pi_ok() {
        let p = tmp_cfg(
            "comperfil",
            r#"{"papeis": {"michi-exec": {"model": "m"}}, "pi": {"provider": "basalt", "papeis": {"michi-exec": "kf-medio"}}}"#,
        );
        assert!(super::pi_check_at(&p).is_ok());
    }
}
