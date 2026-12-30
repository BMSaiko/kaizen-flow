//! `kf skill-fase-aviso`: avisa se `kf sp-journal passo --fase` de preparar, fazer (ou dp, da)` (ou o antigo `sp_journal.py`) corre sem a skill da fase.
//! Referência: `scripts/skill-fase-aviso.py`. rc 0 sempre.

use crate::cmd::ask_guard::fronteira;
use crate::json::{self, Json};
use std::io::{Read, Write};

const MARKERS: [&str; 2] = ["sp_journal.py", "sp-journal"];

fn command_phase(cmd: &str) -> Option<&'static str> {
    let cmd = kf_guard::rewrite::without_heredoc_bodies(cmd);
    MARKERS.iter().find_map(|marker| marker_phase(&cmd, marker))
}

fn marker_phase(cmd: &str, marker: &str) -> Option<&'static str> {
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
        if cmd[j..].starts_with("passo") && fronteira(cmd, j, j + 5) {
            let rest = &cmd[j + 5..];
            let gap = rest.len() - rest.trim_start().len();
            let line = cmd[j..].split('\n').next().unwrap_or("");
            if let Some(f) = skill_at(cmd, j + 5 + gap).or_else(|| phase_after(line, "--fase")) {
                return Some(f);
            }
        }
        de = i + 1;
    }
    None
}

const PHASE_SKILLS: [(&str, &str); 5] = [
    ("preparar", "dp"),
    ("plano", "dp"),
    ("fazer", "da"),
    ("dp", "dp"),
    ("da", "da"),
];

fn skill_at(line: &str, at: usize) -> Option<&'static str> {
    PHASE_SKILLS
        .iter()
        .find(|(name, _)| line[at..].starts_with(name) && fronteira(line, at, at + name.len()))
        .map(|(_, skill)| *skill)
}

fn phase_after(linha: &str, flag: &str) -> Option<&'static str> {
    let mut de = 0;
    while let Some(i) = linha[de..].find(flag) {
        let i = de + i;
        let mut j = i + flag.len();
        let esp = linha[j..].chars().take_while(|c| c.is_whitespace()).count();
        j += esp;
        if let Some(skill) = skill_at(linha, j) {
            return Some(skill);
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
    let fase = command_phase(cmd)?;
    if skill_chamada(transcript, fase) {
        return None;
    }
    Some(format!(
        "Fase da skill {fase} iniciada sem a carregar: chamar a ferramenta Skill com skill={fase} \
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
    use super::command_phase;

    #[test]
    fn detects_the_kf_command_and_the_legacy_script() {
        assert_eq!(
            command_phase("kf sp-journal passo --slug x --fase dp --passo dp"),
            Some("dp")
        );
        assert_eq!(
            command_phase("python -I scripts/sp_journal.py passo --slug x --fase da --passo da"),
            Some("da")
        );
    }

    #[test]
    fn new_phase_names_map_to_their_skill() {
        for (name, skill) in [("preparar", "dp"), ("plano", "dp"), ("fazer", "da")] {
            let begin = format!("kf sp-journal passo --slug x --fase {name} --passo p");
            assert_eq!(command_phase(&begin), Some(skill), "{name}");
            let step = format!("kf sp-journal passo {name}/p1 --slug x");
            assert_eq!(command_phase(&step), Some(skill), "{name}");
        }
        assert_eq!(command_phase("kf sp-journal passo da/p1"), Some("da"));
        assert_eq!(command_phase("kf sp-journal passo verificar/gates"), None);
        assert_eq!(command_phase("kf sp-journal passo"), None);
    }

    #[test]
    fn ignores_markers_inside_heredoc_bodies() {
        assert_eq!(
            command_phase("cat > n.md <<'EOF'\nkf sp-journal passo --fase da\nEOF\n"),
            None
        );
        assert_eq!(
            command_phase("cat <<EOF > n.md\nx\nEOF\nkf sp-journal passo --fase da"),
            Some("da")
        );
        assert_eq!(
            command_phase("echo '<<EOF' && kf sp-journal passo --fase da"),
            Some("da")
        );
    }

    #[test]
    fn ignores_other_phases_and_commands() {
        for retired in ["entender", "dr"] {
            let cmd = format!("kf sp-journal passo --fase {retired} --passo p");
            assert_eq!(command_phase(&cmd), None, "{retired}");
        }
        assert_eq!(
            command_phase("kf sp-journal passo --fase gates --passo g"),
            None
        );
        assert_eq!(
            command_phase("kf sp-journal fim --fase dr --passo dr"),
            None
        );
        assert_eq!(command_phase("kf sp-journal-x inicio --fase dr"), None);
    }
}
