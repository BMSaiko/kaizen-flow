use crate::json::{self, Json};
use std::io::{Read, Write};

const WAIVERS: [&str; 2] = ["--sem-fases", "--sem-prova"];

const SHELLS: [&str; 4] = ["sh", "bash", "zsh", "dash"];

fn heredoc_delimiter(line: &str) -> Option<String> {
    let at = line.find("<<")?;
    let rest = &line[at + 2..];
    if rest.starts_with('<') {
        return None;
    }
    let word = rest
        .trim_start_matches('-')
        .split_whitespace()
        .next()?
        .trim_matches(['"', '\'']);
    let feeds_shell = line
        .split_whitespace()
        .any(|w| SHELLS.contains(&w.rsplit('/').next().unwrap_or(w)));
    (!word.is_empty() && !feeds_shell).then(|| word.to_string())
}

fn without_heredoc_data(command: &str) -> String {
    let mut out = String::new();
    let mut until: Option<String> = None;
    for line in command.lines() {
        match &until {
            Some(end) if line.trim() == end => until = None,
            Some(_) => {}
            None => {
                out.push_str(line);
                out.push('\n');
                until = heredoc_delimiter(line);
            }
        }
    }
    out
}

fn close_invocations(command: &str) -> Vec<Vec<String>> {
    let joined = without_heredoc_data(command).replace("\\\n", " ");
    joined
        .split(['\n', ';', '&', '|', '(', ')', '`'])
        .filter_map(|segment| {
            let words: Vec<&str> = segment
                .split_whitespace()
                .map(|w| w.trim_matches(['"', '\'']))
                .collect();
            let at = words.iter().enumerate().position(|(i, w)| {
                *w == "sp-fechar"
                    && i > 0
                    && words[i - 1]
                        .to_ascii_lowercase()
                        .trim_end_matches('}')
                        .ends_with("kf")
            })?;
            Some(words[at + 1..].iter().map(|w| w.to_string()).collect())
        })
        .collect()
}

pub(crate) fn decide(command: &str) -> Option<String> {
    let invocations: Vec<Vec<String>> = close_invocations(command)
        .into_iter()
        .filter(|args| !args.iter().any(|a| a == "-h" || a == "--help"))
        .collect();
    if let Some(w) = invocations
        .iter()
        .flatten()
        .find(|a| WAIVERS.contains(&a.split('=').next().unwrap_or(a)))
    {
        return Some(format!(
            "sp-close-guard: {w} is a waiver only the user may grant; ask with AskUserQuestion or fill the SP"
        ));
    }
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
    fn waiver_is_blocked_anywhere_in_a_compound_command() {
        for command in [
            "echo sp-fechar; kf sp-fechar x --sem-fases y",
            "kf sp-fechar --help; kf sp-fechar x --sem-fases y",
            "cd /tmp\nS=x\nkf sp-fechar $S --sem-fases y &",
            "(cd /tmp&&\"$KF\" sp-fechar x --sem-prova y)",
            "nohup kf sp-fechar x \\\n --sem-fases=y >log 2>&1 &",
            "bash <<EOF\nkf sp-fechar x --sem-fases y\nEOF",
            "cat <<EOF\ntext\nEOF\nkf sp-fechar x --sem-fases y",
        ] {
            assert!(decide(command).is_some(), "{command}");
        }
    }

    #[test]
    fn heredoc_data_is_not_a_command() {
        assert!(decide("cat > f <<'EOF'\nkf sp-fechar x --sem-fases y\nEOF").is_none());
    }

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
            close_invocations("kf sp-fechar demo && echo --sem-fases")[0],
            vec!["demo"]
        );
    }

    #[test]
    fn unknown_slug_does_not_block() {
        assert_eq!(decide("kf sp-fechar no-such-slug-zzz"), None);
    }
}
