//! Frontmatter de um SP: campos de topo como texto (sem comentários `# ...` nem aspas).

use crate::pytext::{is_space, splitlines, strip};
use std::borrow::Cow;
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
    pub fn contem(&self, chave: &str) -> bool {
        self.0.contains_key(chave)
    }

    /// Sem nenhum campo.
    pub fn vazio(&self) -> bool {
        self.0.is_empty()
    }
}

/// Valor sem comentário final (`\s+#...`) e sem aspas simples/duplas nas pontas.
fn valor_limpo(bruto: &str) -> String {
    let v = strip(bruto);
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
    remover_aspas(&v[..corte]).into_owned()
}

/// Remove um par de aspas externas correspondentes; desescape `\\` e `\"` em duplas (YAML).
pub(crate) fn remover_aspas(v: &str) -> Cow<'_, str> {
    let bytes = v.as_bytes();
    if bytes.len() >= 2 && bytes[0] == bytes[bytes.len() - 1] && matches!(bytes[0], b'\'' | b'"') {
        let inner = &v[1..v.len() - 1];
        if bytes[0] == b'"' && (inner.contains("\\\\") || inner.contains("\\\"")) {
            Cow::Owned(desescapar_yaml_duplas(inner))
        } else {
            Cow::Borrowed(inner)
        }
    } else {
        Cow::Borrowed(v)
    }
}

fn desescapar_yaml_duplas(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(outro) => {
                    out.push('\\');
                    out.push(outro);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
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

/// `parse_list` do Python: `[a, b]` ou `a, b` → itens sem vazios.
pub fn parse_list(valor: Option<&str>) -> Vec<String> {
    valor
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .map(|s| strip(s).to_string())
        .filter(|s| !s.is_empty())
        .collect()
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
    fn campo_em_falta_e_campo_vazio() {
        let fm = parse("---\na:\nb: x\n---\n").unwrap();
        assert!(fm.contem("a") && !fm.tem("a") && fm.tem("b") && !fm.contem("c"));
    }

    #[test]
    fn cardinal_so_conta_com_espaco_antes() {
        let fm = parse("---\na: at#las\nb: x   # c\nc: #so\n---\n").unwrap();
        assert_eq!(
            (fm.texto("a"), fm.texto("b"), fm.texto("c")),
            ("at#las", "x", "#so")
        );
    }

    #[test]
    fn frontmatter_por_fechar_le_ate_ao_fim() {
        let fm = parse("---\na: 1\nb: 2\n").unwrap();
        assert_eq!((fm.texto("a"), fm.texto("b")), ("1", "2"));
    }

    #[test]
    fn ultima_chave_ganha_e_chave_vazia_ignora() {
        let fm = parse("---\na: 1\na: 2\n: x\nsem separador\n---\n").unwrap();
        assert_eq!(fm.texto("a"), "2");
        assert!(!fm.contem(""));
    }

    #[test]
    fn listas_de_depends_on() {
        assert_eq!(parse_list(Some("[a, b ,,c]")), vec!["a", "b", "c"]);
        assert_eq!(parse_list(Some("a, b")), vec!["a", "b"]);
        assert!(parse_list(Some("[]")).is_empty());
        assert!(parse_list(None).is_empty());
    }

    #[test]
    fn valor_limpo_so_remove_par_correspondente_e_desescapeia() {
        assert_eq!(
            valor_limpo("\"! git grep -I -q '\\\\.py\\\\b'\""),
            "! git grep -I -q '\\.py\\b'"
        );
        assert_eq!(valor_limpo("'foo\""), "'foo\"");
        assert_eq!(valor_limpo("\"foo'"), "\"foo'");
        assert_eq!(valor_limpo("\"a\\\\b\""), "a\\b");
    }
}
