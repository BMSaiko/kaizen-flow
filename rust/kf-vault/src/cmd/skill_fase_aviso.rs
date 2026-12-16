//! `kf skill-fase-aviso`: avisa se `kf sp-journal inicio --fase dr|dp|da` (ou o antigo `sp_journal`) corre sem a skill da fase.
//! Referência: `scripts/skill-fase-aviso`. rc 0 sempre.

use crate::json::{self, Json};
use std::io::{Read, Write};

const PY: &str = "py";

fn fase_do_comando(cmd: &str) -> Option<&'static str> {
    [format!("sp_journal.{PY}"), "sp-journal".to_string()]
        .iter()
        .map(String::as_str)
        .find_map(|marker| fase_do_marcador(cmd, marker))
}

fn fase_do_marcador(cmd: &str, marker: &str) -> Option<&'static str> {
    let mut de = 0;
    while let Some(i) = cmd[de..].find(marker) {
        let i = de + i;
        let mut j = i + marker.len();
        let esp = cmd[j..].chars().take_while(|c| c.is_whitespace()).count();
        if esp == 0 {
            de = j;
            continue;
        }
        j += esp;
        if cmd[j..].starts_with("inicio") && fronteira(cmd, j, j + 6) {
            let linha = &cmd[j..];
            let linha = linha.split('\n').next().unwrap_or(linha);
            if let Some(f) = fase_depois_de(linha, "--fase") {
                return Some(f);
            }
        }
        de = i + 1;
    }
    None
}

fn fronteira(s: &str, i: usize, fim: usize) -> bool {
    let antes = s[..i]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    let depois = s[fim..]
        .chars()
        .next()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    antes && depois
}

fn fase_depois_de(linha: &str, flag: &str) -> Option<&'static str> {
    let mut de = 0;
    while let Some(i) = linha[de..].find(flag) {
        let i = de + i;
        let mut j = i + flag.len();
        let esp = linha[j..].chars().take_while(|c| c.is_whitespace()).count();
        j += esp;
        for f in ["dr", "dp", "da"] {
            if linha[j..].starts_with(f) && fronteira(linha, j, j + f.len()) {
                return Some(match f {
                    "dr" => "dr",
                    "dp" => "dp",
                    _ => "da",
                });
            }
        }
        de = i + 1;
    }
    None
}

/// `skill_chamada()`: True se o transcript tem um `tool_use` Skill com a fase.
fn skill_chamada(transcript: &str, fase: &str) -> bool {
    let Ok(texto) = std::fs::read_to_string(transcript) else {
        return true;
    }; // sem transcript legível: não avisar
    for linha in texto.lines() {
        if !linha.contains("\"Skill\"") {
            continue;
        }
        let Ok(v) = json::parse(linha) else { continue };
        let Some(blocos) = v
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Json::as_arr)
        else {
            continue;
        };
        for b in blocos {
            if b.get("name").and_then(Json::as_str) == Some("Skill")
                && b.get("input")
                    .and_then(|i| i.get("skill"))
                    .and_then(Json::as_str)
                    == Some(fase)
            {
                return true;
            }
        }
    }
    false
}

fn avisar(payload: &Json) -> Option<String> {
    if payload.get("tool_name").and_then(Json::as_str) != Some("Bash") {
        return None;
    }
    let transcript = payload.get("transcript_path").and_then(Json::as_str)?;
    let cmd = payload
        .get("tool_input")
        .and_then(|i| i.get("command"))
        .and_then(Json::as_str)
        .unwrap_or("");
    let fase = fase_do_comando(cmd)?;
    if skill_chamada(transcript, fase) {
        return None;
    }
    Some(format!(
        "Fase {fase} iniciada sem a skill carregada: chamar a ferramenta Skill com skill={fase} \
                  (/{fase} escrito à mão não conta)."
    ))
}

pub fn run(_args: &[String]) -> u8 {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let texto = String::from_utf8_lossy(&bytes).into_owned();
    let msg = json::parse(if texto.trim().is_empty() {
        "{}"
    } else {
        &texto
    })
    .ok()
    .and_then(|p| avisar(&p));
    if let Some(m) = msg {
        let out = crate::json::obj(vec![(
            "hookSpecificOutput",
            crate::json::obj(vec![
                ("hookEventName", Json::Str("PostToolUse".into())),
                ("additionalContext", Json::Str(m)),
            ]),
        )]);
        let _ = writeln!(std::io::stdout(), "{}", json::dumps(&out, true));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::{fase_do_comando, PY};

    #[test]
    fn detects_the_kf_command_and_the_legacy_script() {
        assert_eq!(
            fase_do_comando("kf sp-journal inicio --slug x --fase dp --passo dp"),
            Some("dp")
        );
        assert_eq!(
            fase_do_comando(&format!(
                "python -I scripts/sp_journal.{PY} inicio --slug x --fase da --passo da"
            )),
            Some("da")
        );
    }

    #[test]
    fn ignores_other_phases_and_commands() {
        assert_eq!(
            fase_do_comando("kf sp-journal inicio --fase gates --passo g"),
            None
        );
        assert_eq!(
            fase_do_comando("kf sp-journal fim --fase dr --passo dr"),
            None
        );
        assert_eq!(fase_do_comando("kf sp-journal-x inicio --fase dr"), None);
    }
}
