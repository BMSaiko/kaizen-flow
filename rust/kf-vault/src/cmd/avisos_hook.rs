//! `kf avisos-hook post|stop`: entrega os avisos da caixa deste painel à sessão.
//! Referência: `scripts/avisos-hook.py`. rc 0 sempre; erro = silêncio.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::json::{self, Json};

/// Marcadores de ecrã ocupado de `avisos_caixa.OCUPADO`.
const OCUPADO: [&str; 4] = [
    "esc to interrupt",
    "Enter to select",
    "Review your answers",
    "Esc to cancel",
];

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

/// `avisos_caixa._ficheiro`: nome do ficheiro da caixa para um painel.
pub(crate) fn ficheiro_em(pane: &str, root: Option<&Path>) -> PathBuf {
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
    match root {
        Some(r) => r.join(format!("{nome}.jsonl")),
        None => raiz().join(format!("{nome}.jsonl")),
    }
}

/// `avisos_caixa.depositar`: acrescenta uma linha JSONL `{t, msg}` à caixa do painel.
/// `msg` é normalizado (espaços corridos colapsados); erros de escrita são engolidos (rc 0 sempre).
fn junta_espacos(msg: &str) -> String {
    let mut out = String::new();
    let mut pend = false;
    for c in msg.chars() {
        if c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}' | '\u{85}') {
            pend = !out.is_empty();
        } else {
            if pend {
                out.push(' ');
                pend = false;
            }
            out.push(c);
        }
    }
    out
}
pub(crate) fn depositar(pane: &str, msg: &str, root: Option<&Path>) {
    let f = ficheiro_em(pane, root);
    if let Some(p) = f.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let msg = junta_espacos(msg);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let linha = json::obj(vec![("t", Json::Float(t)), ("msg", Json::Str(msg))]);
    if let Ok(mut fh) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
    {
        let _ = writeln!(fh, "{}", json::dumps(&linha, false));
    }
}

/// `avisos_caixa.livre`: True se o ecrã mostra o Claude Code parado no prompt.
pub fn livre(ecra: Option<&str>) -> bool {
    match ecra {
        Some(s) if !s.is_empty() => !OCUPADO.iter().any(|m| s.contains(m)),
        _ => false,
    }
}

/// `avisos_caixa.recolher`: mensagens pendentes; esvazia a caixa (rename atómico antes de ler).
fn recolher(pane: Option<&str>) -> Vec<String> {
    recolher_em(pane, None)
}

/// Como `recolher`, mas com uma raiz explícita (testes de paridade e coexistência).
pub fn recolher_em(pane: Option<&str>, root: Option<&Path>) -> Vec<String> {
    let Some(pane) = pane else { return Vec::new() };
    let f = ficheiro_em(pane, root);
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
        crate::json::obj(vec![
            ("decision", Json::Str("block".into())),
            ("reason", Json::Str(texto)),
        ])
    } else {
        crate::json::obj(vec![(
            "hookSpecificOutput",
            crate::json::obj(vec![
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn depositar_recolher_ciclo() {
        let dir = std::env::temp_dir().join(format!("kf-avisos-{}", std::process::id()));
        let root = dir.join("caixa");
        depositar("wB:p1", "um\naviso", Some(&root));
        depositar("wB:p1", "dois", Some(&root));
        assert_eq!(
            recolher_em(Some("wB:p1"), Some(&root)),
            vec!["um aviso", "dois"]
        );
        assert!(recolher_em(Some("wB:p1"), Some(&root)).is_empty());
        assert!(recolher_em(None, Some(&root)).is_empty());
        assert!(recolher_em(Some("x"), Some(&root)).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn stop_blocks_through_json_and_post_only_adds_context() {
        let msgs = vec!["aviso".to_string()];
        let stop = crate::json::dumps(&saida("stop", &msgs).unwrap(), false);
        assert!(stop.contains(r#""decision": "block""#), "{stop}");
        let post = crate::json::dumps(&saida("post", &msgs).unwrap(), false);
        assert!(!post.contains("block"), "{post}");
        assert!(saida("stop", &[]).is_none());
    }

    #[test]
    fn livre_so_com_prompt_parado() {
        assert!(livre(Some("❯ \n Opus · ctx")));
        assert!(!livre(Some("esc to interrupt")));
        assert!(!livre(Some("")));
        assert!(!livre(None));
    }

    #[test]
    fn fixtures_iguais_ao_esperado() {
        use serde_json::{json, Value};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../core/scripts/fixtures/bibliotecas/avisos");
        let base = std::env::temp_dir().join(format!("kf-avisos-fix-{}", std::process::id()));
        let mut vistas = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let caso = e.unwrap().path();
            if !caso.is_dir() {
                continue;
            }
            let nome_caso = caso.file_name().unwrap().to_string_lossy().into_owned();
            let ent: Value =
                serde_json::from_slice(&std::fs::read(caso.join("entrada.json")).unwrap()).unwrap();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(caso.join("esperado.json")).unwrap())
                    .unwrap();
            let pane = ent["pane"].as_str().unwrap();
            let msg = ent["msg"].as_str().unwrap();
            let ecra = ent.get("ecra").and_then(|v| v.as_str());
            let root = base.join(&nome_caso);
            depositar(pane, msg, Some(&root));
            let f = ficheiro_em(pane, Some(&root));
            let texto = std::fs::read_to_string(&f).unwrap();
            let mut linha: Value = serde_json::from_str(texto.lines().next().unwrap()).unwrap();
            linha.as_object_mut().unwrap().remove("t");
            let obtido = json!({"v": 1,
                "ficheiro": f.file_name().unwrap().to_string_lossy(),
                "msg": linha["msg"],
                "livre": livre(ecra)});
            assert_eq!(obtido, esperado, "caso {}", nome_caso);
            vistas += 1;
        }
        assert!(vistas >= 10, "só {vistas} fixtures vistas");
        std::fs::remove_dir_all(&base).ok();
    }
}
