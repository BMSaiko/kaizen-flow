use crate::kf_errors::{iso, now_local};
use crate::panel_state::{active_count, exclusive, MAX_PARALLEL};
use crate::state_base::{
    is_final, new_sp, parse_created, py_str, queue_id, slug as check_slug, ts, StateError,
    UNREADABLE,
};
use jiff::civil::DateTime;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const OLD_LIMITS: [&str; 7] = [
    "max",
    "ate",
    "horas",
    "usd",
    "orcamento",
    "max_falhas",
    "concorrencia",
];

struct Old {
    data: Map<String, Value>,
    sessions: Map<String, Value>,
    done: Vec<String>,
    failed: Vec<String>,
    mode: &'static str,
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f != 0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => crate::pytext::strip(s).replace('_', "").parse::<i64>().ok(),
        _ => None,
    }
}

fn unknown(path: &Path, what: &str) -> StateError {
    StateError::new(format!(
        "estado antigo em formato desconhecido: {} ({what})",
        path.display()
    ))
}

fn read_old(path: &Path) -> Result<Option<Old>, StateError> {
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(StateError::new(format!(
                "estado antigo {UNREADABLE}: {} ({e})",
                path.display()
            )))
        }
    };
    let parsed = String::from_utf8(raw)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
    let value = parsed.map_err(|e| {
        StateError::new(format!(
            "estado antigo {UNREADABLE}: {} ({e}); corrigir ou apagar à mão",
            path.display()
        ))
    })?;
    let Value::Object(old) = value else {
        return Err(unknown(path, "sem `sessoes` nem `lancado`"));
    };
    if !old.contains_key("sessoes") && !old.contains_key("lancado") {
        return Err(unknown(path, "sem `sessoes` nem `lancado`"));
    }
    let mut sessions = Map::new();
    if truthy(old.get("sessoes")) {
        let Some(Value::Object(map)) = old.get("sessoes") else {
            return Err(unknown(path, "`sessoes` não é um objeto"));
        };
        for (k, v) in map {
            sessions.insert(k.clone(), if v.is_object() { v.clone() } else { json!({}) });
        }
    }
    let mut lists: Vec<Vec<String>> = Vec::new();
    for field in ["feitos", "falhados"] {
        let mut list = Vec::new();
        if truthy(old.get(field)) {
            let Some(Value::Array(items)) = old.get(field) else {
                return Err(unknown(
                    path,
                    &format!("`{field}` não é uma lista de slugs"),
                ));
            };
            for item in items {
                let Some(s) = item.as_str() else {
                    return Err(unknown(
                        path,
                        &format!("`{field}` não é uma lista de slugs"),
                    ));
                };
                list.push(s.to_string());
            }
        }
        lists.push(list);
    }
    if truthy(old.get("lancado")) {
        let Some(s) = old.get("lancado").and_then(|v| v.as_str()) else {
            return Err(unknown(path, "`lancado` não é um slug"));
        };
        if !sessions.contains_key(s) {
            sessions.insert(s.to_string(), json!({}));
        }
    }
    let concurrency = match old.get("concorrencia") {
        Some(v) if truthy(Some(v)) => {
            py_int(v).ok_or_else(|| unknown(path, "`concorrencia` não é um número"))?
        }
        _ => 1,
    };
    let failed = lists.pop().unwrap_or_default();
    let done = lists.pop().unwrap_or_default();
    Ok(Some(Old {
        data: old,
        sessions,
        done,
        failed,
        mode: if concurrency > 1 {
            "paralelo"
        } else {
            "sequencial"
        },
    }))
}

fn dedupe(items: &[String], skip: &[&Vec<String>], sessions: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in items {
        if !out.contains(s) && !sessions.contains_key(s) && !skip.iter().any(|l| l.contains(s)) {
            out.push(s.clone());
        }
    }
    out
}

pub fn migrate_old(
    path: Option<&Path>,
    root_arg: Option<&Path>,
    now: Option<DateTime>,
) -> Result<Option<String>, StateError> {
    let path: PathBuf = match path {
        Some(p) => p.to_path_buf(),
        None => PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join(".claude")
            .join("sp-fila-estado.json"),
    };
    let Some(old) = read_old(&path)? else {
        return Ok(None);
    };
    let done = dedupe(&old.done, &[], &old.sessions);
    let failed = dedupe(&old.failed, &[&done], &old.sessions);
    for s in old.sessions.keys().chain(done.iter()).chain(failed.iter()) {
        check_slug(s)?;
    }
    let created = old
        .data
        .get("inicio")
        .map(py_str_or_none)
        .and_then(|raw| parse_created(&raw))
        .unwrap_or_else(|| now.unwrap_or_else(now_local));
    let program = if truthy(old.data.get("programa")) {
        old.data.get("programa").cloned()
    } else {
        None
    };
    let fid = queue_id(program.as_ref(), Some(created))?;
    exclusive(root_arg, |r| {
        let d = r.join(&fid);
        if d.exists() {
            return Err(StateError::new(format!(
                "estado antigo já migrado: a fila {fid} existe"
            )));
        }
        if !old.sessions.is_empty() && active_count(r) + old.sessions.len() > MAX_PARALLEL {
            return Err(StateError::new(format!(
                "migração recusada: {} sessões em curso passam o teto de {MAX_PARALLEL} painéis",
                old.sessions.len()
            )));
        }
        std::fs::create_dir(&d).map_err(|e| StateError::new(e.to_string()))?;
        let now_ts = ts(now);
        let mut entries: Vec<(String, &str)> = Vec::new();
        entries.extend(done.iter().map(|s| (s.clone(), "done")));
        entries.extend(failed.iter().map(|s| (s.clone(), "falhou")));
        entries.extend(old.sessions.keys().map(|s| (s.clone(), "a-correr")));
        for (slug, state) in &entries {
            let mut sp = new_sp(&fid, slug, now);
            let empty = Map::new();
            let info = old
                .sessions
                .get(slug)
                .and_then(|v| v.as_object())
                .unwrap_or(&empty);
            sp.insert("estado".into(), json!(state));
            sp.insert("msg".into(), json!("migrado de sp-fila-estado.json"));
            sp.insert(
                "worktree".into(),
                info.get("worktree").cloned().unwrap_or(Value::Null),
            );
            sp.insert(
                "pane".into(),
                match info.get("painel") {
                    None | Some(Value::Null) => Value::Null,
                    Some(v) => json!(py_str(v)),
                },
            );
            sp.insert(
                "inicio".into(),
                if *state == "a-correr" {
                    info.get("inicio").cloned().unwrap_or(Value::Null)
                } else {
                    Value::Null
                },
            );
            sp.insert(
                "fim".into(),
                if is_final(state) {
                    json!(now_ts)
                } else {
                    Value::Null
                },
            );
            kf_disco::guardar(&d.join(format!("{slug}.json")), &Value::Object(sp))
                .map_err(StateError::new)?;
        }
        let mut limits = Map::new();
        for k in OLD_LIMITS {
            if let Some(v) = old.data.get(k).filter(|v| !v.is_null()) {
                limits.insert(k.to_string(), v.clone());
            }
        }
        let order: Vec<&String> = entries.iter().map(|(s, _)| s).collect();
        let queue = json!({
            "fila": fid, "programa": program, "modo": old.mode, "limites": limits, "ordem": order,
            "criada": iso(created), "migrada_de": path.display().to_string()
        });
        kf_disco::guardar(&d.join("fila.json"), &queue).map_err(StateError::new)?;
        Ok(Some(fid.clone()))
    })
}

fn py_str_or_none(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        other => py_str(other),
    }
}
