use crate::json::{self, Json};
use std::io::{Read, Write};

const WAIVERS: [&str; 2] = ["--sem-fases", "--sem-prova"];

const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "eval", "ssh"];

struct Heredoc {
    delimiter: String,
    quoted: bool,
    feeds_shell: bool,
}

#[derive(Default)]
struct Lexer {
    commands: Vec<Vec<String>>,
    words: Vec<String>,
    word: String,
    has_word: bool,
    pending: Vec<Heredoc>,
    piped: Vec<String>,
    line_has_shell: bool,
}

fn is_shell(word: &str) -> bool {
    SHELLS.contains(&word.rsplit('/').next().unwrap_or(word))
}

fn closing_paren(chars: &[char], from: usize) -> usize {
    let mut depth = 1;
    let mut quote = None;
    let mut i = from;
    while i < chars.len() {
        match (quote, chars[i]) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => i += 1,
            (None, c @ ('\'' | '"')) => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

impl Lexer {
    fn push(&mut self, c: char) {
        self.word.push(c);
        self.has_word = true;
    }

    fn end_word(&mut self) {
        if !self.has_word {
            return;
        }
        let word = std::mem::take(&mut self.word);
        self.has_word = false;
        self.line_has_shell |= is_shell(&word);
        self.words.push(word);
    }

    fn end_command(&mut self, piped_on: bool) {
        self.end_word();
        if !self.words.is_empty() {
            self.piped.extend(
                self.words
                    .iter()
                    .filter(|w| w.contains("sp-fechar") && w.contains(char::is_whitespace))
                    .cloned(),
            );
            if self.words.iter().any(|w| is_shell(w)) {
                for text in std::mem::take(&mut self.piped) {
                    self.commands.extend(lex(&text));
                }
            } else if !piped_on {
                self.piped.clear();
            }
            self.commands.push(std::mem::take(&mut self.words));
        }
    }

    fn substitution(&mut self, chars: &[char], at: usize) -> Option<usize> {
        if chars[at] == '$' && chars.get(at + 1) == Some(&'(') {
            let end = closing_paren(chars, at + 2);
            if chars.get(at + 2) != Some(&'(') {
                let inner: String = chars[at + 2..end].iter().collect();
                self.commands.extend(lex(&inner));
            }
            self.push('$');
            return Some(end + 1);
        }
        if chars[at] == '`' {
            let end = (at + 1..chars.len())
                .find(|&i| chars[i] == '`')
                .unwrap_or(chars.len());
            let inner: String = chars[at + 1..end].iter().collect();
            self.commands.extend(lex(&inner));
            self.push('$');
            return Some(end + 1);
        }
        None
    }

    fn heredoc(&mut self, chars: &[char], mut i: usize) -> usize {
        while matches!(chars.get(i), Some('-' | ' ' | '\t')) {
            i += 1;
        }
        let (mut delimiter, mut quoted) = (String::new(), false);
        while let Some(&c) = chars.get(i) {
            if c.is_whitespace() || ";&|<>()".contains(c) {
                break;
            }
            if matches!(c, '\'' | '"' | '\\') {
                quoted = true;
            } else {
                delimiter.push(c);
            }
            i += 1;
        }
        self.end_word();
        let feeds_shell = self.words.iter().any(|w| is_shell(w));
        if !delimiter.is_empty() {
            self.pending.push(Heredoc {
                delimiter,
                quoted,
                feeds_shell,
            });
        }
        i
    }

    fn bodies(&mut self, chars: &[char], mut i: usize) -> usize {
        for doc in std::mem::take(&mut self.pending) {
            let rest: String = chars[i..].iter().collect();
            let mut body = String::new();
            let mut used = 0;
            let mut closed = false;
            for line in rest.split_inclusive('\n') {
                used += line.chars().count();
                if line.trim() == doc.delimiter {
                    closed = true;
                    break;
                }
                body.push_str(line);
            }
            i += used;
            if doc.feeds_shell || self.line_has_shell || !closed {
                self.commands.extend(lex(&body));
            } else if !doc.quoted {
                let inner: Vec<char> = body.chars().collect();
                let mut scan = Lexer::default();
                let mut at = 0;
                while at < inner.len() {
                    at = scan.substitution(&inner, at).unwrap_or(at + 1);
                }
                self.commands.append(&mut scan.commands);
            }
        }
        i
    }
}

fn lex(command: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = command.chars().collect();
    let mut lexer = Lexer::default();
    let mut quote = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            } else {
                lexer.push(c);
            }
            i += 1;
            continue;
        }
        if c == '\\' {
            if let Some(n) = next.filter(|n| *n != '\n') {
                lexer.push(n);
            }
            i += 2;
            continue;
        }
        if let Some(after) = lexer.substitution(&chars, i) {
            i = after;
            continue;
        }
        if quote == Some('"') {
            if c == '"' {
                quote = None;
            } else {
                lexer.push(c);
            }
            i += 1;
            continue;
        }
        match c {
            '#' if !lexer.has_word => {
                while chars.get(i).is_some_and(|c| *c != '\n') {
                    i += 1;
                }
                continue;
            }
            '\'' | '"' => {
                quote = Some(c);
                lexer.has_word = true;
            }
            '\n' => {
                lexer.end_command(false);
                i = lexer.bodies(&chars, i + 1);
                lexer.line_has_shell = false;
                continue;
            }
            '<' if next == Some('<') && chars.get(i + 2) == Some(&'<') => {
                lexer.end_word();
                i += 3;
                continue;
            }
            '<' if next == Some('<') => {
                i = lexer.heredoc(&chars, i + 2);
                continue;
            }
            '>' | '<' => {
                lexer.end_word();
                if matches!(next, Some('&' | '|')) {
                    i += 1;
                }
            }
            '&' if next == Some('>') => lexer.end_word(),
            '|' if next == Some('|') => {
                lexer.end_command(false);
                i += 1;
            }
            '|' => lexer.end_command(true),
            ';' | '&' | '(' | ')' => lexer.end_command(false),
            c if c.is_whitespace() => lexer.end_word(),
            c => lexer.push(c),
        }
        i += 1;
    }
    lexer.end_command(false);
    lexer.commands
}

