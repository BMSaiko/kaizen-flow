use crate::cmd::{handoff_pane, handoff_spawn};
use crate::modelos;

pub const HELP: &str = "kf michi-handoff-auto decide --sessao <model> [--contexto] [--handed] [--painel] [--em-subagent] | go <slug> [--auto]";
pub const ROLE: &str = "michi-exec";

pub fn expected() -> Option<String> {
    let data = modelos::load(&modelos::default_path()).ok()?;
    modelos::papel(&data, ROLE)
        .ok()?
        .get("model")?
        .as_str()
        .map(str::to_string)
}

pub(crate) fn decide(
    session: &str,
    expected_id: Option<&str>,
    context: bool,
    handed: bool,
    panel: bool,
    in_subagent: bool,
) -> (&'static str, String) {
    if handed {
        return ("ficar", "sessão já veio de um handoff (--handed)".into());
    }
    if in_subagent {
        return (
            "ficar",
            "já dentro de um sub-agent: segue o ciclo sem relançar".into(),
        );
    }
    if !panel {
        return (
            "ficar",
            "sessão principal: o michi segue nesta sessão (painel só com --painel)".into(),
        );
    }
    let Some(expected_id) = expected_id.filter(|e| !e.is_empty()) else {
        return (
            "ficar",
            "aviso: sem modelo esperado para michi-exec; sem handoff".into(),
        );
    };
    if session != expected_id {
        return (
            "handoff",
            format!("modelo da sessão {session} difere de michi-exec {expected_id}"),
        );
    }
    if context {
        return (
            "handoff",
            "sessão com contexto (o michi não é o 1.º pedido)".into(),
        );
    }
    ("ficar", "modelo certo e sessão limpa".into())
}

pub fn command(slug: &str, auto: bool) -> String {
    format!(
        "/michi {}{slug} --handed",
        if auto { "--auto " } else { "" }
    )
}

#[derive(Default)]
struct Decide {
    session: String,
    context: bool,
    handed: bool,
    panel: bool,
    in_subagent: bool,
}

fn parse_decide(args: &[String]) -> Result<Decide, String> {
    let mut d = Decide::default();
    let mut have = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sessao" => {
                i += 1;
                d.session = args.get(i).cloned().ok_or("--sessao exige um valor")?;
                have = true;
            }
            "--contexto" => d.context = true,
            "--handed" => d.handed = true,
            "--painel" => d.panel = true,
            "--em-subagent" => d.in_subagent = true,
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    if !have {
        return Err("--sessao é obrigatório".into());
    }
    Ok(d)
}

pub(crate) struct GoResult {
    pub ok: bool,
    pub pane: Option<String>,
    pub error: Option<String>,
}

pub(crate) fn go<P: handoff_spawn::Ports>(
    p: &mut P,
    slug: &str,
    origin: Option<&str>,
    backend: &str,
    auto: bool,
) -> GoResult {
    match handoff_spawn::spawn_command(p, slug, backend, &command(slug, auto)) {
        Ok(res) => {
            if let Some(o) = origin {
                let _ = p.close_pane(backend, o);
            }
            GoResult {
                ok: true,
                pane: res.pane,
                error: None,
            }
        }
        Err(e) => {
            let e = e.trim().to_string();
            GoResult {
                ok: false,
                pane: None,
                error: Some(if e.is_empty() { "error".into() } else { e }),
            }
        }
    }
}

fn go_real(slug: &str, auto: bool) -> u8 {
    let env = std::env::vars().collect::<std::collections::HashMap<_, _>>();
    let backend = handoff_pane::detect_backend(&env).0;
    if !["wezterm", "tmux", "herdr"].contains(&backend.as_str()) {
        eprintln!("sem painel interativo ({backend}): ficar nesta sessão");
        return 1;
    }
    let origin = kf_orq::pane_backend::current_pane(&|k| std::env::var(k).ok()).map(|x| x.1);
    let mut p = handoff_spawn::RealPorts::new(&crate::root::vault_root());
    let r = go(&mut p, slug, origin.as_deref(), &backend, auto);
    if r.ok {
        println!("{}", r.pane.unwrap_or_default());
        0
    } else {
        eprintln!("falhou: {}", r.error.unwrap_or_default());
        1
    }
}

pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|x| x == "--help" || x == "-h") {
        println!("{HELP}");
        return 0;
    }
    match args.first().map(String::as_str) {
        Some("decide") => match parse_decide(&args[1..]) {
            Ok(d) => {
                let (state, reason) = decide(
                    &d.session,
                    expected().as_deref(),
                    d.context,
                    d.handed,
                    d.panel,
                    d.in_subagent,
                );
                println!("{state} {reason}");
                0
            }
            Err(e) => {
                eprintln!("{HELP}\nerro: {e}");
                2
            }
        },
        Some("go") if args.len() > 1 => {
            let auto = args[1..].iter().any(|a| a == "--auto");
            match args[1..].iter().find(|a| !a.starts_with("--")) {
                Some(slug) => go_real(slug, auto),
                None => {
                    eprintln!("{HELP}");
                    2
                }
            }
        }
        _ => {
            eprintln!("{HELP}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPUS: &str = "claude-opus-5-5";
    const SONNET: &str = "claude-sonnet-5-5";

    #[test]
    fn different_model_asks_handoff() {
        assert_eq!(
            decide(OPUS, Some(SONNET), false, false, true, false).0,
            "handoff"
        );
    }

    #[test]
    fn context_asks_handoff_even_with_right_model() {
        assert_eq!(
            decide(SONNET, Some(SONNET), true, false, true, false).0,
            "handoff"
        );
    }

    #[test]
    fn right_model_clean_session_stays() {
        assert_eq!(
            decide(SONNET, Some(SONNET), false, false, true, false).0,
            "ficar"
        );
    }

    #[test]
    fn handed_never_cycles() {
        assert_eq!(
            decide(OPUS, Some(SONNET), true, true, false, false).0,
            "ficar"
        );
    }

    #[test]
    fn no_expected_model_degrades_to_stay() {
        let (s, m) = decide(OPUS, None, false, false, true, false);
        assert_eq!(s, "ficar");
        assert!(m.contains("aviso"));
    }

    #[test]
    fn command_carries_mark_and_auto() {
        assert_eq!(command("abc", false), "/michi abc --handed");
        assert_eq!(command("abc", true), "/michi --auto abc --handed");
    }

    #[test]
    fn default_stays_in_session() {
        assert_eq!(
            decide(OPUS, Some(SONNET), false, false, false, false).0,
            "ficar"
        );
        assert_eq!(decide(SONNET, None, false, false, false, false).0, "ficar");
        assert!(!decide(OPUS, Some(SONNET), false, false, false, false)
            .1
            .contains("Agent"));
    }

    #[test]
    fn inside_subagent_stays() {
        assert_eq!(
            decide(OPUS, Some(SONNET), true, false, true, true).0,
            "ficar"
        );
    }

    #[test]
    fn parse_decide_flags() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = parse_decide(&a(&["--sessao", OPUS, "--painel", "--em-subagent"])).unwrap();
        assert!(d.panel && d.in_subagent && !d.handed && d.session == OPUS);
        assert!(parse_decide(&a(&["--painel"])).is_err());
    }

    struct Fake {
        calls: Vec<String>,
        fail: bool,
    }

    impl handoff_pane::Io for Fake {
        fn run(&mut self, argv: &[String], _e: &[(String, String)]) -> handoff_pane::Res<String> {
            self.calls.push(argv.join(" "));
            Ok(String::new())
        }
        fn sleep(&mut self, _s: f64) {}
    }

    impl handoff_spawn::Ports for Fake {
        fn ensure_worktree(&mut self, slug: &str) -> Result<String, String> {
            if self.fail {
                return Err("boom".into());
            }
            Ok(format!("/wt/{slug}"))
        }
        fn claude_cmd(&mut self, _s: &str) -> Vec<String> {
            vec!["claude".into()]
        }
        fn open_pane(&mut self, _b: &str, _c: &[String], _w: &str) -> Result<String, String> {
            Ok("p1".into())
        }
        fn herdr_new_pane(&mut self, _c: &str) -> Option<String> {
            Some("h1".into())
        }
        fn herdr_launch(&mut self, _p: &str, _c: &str, _cl: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn herdr_prompt(&mut self, p: &str, t: &str) -> Result<(), kf_orq::herdr::HerdrErro> {
            self.calls.push(format!("prompt {p} {t}"));
            Ok(())
        }
        fn register(&mut self, _b: &str, _s: &str, _p: &str, _c: &str) -> Option<String> {
            None
        }
        fn copy(&mut self, _t: &str) {}
        fn close_pane(&mut self, b: &str, p: &str) -> Result<(), String> {
            self.calls.push(format!("close {b} {p}"));
            Ok(())
        }
        fn say(&mut self, _l: &str) {}
    }

    #[test]
    fn go_ok_closes_origin_after_prompt() {
        let mut f = Fake {
            calls: vec![],
            fail: false,
        };
        let r = go(&mut f, "abc", Some("o1"), "herdr", true);
        assert!(r.ok && r.pane.as_deref() == Some("h1"));
        let p = f
            .calls
            .iter()
            .position(|c| c == "prompt h1 /michi --auto abc --handed");
        let c = f.calls.iter().position(|c| c == "close herdr o1");
        assert!(p.is_some() && c.is_some() && p < c);
    }

    #[test]
    fn go_failure_keeps_origin() {
        let mut f = Fake {
            calls: vec![],
            fail: true,
        };
        let r = go(&mut f, "abc", Some("o1"), "herdr", false);
        assert!(!r.ok && r.error.as_deref() == Some("boom"));
        assert!(!f.calls.iter().any(|c| c.starts_with("close")));
    }

    #[test]
    fn go_without_origin_closes_nothing() {
        let mut f = Fake {
            calls: vec![],
            fail: false,
        };
        assert!(go(&mut f, "abc", None, "herdr", false).ok);
        assert!(!f.calls.iter().any(|c| c.starts_with("close")));
    }
}
