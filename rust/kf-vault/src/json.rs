//! JSON mínimo sem dependências: `parse` (o `json.loads` dos scripts) e `dumps` (o `json.dumps`).
//!
//! `Int` e `Float` separam-se como no Python (um número com `.`/`e` é float). Os objectos
//! guardam a ordem de inserção; `get` devolve o último valor de uma chave repetida (como o
//! `dict` do Python, que fica com o último).

use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// `d.get(chave)`; `None` se não é objecto ou a chave não existe.
    pub(crate) fn get(&self, chave: &str) -> Option<&Json> {
        match self {
            Json::Obj(pares) => pares.iter().rev().find(|(k, _)| k == chave).map(|(_, v)| v),
            _ => None,
        }
    }

    /// `d[chave]` como string; `None` se não é string.
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    /// `int(d[chave])` quando o valor é inteiro; `None` nos outros casos.
    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(n) => Some(*n),
            Json::Float(f) => Some(*f as i64),
            Json::Bool(b) => Some(i64::from(*b)),
            _ => None,
        }
    }

    /// `d[chave]` como lista; `None` se não é lista.
    pub(crate) fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(v) => Some(v),
            _ => None,
        }
    }

    /// `isinstance(d, dict)`.
    pub(crate) fn e_obj(&self) -> bool {
        matches!(self, Json::Obj(_))
    }
}

/// `obj` com `&str` nas chaves, para não repetir `to_string` em cada campo.
pub(crate) fn obj(pares: Vec<(&str, Json)>) -> Json {
    Json::Obj(pares.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// `json.loads(s)`; `Err` com a posição quando o texto não é JSON válido.
pub(crate) fn parse(texto: &str) -> Result<Json, String> {
    let b: Vec<char> = texto.chars().collect();
    let mut p = Parser { b, i: 0 };
    p.branco();
    let v = p.valor()?;
    p.branco();
    if p.i != p.b.len() {
        return Err(format!("dados a mais na posição {}", p.i));
    }
    Ok(v)
}

struct Parser {
    b: Vec<char>,
    i: usize,
}

impl Parser {
    fn branco(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], ' ' | '\t' | '\n' | '\r') {
            self.i += 1;
        }
    }

    fn valor(&mut self) -> Result<Json, String> {
        self.branco();
        let Some(c) = self.b.get(self.i) else {
            return Err("JSON inesperadamente vazio".into());
        };
        match c {
            '{' => self.objecto(),
            '[' => self.lista(),
            '"' => Ok(Json::Str(self.texto()?)),
            't' => self.literal("true", Json::Bool(true)),
            'f' => self.literal("false", Json::Bool(false)),
            'n' => self.literal("null", Json::Null),
            _ => self.numero(),
        }
    }

    fn literal(&mut self, palavra: &str, v: Json) -> Result<Json, String> {
        for c in palavra.chars() {
            if self.b.get(self.i) != Some(&c) {
                return Err(format!("esperava {palavra} na posição {}", self.i));
            }
            self.i += 1;
        }
        Ok(v)
    }

    fn objecto(&mut self) -> Result<Json, String> {
        self.i += 1; // {
        let mut pares = Vec::new();
        self.branco();
        if self.b.get(self.i) == Some(&'}') {
            self.i += 1;
            return Ok(Json::Obj(pares));
        }
        loop {
            self.branco();
            if self.b.get(self.i) != Some(&'"') {
                return Err(format!("esperava chave na posição {}", self.i));
            }
            let chave = self.texto()?;
            self.branco();
            if self.b.get(self.i) != Some(&':') {
                return Err(format!("esperava ':' na posição {}", self.i));
            }
            self.i += 1;
            let v = self.valor()?;
            pares.retain(|(k, _): &(String, Json)| k != &chave); // o último valor fica, como no dict
            pares.push((chave, v));
            self.branco();
            match self.b.get(self.i) {
                Some(',') => self.i += 1,
                Some('}') => {
                    self.i += 1;
                    return Ok(Json::Obj(pares));
                }
                _ => return Err(format!("esperava ',' ou '}}' na posição {}", self.i)),
            }
        }
    }

    fn lista(&mut self) -> Result<Json, String> {
        self.i += 1; // [
        let mut itens = Vec::new();
        self.branco();
        if self.b.get(self.i) == Some(&']') {
            self.i += 1;
            return Ok(Json::Arr(itens));
        }
        loop {
            itens.push(self.valor()?);
            self.branco();
            match self.b.get(self.i) {
                Some(',') => self.i += 1,
                Some(']') => {
                    self.i += 1;
                    return Ok(Json::Arr(itens));
                }
                _ => return Err(format!("esperava ',' ou ']' na posição {}", self.i)),
            }
        }
    }

    fn texto(&mut self) -> Result<String, String> {
        self.i += 1; // aspa de abertura
        let mut out = String::new();
        loop {
            let Some(c) = self.b.get(self.i) else {
                return Err("string por fechar".into());
            };
            self.i += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(e) = self.b.get(self.i) else {
                        return Err("escape por fechar".into());
                    };
                    self.i += 1;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut cp = 0u32;
                            for _ in 0..4 {
                                let Some(h) = self.b.get(self.i) else {
                                    return Err("\\u por fechar".into());
                                };
                                let d = h
                                    .to_digit(16)
                                    .ok_or_else(|| format!("\\u inválido na posição {}", self.i))?;
                                cp = cp * 16 + d;
                                self.i += 1;
                            }
                            // par substituto (emoji e afins), como o Python
                            if (0xD800..0xDC00).contains(&cp)
                                && self.b.get(self.i) == Some(&'\\')
                                && self.b.get(self.i + 1) == Some(&'u')
                            {
                                let mut baixo = 0u32;
                                let mut j = self.i + 2;
                                let mut ok = true;
                                for _ in 0..4 {
                                    match self.b.get(j).and_then(|h| h.to_digit(16)) {
                                        Some(d) => baixo = baixo * 16 + d,
                                        None => ok = false,
                                    }
                                    j += 1;
                                }
                                if ok && (0xDC00..0xE000).contains(&baixo) {
                                    cp = 0x10000 + ((cp - 0xD800) << 10) + (baixo - 0xDC00);
                                    self.i = j;
                                }
                            }
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err(format!("escape inválido na posição {}", self.i)),
                    }
                }
                _ => out.push(*c),
            }
        }
    }

    fn numero(&mut self) -> Result<Json, String> {
        let inicio = self.i;
        if self.b.get(self.i) == Some(&'-') {
            self.i += 1;
        }
        while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
        }
        let mut flutuante = false;
        if self.b.get(self.i) == Some(&'.') {
            flutuante = true;
            self.i += 1;
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        if matches!(self.b.get(self.i), Some('e') | Some('E')) {
            flutuante = true;
            self.i += 1;
            if matches!(self.b.get(self.i), Some('+') | Some('-')) {
                self.i += 1;
            }
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        let s: String = self.b[inicio..self.i].iter().collect();
        if s.is_empty() || s == "-" {
            return Err(format!("número inválido na posição {inicio}"));
        }
        if !flutuante {
            if let Ok(n) = s.parse::<i64>() {
                return Ok(Json::Int(n));
            }
        }
        s.parse::<f64>()
            .map(Json::Float)
            .map_err(|_| format!("número inválido: {s}"))
    }
}

