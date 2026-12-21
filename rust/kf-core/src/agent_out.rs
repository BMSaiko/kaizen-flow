//! Esquema de saída do agente partilhado pelos comandos de guarda: `{ok, reason, next}`.
//!
//! `--json` imprime `json()` (uma linha, campos fixos); sem `--json` imprime `text()`.

pub struct AgentOut {
    pub ok: bool,
    pub reason: String,
    pub next: String,
}

impl AgentOut {
    pub fn new(ok: bool, reason: impl Into<String>, next: impl Into<String>) -> Self {
        Self {
            ok,
            reason: reason.into(),
            next: next.into(),
        }
    }

    /// JSON numa linha com os campos fixos `ok`, `reason` e `next`.
    pub fn json(&self) -> String {
        format!(
            "{{\"ok\": {}, \"reason\": \"{}\", \"next\": \"{}\"}}",
            self.ok,
            escape(&self.reason),
            escape(&self.next)
        )
    }

    /// Texto humano: a razão e o próximo passo.
    pub fn text(&self) -> String {
        if self.ok {
            format!("ok: {}\n", self.reason)
        } else {
            format!("{}\npróximo passo: {}\n", self.reason, self.next)
        }
    }
}

/// Foge uma string para JSON numa linha (`\\`, `"`, controles como `\uXXXX`).
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::AgentOut;

    fn exemplo() -> AgentOut {
        AgentOut::new(false, "razão \"com\" aspas", "próximo passo\nsegunda linha")
    }

    #[test]
    fn json_tem_os_campos_fixos() {
        let v: serde_json::Value = serde_json::from_str(&exemplo().json()).unwrap();
        let obj = v.as_object().unwrap();
        let mut chaves: Vec<&str> = obj.keys().map(String::as_str).collect();
        chaves.sort_unstable();
        assert_eq!(chaves, ["next", "ok", "reason"]);
        assert_eq!(v["ok"], serde_json::json!(false));
        assert_eq!(v["reason"], serde_json::json!("razão \"com\" aspas"));
        assert_eq!(v["next"], serde_json::json!("próximo passo\nsegunda linha"));
    }

    #[test]
    fn json_eh_uma_linha() {
        assert!(!exemplo().json().contains('\n'));
    }

    #[test]
    fn text_inclui_razao_e_proximo() {
        let t = exemplo().text();
        assert!(t.contains("razão \"com\" aspas"), "{t}");
        assert!(t.contains("próximo passo"), "{t}");
    }

    #[test]
    fn ok_true_no_json() {
        let v: serde_json::Value =
            serde_json::from_str(&AgentOut::new(true, "ok", "continua").json()).unwrap();
        assert_eq!(v["ok"], serde_json::json!(true));
    }
}
