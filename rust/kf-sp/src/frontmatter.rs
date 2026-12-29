//! Frontmatter de um SP: campos de topo como texto (sem comentários `# ...` nem aspas).

use crate::pytext::{is_space, splitlines, strip};
use std::collections::HashMap;
use std::fmt;

/// O texto não abre com uma cerca `---`.
#[derive(Debug, PartialEq, Eq)]
pub struct SemFrontmatter;

impl fmt::Display for SemFrontmatter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("frontmatter em falta")
    }
}

impl std::error::Error for SemFrontmatter {}

/// Campos do frontmatter (a última ocorrência de uma chave ganha).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Frontmatter(HashMap<String, String>);

impl Frontmatter {
    /// Valor do campo, se existe (pode ser "").
    pub fn get(&self, chave: &str) -> Option<&str> {
        self.0.get(chave).map(String::as_str)
    }

    /// Valor do campo ou "" (como `fm.get(k, "")`).
    pub fn texto(&self, chave: &str) -> &str {
        self.get(chave).unwrap_or("")
    }

    /// Campo presente e não vazio (a verdade do `fm.get(k)` do Python).
    pub fn tem(&self, chave: &str) -> bool {
        !self.texto(chave).is_empty()
    }

    /// Campo presente, mesmo vazio (`k in fm`).
    pub(crate) fn contem(&self, chave: &str) -> bool {
        self.0.contains_key(chave)
    }

    /// Sem nenhum campo.
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }
}

/// Cita um valor YAML quando preciso (aspas simples, `'` duplicada); caso contrário devolve-o tal qual.
pub(crate) fn yaml_citar(v: &str) -> String {
    let v = v.trim();
    if precisa_aspas(v) {
        format!("'{}'", v.replace('\'', "''"))
    } else {
        v.to_string()
    }
}

fn precisa_aspas(v: &str) -> bool {
    if v.is_empty() {
        return true;
    }
    if v.contains(": ") || v.ends_with(':') || v.contains(" #") || v.contains('\t') {
        return true;
    }
    if v.chars().next().is_some_and(|c| {
        matches!(
            c,
            '-' | '?'
                | ':'
                | ','
                | '['
                | ']'
                | '{'
                | '}'
                | '#'
                | '&'
                | '*'
                | '!'
                | '|'
                | '>'
                | '\''
                | '"'
                | '%'
                | '@'
                | '`'
        ) || c.is_whitespace()
    }) {
        return true;
    }
    v.contains('\'') || v.contains('"') || v.ends_with(' ')
}

/// Valor escalar sem aspas nem comentário final: citação `'...'`/`"..."` com escapes (`''`, `\"`, `\\`) ou texto simples (corta só o comentário ` #...`).
pub(crate) fn desasparar(bruto: &str) -> String {
    let v = strip(bruto);
    let mut chars = v.char_indices().peekable();
    match chars.peek().map(|&(_, c)| c) {
        Some('\'') => {
            chars.next();
            let mut out = String::new();
            while let Some(&(_, c)) = chars.peek() {
                if c == '\'' {
                    if chars.clone().nth(1).is_some_and(|(_, n)| n == '\'') {
                        chars.next();
                        chars.next();
                        out.push('\'');
                        continue;
                    }
                    chars.next();
                    break;
                }
                out.push(c);
                chars.next();
            }
            out
        }
        Some('"') => {
            chars.next();
            let mut out = String::new();
            while let Some(&(_, c)) = chars.peek() {
                if c == '"' {
                    chars.next();
                    break;
                }
                if c == '\\' {
                    chars.next();
                    if let Some(&(_, n)) = chars.peek() {
                        out.push(match n {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            other => other,
                        });
                        chars.next();
                        continue;
                    }
                }
                out.push(c);
                chars.next();
            }
            out
        }
        _ => {
            let chars: Vec<(usize, char)> = v.char_indices().collect();
            let mut corte = v.len();
            for (k, &(_, c)) in chars.iter().enumerate() {
                if c == '#' && k > 0 && is_space(chars[k - 1].1) {
                    let mut j = k;
                    while j > 0 && is_space(chars[j - 1].1) {
                        j -= 1;
                    }
                    corte = chars[j].0;
                    break;
                }
            }
            v[..corte].to_string()
        }
    }
}

/// Valor sem comentário final (`\s+#...`) e sem aspas simples/duplas nas pontas.
fn valor_limpo(bruto: &str) -> String {
    desasparar(bruto)
}

/// Linhas do frontmatter (sem as cercas); vazio se o texto não abre com `---`. Um frontmatter por fechar lê até ao fim.
pub fn linhas(texto: &str) -> Vec<&str> {
    let todas = splitlines(texto);
    if todas.first().map(|l| strip(l)) != Some("---") {
        return Vec::new();
    }
    todas[1..]
        .iter()
        .copied()
        .take_while(|l| strip(l) != "---")
        .collect()
}

/// Lê o frontmatter de `texto` (já com newlines universais).
pub fn gate_timeout(texto: &str, fallback: u64) -> u64 {
    linhas(texto)
        .iter()
        .find_map(|l| l.strip_prefix("timeout:"))
        .and_then(|v| strip(v).parse().ok())
        .unwrap_or(fallback)
}

