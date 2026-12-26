use std::fs;
use std::path::Path;

use serde_json::Value;

use super::{res, Res, R};

const HOOKS_BLOQUEIO_RC2: [&str; 7] = [
    "guard",
    "phase-guard",
    "sp-close-guard",
    "sp-validate-hook",
    "sp-loop",
    "guard-branch.js",
    "worktree-guard.js",
];
const HOOKS_BLOQUEIO_JSON: [&str; 4] = [
    "ask-guard",
    "ask-loop-block",
    "avisos-hook",
    "context-guard",
];
const HOOKS_INFORMATIVOS: [&str; 12] = [
    "kf-painel-hook",
    "skill-fase-aviso",
    "context-budget",
    "pendentes",
    "notes-hook",
    "wt-curator",
    "health",
    "handoff",
    "handoff-resume",
    "study",
    "sp-journal",
    "avisos",
];

fn hook_id(comando: &str) -> String {
    if let Some(i) = comando.find(".claude/hooks/") {
        let resto = &comando[i + ".claude/hooks/".len()..];
        return resto
            .split(|c: char| c == '"' || c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_string();
    }
    let tokens: Vec<&str> = comando.split_whitespace().collect();
    if let Some(i) = tokens
        .iter()
        .position(|t| *t == "kf" || t.ends_with("$(kf"))
    {
        return tokens.get(i + 1).copied().unwrap_or("").to_string();
    }
    if comando.contains("study due") {
        return "study".to_string();
    }
    tokens.first().copied().unwrap_or("").to_string()
}

pub(super) fn hooks_rc(raiz: &Path) -> R<Res> {
    let caminho = raiz.join(".claude/settings.json");
    let Ok(texto) = fs::read_to_string(&caminho) else {
        return Ok(res("hooks-rc", "ok", "sem settings.json", vec![], 0));
    };
    let v: Value = serde_json::from_str(&texto).map_err(|e| format!("settings.json: {e}"))?;
    let mut sem_registo: Vec<String> = Vec::new();
    let mut total = 0;
    if let Some(eventos) = v.get("hooks").and_then(Value::as_object) {
        for grupos in eventos.values().filter_map(Value::as_array) {
            for grupo in grupos {
                let hooks = grupo.get("hooks").and_then(Value::as_array);
                for h in hooks.into_iter().flatten() {
                    let Some(cmd) = h.get("command").and_then(Value::as_str) else {
                        continue;
                    };
                    total += 1;
                    let id = hook_id(cmd);
                    let conhecido = HOOKS_BLOQUEIO_RC2.contains(&id.as_str())
                        || HOOKS_BLOQUEIO_JSON.contains(&id.as_str())
                        || HOOKS_INFORMATIVOS.contains(&id.as_str());
                    if !conhecido && !sem_registo.contains(&id) {
                        sem_registo.push(id);
                    }
                }
            }
        }
    }
    if sem_registo.is_empty() {
        Ok(res(
            "hooks-rc",
            "ok",
            &format!("{total} hooks classificados"),
            vec![],
            0,
        ))
    } else {
        Ok(res(
            "hooks-rc",
            "aviso",
            &format!("{} hooks sem teste de rc", sem_registo.len()),
            sem_registo,
            0,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::health::testutil::*;
    use serde_json::json;

    fn settings_com(raiz: &Path, comandos: &[&str]) {
        fs::create_dir_all(raiz.join(".claude")).unwrap();
        let hooks: Vec<Value> = comandos
            .iter()
            .map(|c| json!({"type": "command", "command": c}))
            .collect();
        let doc = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": hooks}]}});
        fs::write(raiz.join(".claude/settings.json"), doc.to_string()).unwrap();
    }

    #[test]
    fn hooks_rc_classifica_conhecidos() {
        let v = vault();
        settings_com(
            v.path(),
            &[
                "KF_GUARD=shadow kf guard",
                "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/guard-branch.js\"",
                "kf ask-guard",
                "kf health --hook",
            ],
        );
        let r = hooks_rc(v.path()).unwrap();
        assert_eq!(
            (r.nivel.as_str(), r.resumo.as_str()),
            ("ok", "4 hooks classificados")
        );
    }

    #[test]
    fn hooks_rc_reads_kf_inside_command_substitution() {
        let v = vault();
        settings_com(
            v.path(),
            &[
                "e=$(kf sp-close-guard 2>&1); exit $?",
                "kf sp-loop check",
                "kf handoff --precompact",
            ],
        );
        let r = hooks_rc(v.path()).unwrap();
        assert_eq!(r.nivel, "ok", "{:?}", r.detalhe);
    }

    #[test]
    fn hooks_rc_flags_new_hook() {
        let v = vault();
        settings_com(
            v.path(),
            &["kf guard", "kf novo-bloqueio", "node .claude/hooks/novo.js"],
        );
        let r = hooks_rc(v.path()).unwrap();
        assert_eq!(r.nivel, "aviso");
        assert_eq!(
            r.detalhe,
            vec!["novo-bloqueio".to_string(), "novo.js".to_string()]
        );
    }

    #[test]
    fn hooks_rc_without_settings_is_ok() {
        let v = vault();
        assert_eq!(hooks_rc(v.path()).unwrap().nivel, "ok");
    }

    #[test]
    fn hooks_rc_settings_invalido_vira_erro() {
        let v = vault();
        fs::create_dir_all(v.path().join(".claude")).unwrap();
        fs::write(v.path().join(".claude/settings.json"), "{x").unwrap();
        assert!(hooks_rc(v.path()).is_err());
    }
}
