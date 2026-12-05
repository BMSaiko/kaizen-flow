#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonError {
    pub msg: String,
    pub lineno: usize,
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: J) {
        if let J::Obj(items) = self {
            match items.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => items.push((key.to_string(), value)),
            }
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Num(n) => n.parse::<f64>().map(|v| v != 0.0).unwrap_or(true),
            J::Str(s) => !s.is_empty(),
            J::Arr(a) => !a.is_empty(),
            J::Obj(o) => !o.is_empty(),
        }
    }
}

struct Parser<'a> {
    s: &'a str,
    b: &'a [u8],
}

type Res<T> = Result<T, (String, usize)>;

fn err<T>(msg: &str, pos: usize) -> Res<T> {
    Err((msg.to_string(), pos))
}

impl<'a> Parser<'a> {
    fn ws(&self, mut i: usize) -> usize {
        while i < self.b.len() && matches!(self.b[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        i
    }

    fn value(&self, i: usize) -> Res<(J, usize)> {
        let Some(&c) = self.b.get(i) else {
            return err("Expecting value", i);
        };
        let rest = &self.b[i..];
        match c {
            b'"' => self.string(i + 1).map(|(s, e)| (J::Str(s), e)),
            b'{' => self.object(i + 1),
            b'[' => self.array(i + 1),
            b'n' if rest.starts_with(b"null") => Ok((J::Null, i + 4)),
            b't' if rest.starts_with(b"true") => Ok((J::Bool(true), i + 4)),
            b'f' if rest.starts_with(b"false") => Ok((J::Bool(false), i + 5)),
            b'N' if rest.starts_with(b"NaN") => Ok((J::Num("NaN".into()), i + 3)),
            b'I' if rest.starts_with(b"Infinity") => Ok((J::Num("Infinity".into()), i + 8)),
            b'-' if rest.starts_with(b"-Infinity") => Ok((J::Num("-Infinity".into()), i + 9)),
            b'-' | b'0'..=b'9' => self.number(i),
            _ => err("Expecting value", i),
        }
    }

    fn number(&self, start: usize) -> Res<(J, usize)> {
        let b = self.b;
        let mut i = start;
        if b.get(i) == Some(&b'-') {
            i += 1;
        }
        match b.get(i) {
            Some(b'0') => i += 1,
            Some(b'1'..=b'9') => {
                while matches!(b.get(i), Some(b'0'..=b'9')) {
                    i += 1;
                }
            }
            _ => return err("Expecting value", start),
        }
        if b.get(i) == Some(&b'.') && matches!(b.get(i + 1), Some(b'0'..=b'9')) {
            i += 1;
            while matches!(b.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if matches!(b.get(j), Some(b'0'..=b'9')) {
                while matches!(b.get(j), Some(b'0'..=b'9')) {
                    j += 1;
                }
                i = j;
            }
        }
        Ok((J::Num(self.s[start..i].to_string()), i))
    }

    fn hex4(&self, i: usize) -> Option<u32> {
        let h = self.s.get(i..i + 4)?;
        if h.bytes().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(h, 16).ok()
        } else {
            None
        }
    }

    fn string(&self, start: usize) -> Res<(String, usize)> {
        let begin = start - 1;
        let mut out = String::new();
        let mut i = start;
        loop {
            let mut j = i;
            while j < self.b.len() && self.b[j] != b'"' && self.b[j] != b'\\' && self.b[j] >= 0x20 {
                j += 1;
            }
            out.push_str(&self.s[i..j]);
            let Some(&c) = self.b.get(j) else {
                return err("Unterminated string starting at", begin);
            };
            match c {
                b'"' => return Ok((out, j + 1)),
                b'\\' => {
                    let Some(&e) = self.b.get(j + 1) else {
                        return err("Unterminated string starting at", begin);
                    };
                    i = j + 2;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let Some(mut cp) = self.hex4(j + 2) else {
                                return err("Invalid \\uXXXX escape", j);
                            };
                            i = j + 6;
                            if (0xd800..0xdc00).contains(&cp)
                                && self.b.get(i) == Some(&b'\\')
                                && self.b.get(i + 1) == Some(&b'u')
                            {
                                if let Some(lo) = self.hex4(i + 2) {
                                    if (0xdc00..0xe000).contains(&lo) {
                                        cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                                        i += 6;
                                    }
                                }
                            }
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                        _ => return err("Invalid \\escape", j),
                    }
                }
                _ => return err("Invalid control character at", j),
            }
        }
    }

    fn object(&self, mut i: usize) -> Res<(J, usize)> {
        let mut items: Vec<(String, J)> = Vec::new();
        i = self.ws(i);
        if self.b.get(i) == Some(&b'}') {
            return Ok((J::Obj(items), i + 1));
        }
        loop {
            if self.b.get(i) != Some(&b'"') {
                return err("Expecting property name enclosed in double quotes", i);
            }
            let (key, e) = self.string(i + 1)?;
            i = self.ws(e);
            if self.b.get(i) != Some(&b':') {
                return err("Expecting ':' delimiter", i);
            }
            i = self.ws(i + 1);
            let (val, e) = self.value(i)?;
            match items.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = val,
                None => items.push((key, val)),
            }
            i = self.ws(e);
            match self.b.get(i) {
                Some(b'}') => return Ok((J::Obj(items), i + 1)),
                Some(b',') => {
                    let comma = i;
                    i = self.ws(i + 1);
                    if self.b.get(i) == Some(&b'}') {
                        return err("Illegal trailing comma before end of object", comma);
                    }
                }
                _ => return err("Expecting ',' delimiter", i),
            }
        }
    }