/// `json.dumps(v, ensure_ascii=...)` com os separadores por omissão do Python (`", "` e `": "`) e
/// `indent` opcional (o `indent=2` do `link`).
pub(crate) fn dumps(v: &Json, ensure_ascii: bool) -> String {
    let mut s = String::new();
    escrever(v, ensure_ascii, None, 0, &mut s);
    s
}

fn escrever(v: &Json, ascii: bool, indent: Option<usize>, nivel: usize, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Json::Float(f) => {
            if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e16 {
                let _ = write!(out, "{f:.1}");
            } else {
                let _ = write!(out, "{f}");
            }
        }
        Json::Str(s) => escapar(s, ascii, out),
        Json::Arr(itens) => {
            if itens.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in itens.iter().enumerate() {
                if i > 0 {
                    separador(indent, nivel, out);
                } else {
                    abre(indent, nivel, out);
                }
                escrever(item, ascii, indent, nivel + 1, out);
            }
            fecha(indent, nivel, out);
            out.push(']');
        }
        Json::Obj(pares) => {
            if pares.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, val)) in pares.iter().enumerate() {
                if i > 0 {
                    separador(indent, nivel, out);
                } else {
                    abre(indent, nivel, out);
                }
                escapar(k, ascii, out);
                out.push_str(": ");
                escrever(val, ascii, indent, nivel + 1, out);
            }
            fecha(indent, nivel, out);
            out.push('}');
        }
    }
}

/// Nova linha e indentação do nível interior (antes do primeiro item); nada sem `indent`.
fn abre(indent: Option<usize>, nivel: usize, out: &mut String) {
    if let Some(n) = indent {
        out.push('\n');
        for _ in 0..n * (nivel + 1) {
            out.push(' ');
        }
    }
}

/// `", "` entre itens (o `,` do Python com o espaço do separador por omissão); com `indent`, `,` + nova linha.
fn separador(indent: Option<usize>, nivel: usize, out: &mut String) {
    out.push(',');
    match indent {
        None => out.push(' '),
        Some(n) => {
            out.push('\n');
            for _ in 0..n * (nivel + 1) {
                out.push(' ');
            }
        }
    }
}

/// Nova linha e indentação antes do `}`/`]` de fecho; nada sem `indent`.
fn fecha(indent: Option<usize>, nivel: usize, out: &mut String) {
    if let Some(n) = indent {
        out.push('\n');
        for _ in 0..n * nivel {
            out.push(' ');
        }
    }
}

fn escapar(s: &str, ascii: bool, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if ascii && (c as u32) > 0x7e => {
                let cp = c as u32;
                if cp > 0xffff {
                    let cp = cp - 0x10000;
                    let _ = write!(
                        out,
                        "\\u{:04x}\\u{:04x}",
                        0xd800 + (cp >> 10),
                        0xdc00 + (cp & 0x3ff)
                    );
                } else {
                    let _ = write!(out, "\\u{cp:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_e_escreve_como_o_python() {
        let v = parse(r#"{"a": 1, "b": [true, null, "x\n"], "c": {"d": 1.5}}"#).unwrap();
        assert_eq!(
            dumps(&v, false),
            r#"{"a": 1, "b": [true, null, "x\n"], "c": {"d": 1.5}}"#
        );
        assert_eq!(dumps(&Json::Str("ção".into()), true), "\"\\u00e7\\u00e3o\"");
        assert_eq!(dumps(&Json::Str("ção".into()), false), "\"ção\"");
    }

    #[test]
    fn duplicate_key_keeps_last_value() {
        let v = parse(r#"{"a": 1, "a": 2}"#).unwrap();
        assert_eq!(v.get("a").and_then(Json::as_i64), Some(2));
    }

    #[test]
    fn rejeita_lixo() {
        assert!(parse("{").is_err());
        assert!(parse("1 2").is_err());
        assert!(parse("").is_err());
    }
}
