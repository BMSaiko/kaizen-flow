//! Semântica de texto do Python que o contrato byte a byte exige (`str.strip`, `str.splitlines`, leitura com newlines universais).

/// `str.isspace` do Python: espaço Unicode mais os separadores `\x1c`-`\x1f`.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()` do Python.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// Texto lido com `read_text`: `\r\n` e `\r` viram `\n`.
pub fn universal_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

pub use kf_core::pytext::splitlines;

/// `repr()` de uma `str` do Python (o suficiente para itens de uma lista: aspas, escapes e controlos).
pub fn repr(s: &str) -> String {
    let aspas = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(aspas);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == aspas => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push(aspas);
    out
}

/// Like `repr`, but leaves control characters other than `\\`, `\n`, `\r`, `\t` unescaped.
pub fn repr_laxo(s: &str) -> String {
    let aspas = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(aspas);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == aspas => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(aspas);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_laxo_golden() {
        assert_eq!(repr_laxo("a\\b"), "'a\\\\b'");
        assert_eq!(repr_laxo("a\nb\tc\rd"), "'a\\nb\\tc\\rd'");
        assert_eq!(repr_laxo("it's"), "\"it's\"");
        assert_eq!(repr_laxo("it's \"x\""), "'it\\'s \"x\"'");
        assert_eq!(repr_laxo("a\x01b\x7f"), "'a\x01b\x7f'");
        assert_eq!(repr("a\x01b\x7f"), "'a\\x01b\\x7f'");
    }

    #[test]
    fn strip_inclui_separadores_de_ficheiro() {
        assert_eq!(strip("\x1c a b \u{2003}"), "a b");
    }

    #[test]
    fn newlines_universais() {
        assert_eq!(universal_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
    }

    #[test]
    fn repr_escolhe_aspas_e_escapa() {
        assert_eq!(repr("sempre"), "'sempre'");
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("a\\b"), "'a\\\\b'");
        assert_eq!(repr("a\x01"), "'a\\x01'");
    }
}
