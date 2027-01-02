use crate::json::{self, Json};
use std::io::{Read, Write};

const COMMAND_BREAKS: [char; 7] = ['\n', ';', '&', '|', '(', ')', '`'];

fn close_at(words: &[&str]) -> Option<usize> {
    (1..words.len())
        .find(|&i| words[i] == "sp-fechar" && words[i - 1].to_ascii_lowercase().ends_with("kf"))
}

fn close_invocations(command: &str) -> Vec<Vec<String>> {
    command
        .replace("\\\n", " ")
        .split(COMMAND_BREAKS)
        .filter_map(|segment| {
            let words: Vec<&str> = segment
                .split_whitespace()
                .map(|w| w.trim_matches(['"', '\'', '{', '}', '$']))
                .collect();
            let at = close_at(&words)?;
            Some(words[at + 1..].iter().map(|w| w.to_string()).collect())
        })
        .collect()
}

pub(crate) fn decide(command: &str) -> Option<String> {
    let invocations: Vec<Vec<String>> = close_invocations(command)
        .into_iter()
        .filter(|args| {
            !args
                .iter()
                .any(|a| matches!(a.as_str(), "-h" | "--help" | "--check"))
        })
        .collect();
    let missing: Vec<String> = invocations
        .iter()
        .filter_map(|args| kf_orq::sp_close::check(args).ok())
        .flatten()
        .collect();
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
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz --check"), None);
    }

    #[test]
    fn the_agent_may_close_with_a_waiver() {
        for command in [
            "cd x && kf sp-fechar no-such-slug-zzz --sem-fases why",
            "kf sp-fechar no-such-slug-zzz --sem-prova why",
        ] {
            assert_eq!(decide(command), None, "{command}");
        }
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
            close_invocations("kf sp-fechar demo && echo --sem-fases")[0],
            vec!["demo"]
        );
    }

    #[test]
    fn unknown_slug_does_not_block() {
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz"), None);
    }
}