pub fn parse(texto: &str) -> Result<Frontmatter, SemFrontmatter> {
    if splitlines(texto).first().map(|l| strip(l)) != Some("---") {
        return Err(SemFrontmatter);
    }
    let mut campos = HashMap::new();
    for linha in linhas(texto) {
        if let Some((chave, valor)) = linha.split_once(':') {
            let chave = strip(chave);
            if !chave.is_empty() {
                campos.insert(chave.to_string(), valor_limpo(valor));
            }
        }
    }
    Ok(Frontmatter(campos))
}

/// `parse_list` do Python: `[a, b]` ou `a, b` → itens sem vazios; respeita aspas simples e duplas.
pub fn parse_list(valor: Option<&str>) -> Vec<String> {
    let v = valor.unwrap_or("").trim();
    let v = v.strip_prefix('[').unwrap_or(v);
    let v = v.strip_suffix(']').unwrap_or(v);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = v.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                if chars.peek() == Some(&q) {
                    cur.push(q);
                    chars.next();
                } else {
                    quote = None;
                }
            } else {
                cur.push(c);
            }
            continue;
        }
        match c {
            '\'' | '"' if cur.trim().is_empty() => quote = Some(c),
            ',' => {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    out.push(t);
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        out.push(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campos_validos_sem_aspas_nem_comentarios() {
        let fm =
            parse("---\nstatus: TODO\nproject: \"atlas\" # x\npriority: 'P2'\n---\ncorpo").unwrap();
        assert_eq!(fm.get("status"), Some("TODO"));
        assert_eq!(fm.get("project"), Some("atlas"));
        assert_eq!(fm.get("priority"), Some("P2"));
    }

    #[test]
    fn sem_cerca_e_erro() {
        assert_eq!(parse("# só corpo\n"), Err(SemFrontmatter));
        assert_eq!(parse(""), Err(SemFrontmatter));
    }

    #[test]
    fn missing_field_and_empty_field() {
        let fm = parse("---\na:\nb: x\n---\n").unwrap();
        assert!(fm.contem("a") && !fm.tem("a") && fm.tem("b") && !fm.contem("c"));
    }

    #[test]
    fn cardinal_only_counts_with_space_before() {
        let fm = parse("---\na: at#las\nb: x   # c\nc: #so\n---\n").unwrap();
        assert_eq!(
            (fm.texto("a"), fm.texto("b"), fm.texto("c")),
            ("at#las", "x", "#so")
        );
    }

    #[test]
    fn frontmatter_to_close_reads_to_end() {
        let fm = parse("---\na: 1\nb: 2\n").unwrap();
        assert_eq!((fm.texto("a"), fm.texto("b")), ("1", "2"));
    }

    #[test]
    fn yaml_quote_and_unquote_round_trip() {
        for v in [
            "cargo test",
            "cargo test: fast",
            "echo 'x' y",
            "echo \"x\"",
            "a # b",
            "it's",
            "- x",
            "{a: 1}",
            "",
            "  espaços  ",
        ] {
            let citado = yaml_citar(v);
            assert_eq!(
                desasparar(&citado),
                v.trim(),
                "round trip de {v:?} via {citado:?}"
            );
        }
    }

    #[test]
    fn yaml_citar_so_cita_quando_preciso() {
        assert_eq!(yaml_citar("cargo test"), "cargo test");
        assert_eq!(yaml_citar("cargo test: fast"), "'cargo test: fast'");
        assert_eq!(yaml_citar("echo 'x'"), "'echo ''x'''");
    }

    #[test]
    fn unquote_citation_with_comment_and_spaces() {
        assert_eq!(desasparar("'cargo test # fast'"), "cargo test # fast");
        assert_eq!(desasparar("'a' # comentario"), "a");
        assert_eq!(desasparar("\"a\\\"b\""), "a\"b");
    }

    #[test]
    fn ultima_chave_ganha_e_chave_vazia_ignora() {
        let fm = parse("---\na: 1\na: 2\n: x\nsem separador\n---\n").unwrap();
        assert_eq!(fm.texto("a"), "2");
        assert!(!fm.contem(""));
    }

    #[test]
    fn depends_on_lists() {
        assert_eq!(parse_list(Some("[a, b ,,c]")), vec!["a", "b", "c"]);
        assert_eq!(parse_list(Some("a, b")), vec!["a", "b"]);
        assert!(parse_list(Some("[]")).is_empty());
        assert!(parse_list(None).is_empty());
    }

    #[test]
    fn parse_list_respeita_aspas() {
        assert_eq!(parse_list(Some("['a, b', c]")), vec!["a, b", "c"]);
        assert_eq!(parse_list(Some("[\"x, y\"]")), vec!["x, y"]);
        assert_eq!(parse_list(Some("['it''s', d]")), vec!["it's", "d"]);
        assert_eq!(parse_list(Some("it's")), vec!["it's"]);
    }
}

#[cfg(test)]
mod plain_value_tests {
    use super::desasparar;

    #[test]
    fn plain_value_keeps_its_trailing_quote() {
        assert_eq!(desasparar("basename \"$PWD\""), "basename \"$PWD\"");
    }
}
