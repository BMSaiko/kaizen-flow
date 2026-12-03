use crate::modelos;
use std::process::Command;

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

pub fn decide(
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

fn go_bridge(args: &[String]) -> u8 {
    let script = crate::root::vault_root()
        .join("scripts")
        .join("michi_handoff_auto.py");
    match Command::new("python")
        .arg("-I")
        .arg(script)
        .arg("go")
        .args(args)
        .status()
    {
        Ok(s) => s.code().unwrap_or(1) as u8,
        Err(e) => {
            eprintln!("erro: python: {e}");
            1
        }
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
        Some("go") if args.len() > 1 => go_bridge(&args[1..]),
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
}
