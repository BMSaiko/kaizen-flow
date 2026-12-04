use serde_json::Value;

fn escape(s: &str, ascii: bool, out: &mut String) {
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
            c if ascii && (c as u32) > 0x7e => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(v: &Value, ascii: bool, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(item, ascii, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, item)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                escape(k, ascii, out);
                out.push_str(": ");
                write(item, ascii, out);
            }
            out.push('}');
        }
        Value::String(s) => escape(s, ascii, out),
        other => out.push_str(&other.to_string()),
    }
}

pub fn dumps(v: &Value, ascii: bool) -> String {
    let mut out = String::new();
    write(v, ascii, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_python_separators() {
        assert_eq!(
            dumps(&json!({"a": [1, 2], "b": null, "c": true}), false),
            r#"{"a": [1, 2], "b": null, "c": true}"#
        );
    }

    #[test]
    fn escapes_non_ascii_only_when_asked() {
        let v = json!({"k": "ação 😀"});
        assert_eq!(dumps(&v, false), "{\"k\": \"ação 😀\"}");
        assert_eq!(
            dumps(&v, true),
            "{\"k\": \"a\\u00e7\\u00e3o \\ud83d\\ude00\"}"
        );
    }

    #[test]
    fn escapes_control_characters() {
        assert_eq!(dumps(&json!("a\nb\u{1}"), false), "\"a\\nb\\u0001\"");
    }
}
