use crate::json::{self, Json};
use std::io::{Read, Write};

const WAIVERS: [&str; 2] = ["--sem-fases", "--sem-prova"];

fn tokens_after_close(command: &str) -> Option<Vec<String>> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "sp-fechar")?;
    if at == 0 || !words[at - 1].ends_with("kf") {
        return None;
    }
    Some(
        words[at + 1..]
            .iter()
            .take_while(|w| !matches!(**w, "&&" | "||" | ";" | "|"))
            .map(|w| w.trim_matches(|c| c == '"' || c == '\'').to_string())
            .collect(),
    )
}

pub(crate) fn decide(command: &str) -> Option<String> {
    let args = tokens_after_close(command)?;
    if args.iter().any(|a| a == "-h" || a == "--help") {
        return None;
    }
    if let Some(w) = args
        .iter()
        .find(|a| WAIVERS.contains(&a.split('=').next().unwrap_or(a)))
    {
        return Some(format!(
            "sp-close-guard: {w} is a waiver only the user may grant; ask with AskUserQuestion or fill the SP"
        ));
    }
    let missing = kf_orq::sp_close::check(&args).ok()?;
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "sp-close-guard: SP not ready to close, fix before kf sp-fechar:\n{}",
        missing.join("\n")
    ))
}

pub fn handle(text: &str) -> (u8, Option<String>) {
    let Ok(payload) = json::parse(if text.trim().is_empty() { "{}" } else { text }) else {
        return (0, None);
    };
    if payload.get("tool_name").and_then(Json::as_str) != Some("Bash") {
        return (0, None);
    }
    let Some(command) = payload
        .get("tool_input")
        .and_then(|i| i.get("command"))
        .and_then(Json::as_str)
    else {
        return (0, None);
    };
    match decide(command) {
        Some(m) => (2, Some(m)),
        None => (0, None),
    }
}

pub fn run(_args: &[String]) -> u8 {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let (rc, message) = handle(&String::from_utf8_lossy(&bytes));
    if let Some(m) = message {
        let _ = writeln!(std::io::stderr(), "{m}");
    }
    rc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_other_commands() {
        assert_eq!(decide("kf sp-list"), None);
        assert_eq!(decide("echo sp-fechar"), None);
        assert_eq!(decide("kf sp-fechar --help"), None);
    }

    #[test]
    fn blocks_waivers() {
        let m = decide("cd x && kf sp-fechar demo --sem-fases").unwrap();
        assert!(m.contains("--sem-fases"), "{m}");
        assert!(decide("kf sp-fechar demo --sem-prova \"x\"").is_some());
    }

    #[test]
    fn auto_evidence_is_not_a_waiver() {
        assert_eq!(
            decide("kf sp-fechar no-such-slug-zzz --auto-evidencia"),
            None
        );
    }

    #[test]
    fn stops_at_pipeline_separator() {
        assert_eq!(
            tokens_after_close("kf sp-fechar demo && echo --sem-fases").unwrap(),
            vec!["demo"]
        );
    }

    #[test]
    fn unknown_slug_does_not_block() {
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz"), None);
    }
}