    fn array(&self, mut i: usize) -> Res<(J, usize)> {
        let mut items = Vec::new();
        i = self.ws(i);
        if self.b.get(i) == Some(&b']') {
            return Ok((J::Arr(items), i + 1));
        }
        loop {
            let (val, e) = self.value(i)?;
            items.push(val);
            i = self.ws(e);
            match self.b.get(i) {
                Some(b']') => return Ok((J::Arr(items), i + 1)),
                Some(b',') => {
                    let comma = i;
                    i = self.ws(i + 1);
                    if self.b.get(i) == Some(&b']') {
                        return err("Illegal trailing comma before end of array", comma);
                    }
                }
                _ => return err("Expecting ',' delimiter", i),
            }
        }
    }
}

pub fn parse(text: &str) -> Result<J, JsonError> {
    let p = Parser {
        s: text,
        b: text.as_bytes(),
    };
    let line = |pos: usize| {
        text.as_bytes()[..pos.min(text.len())]
            .iter()
            .filter(|&&c| c == b'\n')
            .count()
            + 1
    };
    let fail = |(msg, pos): (String, usize)| JsonError {
        msg,
        lineno: line(pos),
    };
    if text.starts_with('\u{feff}') {
        return Err(fail((
            "Unexpected UTF-8 BOM (decode using utf-8-sig)".into(),
            0,
        )));
    }
    let start = p.ws(0);
    let (v, e) = p.value(start).map_err(fail)?;
    let end = p.ws(e);
    if end != text.len() {
        return Err(fail(("Extra data".into(), end)));
    }
    Ok(v)
}

fn dump_str(s: &str, out: &mut String) {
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
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn dump_into(v: &J, level: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n);
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(n),
        J::Str(s) => dump_str(s, out),
        J::Arr(a) if a.is_empty() => out.push_str("[]"),
        J::Arr(a) => {
            out.push_str("[\n");
            for (idx, item) in a.iter().enumerate() {
                out.push_str(&pad(level + 1));
                dump_into(item, level + 1, out);
                out.push_str(if idx + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(level));
            out.push(']');
        }
        J::Obj(o) if o.is_empty() => out.push_str("{}"),
        J::Obj(o) => {
            out.push_str("{\n");
            for (idx, (k, item)) in o.iter().enumerate() {
                out.push_str(&pad(level + 1));
                dump_str(k, out);
                out.push_str(": ");
                dump_into(item, level + 1, out);
                out.push_str(if idx + 1 < o.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(level));
            out.push('}');
        }
    }
}

pub fn dump(v: &J) -> String {
    let mut out = String::new();
    dump_into(v, 0, &mut out);
    out
}
