//! Semântica de texto do Python partilhada por todos os crates: `str.splitlines`.

pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

fn separador(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\u{b}'
            | '\u{c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// `str.splitlines(keepends=True)` do Python.
pub fn splitlines_keep(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut ini = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if !separador(c) {
            continue;
        }
        let mut fim = i + c.len_utf8();
        if c == '\r' && it.peek().is_some_and(|&(_, n)| n == '\n') {
            fim += 1;
            it.next();
        }
        out.push(&s[ini..fim]);
        ini = fim;
    }
    if ini < s.len() {
        out.push(&s[ini..]);
    }
    out
}

/// `str.splitlines()` do Python: cada linha sem o separador; sem elemento final vazio.
pub fn splitlines(s: &str) -> Vec<&str> {
    splitlines_keep(s)
        .into_iter()
        .map(|l| {
            if let Some(r) = l.strip_suffix("\r\n") {
                return r;
            }
            match l.chars().next_back() {
                Some(c) if separador(c) => &l[..l.len() - c.len_utf8()],
                _ => l,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_also_removes_the_information_separators() {
        assert_eq!(strip("\u{1c}\u{1f} a \u{1d}\n"), "a");
        assert_eq!(strip("\u{1b}a"), "\u{1b}a");
    }

    #[test]
    fn splitlines_como_o_python() {
        assert_eq!(
            splitlines("a\nb\r\nc\rd\x0be\u{2028}f\n"),
            vec!["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(splitlines("a\n\nb"), vec!["a", "", "b"]);
        assert!(splitlines("").is_empty());
        assert_eq!(splitlines("\n"), vec![""]);
        assert_eq!(splitlines("a\r\nb\u{b}c\n"), vec!["a", "b", "c"]);
        assert_eq!(splitlines("a\r\nb\rc\nd"), vec!["a", "b", "c", "d"]);
        assert_eq!(splitlines("a\n"), vec!["a"]);
        assert_eq!(splitlines("a\x0bb\u{2028}c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn splitlines_keep_como_o_python() {
        assert_eq!(splitlines_keep("a\r\nb"), vec!["a\r\n", "b"]);
        assert!(splitlines_keep("").is_empty());
        assert_eq!(splitlines_keep("a\n\nb"), vec!["a\n", "\n", "b"]);
        assert_eq!(splitlines_keep("a\r\nb\rc"), vec!["a\r\n", "b\r", "c"]);
    }
}
