//! Formatação ao estilo Python: `repr`, `str`, `{x:g}`, caminhos de `pathlib` e `str.splitlines`.

use serde_json::Value;
use std::path::{Component, Path};

/// `repr(float)` do Python (forma mais curta que volta ao mesmo número).
pub fn pyfloat(f: f64) -> String {
    let s = format!("{f:e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let exp: i32 = e.parse().unwrap_or(0);
    let neg = m.starts_with('-');
    let digits: String = m.chars().filter(char::is_ascii_digit).collect();
    let sinal = if neg { "-" } else { "" };
    if !(-4..16).contains(&exp) {
        let (a, b) = digits.split_at(1);
        let mant = if b.is_empty() {
            a.to_string()
        } else {
            format!("{a}.{b}")
        };
        return format!(
            "{sinal}{mant}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        );
    }
    if exp >= 0 {
        let n = exp as usize + 1;
        if digits.len() <= n {
            format!("{sinal}{digits}{}.0", "0".repeat(n - digits.len()))
        } else {
            format!("{sinal}{}.{}", &digits[..n], &digits[n..])
        }
    } else {
        format!("{sinal}0.{}{digits}", "0".repeat((-exp - 1) as usize))
    }
}

fn aspas(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut o = String::new();
    o.push(q);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == q => {
                o.push('\\');
                o.push(c);
            }
            c if c.is_control() || (c.is_whitespace() && c != ' ') => {
                let n = c as u32;
                if n < 0x100 {
                    o.push_str(&format!("\\x{n:02x}"));
                } else if n < 0x10000 {
                    o.push_str(&format!("\\u{n:04x}"));
                } else {
                    o.push_str(&format!("\\U{n:08x}"));
                }
            }
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

pub fn repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match (n.is_f64(), n.as_f64()) {
            (true, Some(f)) => pyfloat(f),
            _ => n.to_string(),
        },
        Value::String(s) => aspas(s),
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", aspas(k), repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// `str(valor)`: texto cru para strings, `repr` para o resto.
pub fn pystr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        o => repr(o),
    }
}

fn corta_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// `format(x, 'g')` do Python (6 algarismos significativos).
pub fn fmt_g(x: f64) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let s = format!("{x:.5e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let exp: i32 = e.parse().unwrap_or(0);
    if !(-4..6).contains(&exp) {
        format!(
            "{}e{}{:02}",
            corta_zeros(m),
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    } else {
        corta_zeros(&format!("{:.*}", (5 - exp) as usize, x))
    }
}

/// Texto de um caminho como o `str(Path(...))` do Python (sem `.` intermédios, `.` se vazio).
pub fn pypath(p: &Path) -> String {
    let mut partes: Vec<String> = Vec::new();
    let mut raiz = false;
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::RootDir => raiz = true,
            c => partes.push(c.as_os_str().to_string_lossy().into_owned()),
        }
    }
    let corpo = partes.join("/");
    match (raiz, corpo.is_empty()) {
        (true, _) => format!("/{corpo}"),
        (false, true) => ".".into(),
        (false, false) => corpo,
    }
}

/// `str.splitlines()` do Python.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut ini = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(
            c,
            '\n' | '\r'
                | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[ini..i]);
            ini = i + c.len_utf8();
            if c == '\r' && it.peek().is_some_and(|(_, n)| *n == '\n') {
                it.next();
                ini += 1;
            }
        }
    }
    if ini < s.len() {
        out.push(&s[ini..]);
    }
    out
}

/// `json.dumps(v, ensure_ascii=False, indent=1)`: floats pelo `repr` do Python, ints crus.
pub fn dumps_indent1(v: &Value) -> String {
    dumps_valor(v, 1)
}

fn dumps_valor(v: &Value, nivel: usize) -> String {
    let ind = " ".repeat(nivel);
    let fecho = " ".repeat(nivel.saturating_sub(1));
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i.to_string(),
            (None, Some(u)) => u.to_string(),
            _ => pyfloat(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Value::String(s.clone()).to_string(),
        Value::Array(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = format!("[\n{ind}");
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&format!(",\n{ind}"));
                }
                out.push_str(&dumps_valor(x, nivel + 1));
            }
            out.push_str(&format!("\n{fecho}]"));
            out
        }
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".into();
            }
            let mut out = format!("{{\n{ind}");
            for (i, (k, x)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(&format!(",\n{ind}"));
                }
                out.push_str(&format!(
                    "{}: {}",
                    Value::String(k.clone()),
                    dumps_valor(x, nivel + 1)
                ));
            }
            out.push_str(&format!("\n{fecho}}}"));
            out
        }
    }
}

/// `json.dumps(v, indent=2)`; com `ascii` escapa o que não for ASCII (`ensure_ascii=True`).
pub fn dumps(v: &Value, ascii: bool) -> String {
    let s = serde_json::to_string_pretty(v).unwrap_or_default();
    if !ascii {
        return s;
    }
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            o.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                o.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    o
}