fn close_invocations(command: &str) -> Vec<Vec<String>> {
    lex(command)
        .into_iter()
        .filter_map(|words| {
            let at = words.iter().enumerate().position(|(i, w)| {
                w == "sp-fechar"
                    && i > 0
                    && words[i - 1]
                        .to_ascii_lowercase()
                        .trim_end_matches('}')
                        .ends_with("kf")
            })?;
            Some(words[at + 1..].to_vec())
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
    fn quoting_redirections_and_heredocs_do_not_hide_a_waiver() {
        for command in [
            "kf sp-fechar $(basename x) --sem-fases y",
            "kf sp-fechar x --msg \"a & b\" --sem-fases y",
            "kf sp-fechar x 2>&1 --sem-fases y",
            "cat <<EOF>f\nt\nEOF\nkf sp-fechar x --sem-fases y",
            "cat <<EOF; true\nt\nEOF\nkf sp-fechar x --sem-fases y",
            "cat <<\\EOF\nt\nEOF\nkf sp-fechar x --sem-fases y",
            "echo $((1<<2))\nkf sp-fechar x --sem-fases y",
            "cat <<EOF\n$(kf sp-fechar x --sem-fases y)\nEOF",
            "bash -c \"kf sp-fechar x --sem-fases y\"",
        ] {
            assert!(decide(command).is_some(), "{command}");
        }
        assert!(decide("cat <<'EOF'\n$(kf sp-fechar x --sem-fases y)\nEOF").is_none());
        for command in [
            "# don't stop\nkf sp-fechar x --sem-fases y",
            "true # it's ok\nkf sp-fechar x --sem-fases y",
            "kf sp-fechar x --sem-fases y # --help",
            "echo 'kf sp-fechar x --sem-fases y' | bash",
            "cat <<EOF | bash\nkf sp-fechar x --sem-fases y\nEOF",
        ] {
            assert!(decide(command).is_some(), "{command}");
        }
        assert!(decide("git commit -m 'kf sp-fechar x --sem-fases y'").is_none());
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
