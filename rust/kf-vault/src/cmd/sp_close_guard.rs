use crate::json::{self, Json};
use std::io::{Read, Write};

const WAIVERS: [&str; 2] = ["--sem-fases", "--sem-prova"];

const COMMAND_BREAKS: [char; 7] = ['\n', ';', '&', '|', '(', ')', '`'];
const WORD_BREAKS: [char; 9] = ['"', '\'', '\\', '$', '{', '}', '<', '>', '='];

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| {
        c.is_whitespace() || COMMAND_BREAKS.contains(&c) || WORD_BREAKS.contains(&c)
    })
    .filter(|w| !w.is_empty())
    .collect()
}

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

fn waiver_beside_close(command: &str) -> Option<&str> {
    let words = words(command);
    close_at(&words)?;
    words.into_iter().find(|w| WAIVERS.contains(w))
}

pub(crate) fn decide(command: &str) -> Option<String> {
    if let Some(w) = waiver_beside_close(command) {
        return Some(format!(
            "sp-close-guard: {w} is a waiver only the user may grant; fill the SP, or have the user run the command in their own shell (an agent is refused even after approval)"
        ));
    }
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
    fn waiver_is_blocked_anywhere_beside_a_close() {
        for command in [
            "echo sp-fechar; kf sp-fechar x --sem-fases y",
            "kf sp-fechar --help; kf sp-fechar x --sem-fases y",
            "cd /tmp\nS=x\nkf sp-fechar $S --sem-fases y &",
            "(cd /tmp&&\"$KF\" sp-fechar x --sem-prova y)",
            "nohup kf sp-fechar x \\\n --sem-fases=y >log 2>&1 &",
            "kf sp-fechar $(basename x) --sem-fases y",
            "kf sp-fechar x --msg \"a & b\" --sem-fases y",
            "kf sp-fechar x 2>&1 --sem-fases y",
            "git commit -m \"$(cat <<'EOF'\ndon't\nEOF\n)\"\nkf sp-fechar x --sem-fases y",
            "echo $'it\\'s'\nkf sp-fechar x --sem-fases y",
            "cat <<'EOF'\n  EOF\ndon't\nEOF\nkf sp-fechar x --sem-fases y",
            "# don't stop\nkf sp-fechar x --sem-fases y",
            "kf sp-fechar x --sem-fases y # --help",
            "bash <(echo 'kf sp-fechar x --sem-fases y')",
            "herdr pane run 1 'kf sp-fechar x --sem-fases y'",
            "tmux send-keys 'kf sp-fechar x --sem-fases y' Enter",
            "echo 'kf sp-fechar x --sem-fases y' | bash",
        ] {
            assert!(decide(command).is_some(), "{command}");
        }
        assert!(decide("grep -- --sem-fases notes.md").is_none());
    }

    #[test]
    fn ignores_other_commands() {
        assert_eq!(decide("kf sp-list"), None);
        assert_eq!(decide("echo sp-fechar"), None);
        assert_eq!(decide("kf sp-fechar --help"), None);
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz --check"), None);
    }

    #[test]
    fn blocks_waivers() {
        let m = decide("cd x && kf sp-fechar demo --sem-fases").unwrap();
        assert!(m.contains("--sem-fases"), "{m}");
        assert!(m.contains("run the command in their own shell"), "{m}");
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
            close_invocations("kf sp-fechar demo && echo --sem-fases")[0],
            vec!["demo"]
        );
    }

    #[test]
    fn unknown_slug_does_not_block() {
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz"), None);
    }
}
