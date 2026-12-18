use crate::kf_errors::{iso, now_local, parse_iso};
use crate::pytext::repr;
use chrono::NaiveDateTime;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const STATES: [&str; 6] = [
    "pendente",
    "a-correr",
    "pergunta",
    "done",
    "bloqueado",
    "falhou",
];
pub const UNREADABLE: &str = "ilegível";
pub const FINAL: [&str; 2] = ["done", "falhou"];
pub const FIELDS: [&str; 11] = [
    "modelo",
    "worktree",
    "pane",
    "nome",
    "fase",
    "pergunta",
    "origem_titulo",
    "origem_pane",
    "aviso",
    "motivo",
    "retoma_em",
];
pub const NOT_SP: [&str; 2] = ["fila.json", "vigia.json"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateError {
    pub msg: String,
    pub no_slot: bool,
}

impl StateError {
    pub fn new(msg: impl Into<String>) -> StateError {
        StateError {
            msg: msg.into(),
            no_slot: false,
        }
    }

    pub fn no_slot(msg: impl Into<String>) -> StateError {
        StateError {
            msg: msg.into(),
            no_slot: true,
        }
    }
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.msg)
    }
}

pub(crate) enum ReadError {
    NotFound,
    State(StateError),
}

impl From<StateError> for ReadError {
    fn from(e: StateError) -> ReadError {
        ReadError::State(e)
    }
}

pub(crate) fn is_final(state: &str) -> bool {
    FINAL.contains(&state)
}

pub fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(s) => repr(s),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

pub fn py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

fn name_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,149}\n?\z").unwrap())
}

fn device_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"(?i)^(con|prn|aux|nul|com[0-9]|lpt[0-9])(\.|\n?\z)").unwrap())
}

pub fn name(value: &str, what: &str) -> Result<(), StateError> {
    if !name_re().is_match(value) || value.contains("..") || value.ends_with('.') {
        return Err(StateError::new(format!("{what} inválido: {}", repr(value))));
    }
    if device_re().is_match(value) {
        return Err(StateError::new(format!(
            "{what} inválido: {} (nome reservado no Windows)",
            repr(value)
        )));
    }
    Ok(())
}

pub(crate) fn name_value(value: &Value, what: &str) -> Result<(), StateError> {
    match value {
        Value::String(s) => name(s, what),
        other => Err(StateError::new(format!(
            "{what} inválido: {}",
            py_repr(other)
        ))),
    }
}

pub fn slug(value: &str) -> Result<(), StateError> {
    name(value, "slug")?;
    if value.to_lowercase() == "fila" {
        return Err(StateError::new(format!(
            "slug inválido: {} (reservado)",
            repr(value)
        )));
    }
    Ok(())
}

pub fn queue_id(program: Option<&Value>, now: Option<NaiveDateTime>) -> Result<String, StateError> {
    if let Some(p) = program {
        let truthy = match p {
            Value::Null | Value::Bool(false) => false,
            Value::String(s) => !s.is_empty(),
            Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            Value::Bool(true) => true,
        };
        if truthy {
            name_value(p, "programa")?;
            return Ok(p.as_str().unwrap_or_default().to_string());
        }
    }
    Ok(format!(
        "fila-{}",
        now.unwrap_or_else(now_local).format("%Y%m%d-%H%M%S")
    ))
}

pub fn ts(now: Option<NaiveDateTime>) -> String {
    if now.is_none() {
        if let Ok(env) = std::env::var("KF_AGORA") {
            if !env.is_empty() {
                return env;
            }
        }
    }
    iso(now.unwrap_or_else(now_local))
}

pub(crate) fn read_json(path: &Path) -> Result<Map<String, Value>, ReadError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(ReadError::NotFound),
        Err(e) => {
            return Err(
                StateError::new(format!("estado {UNREADABLE}: {} ({e})", path.display())).into(),
            );
        }
    };
    let parsed = String::from_utf8(bytes)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
    match parsed {
        Err(e) => {
            Err(StateError::new(format!("estado {UNREADABLE}: {} ({e})", path.display())).into())
        }
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(StateError::new(format!(
            "estado {UNREADABLE}: {} (não é um objeto JSON)",
            path.display()
        ))
        .into()),
    }
}

pub(crate) fn read_sp(path: &Path) -> Result<Map<String, Value>, ReadError> {
    let data = read_json(path)?;
    let ok = data
        .get("estado")
        .and_then(|v| v.as_str())
        .is_some_and(|s| STATES.contains(&s));
    if !ok {
        let shown = data.get("estado").map_or("None".to_string(), py_repr);
        return Err(StateError::new(format!(
            "estado {UNREADABLE}: {} (estado {shown})",
            path.display()
        ))
        .into());
    }
    Ok(data)
}

pub(crate) fn queue_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("fila.json").is_file())
        .collect();
    dirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    dirs
}

pub(crate) fn sp_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            n.ends_with(".json") && !NOT_SP.contains(&n.to_lowercase().as_str())
        })
        .collect();
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    files
}

pub fn stem(path: &Path) -> String {
    let n = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match n.rfind('.') {
        Some(i) if i > 0 => n[..i].to_string(),
        _ => n,
    }
}

pub(crate) fn new_sp(fid: &str, slug: &str, now: Option<NaiveDateTime>) -> Map<String, Value> {
    let Value::Object(map) = json!({
        "slug": slug, "fila": fid, "estado": "pendente", "modelo": null, "worktree": null, "pane": null,
        "inicio": null, "fim": null, "msg": null, "atualizado": ts(now), "fase": null, "pergunta": null
    }) else {
        unreachable!()
    };
    map
}

pub type Fields = Vec<(String, Option<String>)>;

pub fn check_fields(fields: &Fields) -> Result<Fields, StateError> {
    let mut unknown: Vec<&str> = fields
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !FIELDS.contains(k))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        return Err(StateError::new(format!(
            "campo desconhecido: {} (válidos: {})",
            unknown.join(", "),
            FIELDS.join(", ")
        )));
    }
    Ok(fields.clone())
}

pub(crate) fn apply_fields(sp: &mut Map<String, Value>, fields: &Fields) {
    for (k, v) in fields {
        sp.insert(
            k.clone(),
            v.as_ref().map_or(Value::Null, |s| Value::String(s.clone())),
        );
    }
}

pub fn find(root: &Path, slug: &str) -> Result<String, StateError> {
    let mut candidates: Vec<(bool, String, String)> = Vec::new();
    for dir in queue_dirs(root) {
        let p = dir.join(format!("{slug}.json"));
        if !p.is_file() {
            continue;
        }
        let finished = match read_sp(&p) {
            Ok(sp) => sp
                .get("estado")
                .and_then(|v| v.as_str())
                .is_some_and(is_final),
            Err(_) => false,
        };
        let created = match read_json(&dir.join("fila.json")) {
            Ok(m) => m
                .get("criada")
                .map(|v| {
                    if v.is_null() {
                        String::new()
                    } else {
                        py_str(v)
                    }
                })
                .unwrap_or_default(),
            Err(_) => String::new(),
        };
        candidates.push((
            !finished,
            created,
            dir.file_name().unwrap().to_string_lossy().into_owned(),
        ));
    }
    candidates.into_iter().max().map(|c| c.2).ok_or_else(|| {
        StateError::new(format!(
            "slug desconhecido: {slug} (nenhuma fila o regista)"
        ))
    })
}

pub(crate) fn parse_created(raw: &str) -> Option<NaiveDateTime> {
    parse_iso(raw)
}
