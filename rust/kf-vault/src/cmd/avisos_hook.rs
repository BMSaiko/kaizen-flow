//! `kf avisos-hook post|stop`: entrega os avisos da caixa deste painel à sessão.
//! Referência: `scripts/avisos-hook.py`. rc 0 sempre; erro = silêncio.

use std::io::{Read, Write};
use std::path::PathBuf;

use crate::json::{self, Json};

/// `painel_backend.painel_atual()[1]`: id do painel do ambiente.
fn painel_atual() -> Option<String> {
    for var in ["HERDR_PANE_ID", "WEZTERM_PANE", "TMUX_PANE"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn raiz() -> PathBuf {
    if let Ok(v) = std::env::var("AVISOS_DIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".claude").join("avisos")
}

fn ficheiro(pane: &str) -> PathBuf {
    let nome: String = pane
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    raiz().join(format!("{nome}.jsonl"))
}

/// `avisos_caixa.recolher`: mensagens pendentes; esvazia a caixa (rename atómico antes de ler).
fn recolher(pane: Option<&str>) -> Vec<String> {
    let Some(pane) = pane else { return Vec::new() };
    let f = ficheiro(pane);
    let tmp = f.with_extension(format!("{}.lendo", std::process::id()));
    if std::fs::rename(&f, &tmp).is_err() {
        return Vec::new();
    }
    let mut msgs = Vec::new();
    if let Ok(texto) = std::fs::read_to_string(&tmp) {
        for ln in texto.lines() {
            if let Ok(v) = json::parse(ln) {
                if let Some(m) = v.get("msg").and_then(Json::as_str) {
                    msgs.push(m.to_string());
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    msgs
}

fn saida(modo: &str, msgs: &[String]) -> Option<Json> {
    if msgs.is_empty() {
        return None;
    }
    let texto = format!(
        "Avisos de outros painéis:\n{}",
        msgs.iter()
            .map(|m| format!("- {m}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    Some(if modo == "stop" {
        crate::cmd::context_guard::obj(vec![
            ("decision", Json::Str("block".into())),
            ("reason", Json::Str(texto)),
        ])
    } else {
        crate::cmd::context_guard::obj(vec![(
            "hookSpecificOutput",
            crate::cmd::context_guard::obj(vec![
                ("hookEventName", Json::Str("PostToolUse".into())),
                ("additionalContext", Json::Str(texto)),
            ]),
        )])
    })
}

pub fn run(args: &[String]) -> u8 {
    let modo = args.first().map(String::as_str).unwrap_or("post");
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes); // o payload não é usado
    let out = saida(modo, &recolher(painel_atual().as_deref()));
    if let Some(v) = out {
        let _ = writeln!(std::io::stdout(), "{}", json::dumps(&v, false));
    }
    0
}
