use regex::Regex;
use std::borrow::Cow;
use std::sync::OnceLock;

const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "dash", "ksh", "fish", "eval"];

fn runs_nested_shell(command: &str) -> bool {
    command
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .any(|word| SHELLS.contains(&word) || word == "ssh")
}

fn arithmetic() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^\$\(\(\s*\(?\s*\$?\w+\s*\)?(\s*[-+*/%]\s*\(?\s*\$?\w+\s*\)?)*\s*\)\)")
            .unwrap()
    })
}

pub(crate) fn blank(command: &str) -> Cow<'_, str> {
    if command.contains("$'") || runs_nested_shell(command) {
        return Cow::Borrowed(command);
    }
    match blank_literals(command) {
        Some(text) => Cow::Owned(text),
        None => Cow::Borrowed(command),
    }
}

fn blank_literals(command: &str) -> Option<String> {
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::with_capacity(command.len());
    let mut heredocs: Vec<String> = Vec::new();
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            chars.get(i + 1)?;
            out.push('_');
            i += 2;
            continue;
        }
        if c == '$' && chars.get(i + 1) == Some(&'(') && chars.get(i + 2) == Some(&'(') {
            let end = (i..chars.len())
                .find(|&k| chars[k] == '\n')
                .unwrap_or(chars.len());
            let line: String = chars[i..end].iter().collect();
            if let Some(m) = arithmetic().find(&line) {
                out.push('_');
                i += m.as_str().chars().count();
                continue;
            }
        }
        if in_double {
            in_double = c != '"';
            out.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_double = true;
                out.push(c);
                i += 1;
            }
            '\'' => {
                let close = (i + 1..chars.len()).find(|&k| chars[k] == '\'')?;
                out.push('_');
                i = close + 1;
            }
            '#' if i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == ';' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '\n' => {
                out.push('\n');
                i = super::skip_heredocs(&chars, i + 1, &mut heredocs);
            }
            '<' if chars.get(i + 1) == Some(&'<') && chars.get(i + 2) == Some(&'<') => {
                out.push_str("<<<");
                i += 3;
            }
            '<' => match super::heredoc_tag(&chars, i) {
                Some((tag, next)) => {
                    heredocs.push(tag);
                    out.push(' ');
                    i = next;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    (!in_double).then_some(out)
}
