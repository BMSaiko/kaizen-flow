//! `kf ask-loop-block`: nega `AskUserQuestion` na sessão dona de um loop ativo.
//! Referência: `scripts/ask-loop-block.py`. rc 0 sempre (a negação vai no JSON do stdout).

use std::io::{Read, Write};

use crate::json::{self, Json};
use crate::loops;

const REASON: &str =
    "Loop ativo: proibido AskUserQuestion. Decide pelo defeito, regista numa linha; \
                      se bloqueado, para com a razão.";

/// JSON de negação se esta sessão é dona de um loop ativo, senão `None`.
pub fn decidir(payload: &Json) -> Option<Json> {
    let sid = payload.get("session_id").and_then(Json::as_str);
    if loops::ativos(None, sid).is_empty() {
        return None;
    }
    Some(crate::cmd::context_guard::obj(vec![(
        "hookSpecificOutput",
        crate::cmd::context_guard::obj(vec![
            ("hookEventName", Json::Str("PreToolUse".into())),
            ("permissionDecision", Json::Str("deny".into())),
            ("permissionDecisionReason", Json::Str(REASON.into())),
        ]),
    )]))
}

pub fn run(_args: &[String]) -> u8 {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let texto = String::from_utf8_lossy(&bytes).into_owned();
    let payload = json::parse(if texto.trim().is_empty() {
        "{}"
    } else {
        &texto
    })
    .unwrap_or(Json::Obj(Vec::new()));
    if let Some(v) = decidir(&payload) {
        let _ = writeln!(std::io::stdout(), "{}", json::dumps(&v, false));
    }
    0
}
