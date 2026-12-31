use crate::state_base::{
    apply_fields, check_fields, find, is_final, name, new_sp, queue_dirs, queue_id, read_json,
    read_sp, slug as check_slug, sp_files, stem, ts, Fields, ReadError, StateError, STATES,
    UNREADABLE,
};
use jiff::civil::DateTime;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const MAX_PARALLEL: usize = 3;
pub const ENV_ROOT: &str = "SP_FILA_ROOT";
pub const ACTIVE: [&str; 2] = ["a-correr", "pergunta"];
pub const MODES: [&str; 2] = ["sequencial", "paralelo"];
const LOCK_WAIT_S: f64 = 15.0;

pub(crate) fn transitions(from: &str) -> &'static [&'static str] {
    match from {
        "pendente" => &["a-correr", "bloqueado", "falhou"],
        "a-correr" => &["pergunta", "done", "bloqueado", "falhou"],
        "pergunta" => &["a-correr", "done", "bloqueado", "falhou"],
        "bloqueado" => &["a-correr", "pendente", "falhou"],
        "falhou" => &["pendente"],
        "done" => &["bloqueado"],
        _ => &[],
    }
}

pub fn is_active(state: &str) -> bool {
    ACTIVE.contains(&state)
}

pub fn root(root: Option<&Path>) -> PathBuf {
    if let Some(r) = root.filter(|r| !r.as_os_str().is_empty()) {
        return r.to_path_buf();
    }
    if let Ok(env) = std::env::var(ENV_ROOT) {
        if !env.is_empty() {
            return PathBuf::from(env);
        }
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".claude")
        .join("sp-fila")
}

fn io_err(e: impl std::fmt::Display) -> StateError {
    StateError::new(e.to_string())
}

fn state_of(sp: &Map<String, Value>) -> String {
    sp.get("estado")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn active_count(root: &Path) -> usize {
    let mut n = 0;
    for dir in queue_dirs(root) {
        for p in sp_files(&dir) {
            match read_sp(&p) {
                Ok(sp) => n += usize::from(is_active(&state_of(&sp))),
                Err(ReadError::NotFound) => {}
                Err(ReadError::State(_)) => n += 1,
            }
        }
    }
    n
}

pub(crate) fn exclusive<T>(
    root_arg: Option<&Path>,
    f: impl FnOnce(&Path) -> Result<T, StateError>,
) -> Result<T, StateError> {
    let r = root(root_arg);
    std::fs::create_dir_all(&r).map_err(io_err)?;
    kf_disco::bloqueio(&r.join("estado"), LOCK_WAIT_S, || f(&r)).map_err(StateError::new)?
}

fn save(path: &Path, value: &Value) -> Result<(), StateError> {
    kf_disco::guardar(path, value).map_err(StateError::new)
}

fn read_json_or(
    path: &Path,
    not_found: impl FnOnce() -> StateError,
) -> Result<Map<String, Value>, StateError> {
    match read_json(path) {
        Ok(m) => Ok(m),
        Err(ReadError::NotFound) => Err(not_found()),
        Err(ReadError::State(e)) => Err(e),
    }
}

pub fn create_queue(
    program: Option<&str>,
    mode: &str,
    limits: Option<Map<String, Value>>,
    order: &[String],
    root_arg: Option<&Path>,
    now: Option<DateTime>,
) -> Result<String, StateError> {
    if !MODES.contains(&mode) {
        return Err(StateError::new(format!(
            "modo inválido: {} (válidos: {})",
            crate::pytext::repr(mode),
            MODES.join(", ")
        )));
    }
    for s in order {
        check_slug(s)?;
    }
    let program_value = program.map(|p| Value::String(p.to_string()));
    let base = queue_id(program_value.as_ref(), now)?;
    exclusive(root_arg, |r| {
        let (mut fid, mut n) = (base.clone(), 1);
        while r.join(&fid).exists() {
            if program.is_some_and(|p| !p.is_empty()) {
                return Err(StateError::new(format!("fila já existe: {fid}")));
            }
            n += 1;
            fid = format!("{base}-{n}");
        }
        let d = r.join(&fid);
        std::fs::create_dir(&d).map_err(io_err)?;
        for s in order {
            save(
                &d.join(format!("{s}.json")),
                &Value::Object(new_sp(&fid, s, now)),
            )?;
        }
        let queue = json!({
            "fila": fid, "programa": program, "modo": mode, "limites": limits.unwrap_or_default(),
            "ordem": order, "criada": ts(now)
        });
        save(&d.join("fila.json"), &queue)?;
        Ok(fid)
    })
}

pub fn register(
    queue: &str,
    slug: &str,
    root_arg: Option<&Path>,
    now: Option<DateTime>,
    fields: &Fields,
) -> Result<Map<String, Value>, StateError> {
    name(queue, "fila")?;
    check_slug(slug)?;
    let fields = check_fields(fields)?;
    exclusive(root_arg, |r| {
        let d = r.join(queue);
        let mut queue_data = read_json_or(&d.join("fila.json"), || {
            StateError::new(format!("fila desconhecida: {queue}"))
        })?;
        let p = d.join(format!("{slug}.json"));
        let mut sp = match read_sp(&p) {
            Ok(sp) => sp,
            Err(ReadError::NotFound) => new_sp(queue, slug, now),
            Err(ReadError::State(e)) => return Err(e),
        };
        apply_fields(&mut sp, &fields);
        sp.insert("atualizado".to_string(), Value::String(ts(now)));
        save(&p, &Value::Object(sp.clone()))?;
        let order = queue_data
            .entry("ordem")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = order {
            if !list.iter().any(|v| v.as_str() == Some(slug)) {
                list.push(Value::String(slug.to_string()));
                save(&d.join("fila.json"), &Value::Object(queue_data.clone()))?;
            }
        }
        Ok(sp)
    })
}

pub fn read_sp_of(
    queue: &str,
    slug: &str,
    root_arg: Option<&Path>,
) -> Result<Map<String, Value>, StateError> {
    name(queue, "fila")?;
    check_slug(slug)?;
    let p = root(root_arg).join(queue).join(format!("{slug}.json"));
    match read_sp(&p) {
        Ok(sp) => Ok(sp),
        Err(ReadError::NotFound) => Err(StateError::new(format!(
            "slug desconhecido: {slug} (fila {queue})"
        ))),
        Err(ReadError::State(e)) => Err(e),
    }
}

pub fn read_queue(queue: &str, root_arg: Option<&Path>) -> Result<Value, StateError> {
    name(queue, "fila")?;
    let d = root(root_arg).join(queue);
    let data = read_json_or(&d.join("fila.json"), || {
        StateError::new(format!("fila desconhecida: {queue}"))
    })?;
    let mut sps: Vec<(String, Map<String, Value>)> = Vec::new();
    for p in sp_files(&d) {
        match read_sp(&p) {
            Ok(sp) => sps.push((stem(&p), sp)),
            Err(ReadError::NotFound) => {}
            Err(ReadError::State(e)) => return Err(e),
        }
    }
    let order: Vec<String> = data
        .get("ordem")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let mut out = Map::new();
    for (s, sp) in order.iter().filter_map(|s| {
        sps.iter()
            .find(|(n, _)| n == s)
            .map(|(_, sp)| (s, sp.clone()))
    }) {
        out.insert(s.clone(), Value::Object(sp));
    }
    for (n, sp) in &sps {
        if !out.contains_key(n) {
            out.insert(n.clone(), Value::Object(sp.clone()));
        }
    }
    Ok(json!({"fila": data, "sps": out}))
}

pub fn find_queue(slug: &str, root_arg: Option<&Path>) -> Result<String, StateError> {
    check_slug(slug)?;
    find(&root(root_arg), slug)
}

pub fn free_slots(root_arg: Option<&Path>) -> usize {
    MAX_PARALLEL.saturating_sub(active_count(&root(root_arg)))
}

pub struct Change<'a> {
    pub state: &'a str,
    pub msg: Option<&'a str>,
    pub now: Option<DateTime>,
    pub force_done: bool,
    pub fields: &'a Fields,
}

pub fn transition(
    slug: &str,
    change: &Change,
    queue: Option<&str>,
    root_arg: Option<&Path>,
) -> Result<Map<String, Value>, StateError> {
    let Change {
        state,
        msg,
        now,
        force_done,
        fields,
    } = *change;
    check_slug(slug)?;
    if !STATES.contains(&state) {
        return Err(StateError::new(format!(
            "estado inválido: {} (válidos: {})",
            crate::pytext::repr(state),
            STATES.join(", ")
        )));
    }
    let fields = check_fields(fields)?;
    if let Some(q) = queue {
        name(q, "fila")?;
    }
    if !root(root_arg).is_dir() {
        return Err(StateError::new(format!(
            "slug desconhecido: {slug} (nenhuma fila o regista)"
        )));
    }
    exclusive(root_arg, |r| {
        let fid = match queue {
            Some(q) => q.to_string(),
            None => find(r, slug)?,
        };
        let p = r.join(&fid).join(format!("{slug}.json"));
        let mut sp = match read_sp(&p) {
            Ok(sp) => sp,
            Err(ReadError::NotFound) => {
                return Err(StateError::new(format!(
                    "slug desconhecido: {slug} (fila {fid})"
                )));
            }
            Err(ReadError::State(e)) => return Err(e),
        };
        let current = state_of(&sp);
        let allowed = transitions(&current).contains(&state)
            || (force_done && state == "done" && current == "bloqueado");
        if state != current && !allowed {
            return Err(StateError::new(format!(
                "transição inválida: {slug} {current} → {state}"
            )));
        }
        if is_active(state) && !is_active(&current) && active_count(r) >= MAX_PARALLEL {
            return Err(StateError::no_slot(format!(
                "sem vaga: {MAX_PARALLEL} painéis ativos no total das filas; {slug} fica em {current}"
            )));
        }
        let now_ts = ts(now);
        apply_fields(&mut sp, &fields);
        if msg.is_some() || state != current {
            sp.insert(
                "msg".to_string(),
                msg.map_or(Value::Null, |m| Value::String(m.to_string())),
            );
        }
        let started = sp
            .get("inicio")
            .is_some_and(|v| !v.is_null() && v.as_str() != Some(""));
        if state == "pendente" {
            sp.insert("inicio".to_string(), Value::Null);
        } else if state == "a-correr" && !started {
            sp.insert("inicio".to_string(), Value::String(now_ts.clone()));
        }
        sp.insert(
            "fim".to_string(),
            if is_final(state) {
                Value::String(now_ts.clone())
            } else {
                Value::Null
            },
        );
        sp.insert("estado".to_string(), Value::String(state.to_string()));
        sp.insert("atualizado".to_string(), Value::String(now_ts));
        save(&p, &Value::Object(sp.clone()))?;
        Ok(sp)
    })
}

pub fn claim_slot(
    slug: &str,
    queue: Option<&str>,
    root_arg: Option<&Path>,
    now: Option<DateTime>,
    fields: &Fields,
) -> Result<bool, StateError> {
    match transition(
        slug,
        &Change {
            state: "a-correr",
            msg: None,
            now,
            force_done: false,
            fields,
        },
        queue,
        root_arg,
    ) {
        Ok(_) => Ok(true),
        Err(e) if e.no_slot => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn queues(root_arg: Option<&Path>) -> Vec<Value> {
    let mut out = Vec::new();
    for d in queue_dirs(&root(root_arg)) {
        let dir_name = d
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut data = match read_json(&d.join("fila.json")) {
            Ok(m) => m,
            Err(_) => {
                let mut m = Map::new();
                m.insert(
                    "erro".to_string(),
                    Value::String(format!("fila.json {UNREADABLE}")),
                );
                m
            }
        };
        data.insert("fila".to_string(), Value::String(dir_name.clone()));
        let mut sps: Vec<(String, Value)> = Vec::new();
        for p in sp_files(&d) {
            let s = stem(&p);
            match read_sp(&p) {
                Ok(sp) => sps.push((s, Value::Object(sp))),
                Err(ReadError::NotFound) => {}
                Err(ReadError::State(_)) => {
                    sps.push((
                        s.clone(),
                        json!({"slug": s, "fila": dir_name, "estado": UNREADABLE}),
                    ));
                }
            }
        }
        let order: Vec<String> = data
            .get("ordem")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let ordered: Vec<String> = order
            .into_iter()
            .filter(|s| sps.iter().any(|(n, _)| n == s))
            .collect();
        let mut list: Vec<Value> = Vec::new();
        for s in &ordered {
            list.extend(sps.iter().find(|(n, _)| n == s).map(|(_, sp)| sp.clone()));
        }
        for (n, v) in &sps {
            if !ordered.contains(n) {
                list.push(v.clone());
            }
        }
        data.insert("sps".to_string(), Value::Array(list));
        out.push(Value::Object(data));
    }
    out
}

pub fn remove_queue(queue: &str, root_arg: Option<&Path>) -> Result<bool, StateError> {
    name(queue, "fila")?;
    exclusive(root_arg, |r| {
        let d = r.join(queue);
        if !d.join("fila.json").is_file() {
            return Ok(false);
        }
        std::fs::remove_dir_all(&d).map_err(io_err)?;
        Ok(true)
    })
}

pub fn active_queues(root_arg: Option<&Path>) -> Vec<Value> {
    queues(root_arg)
        .into_iter()
        .filter(|f| {
            f.get("sps").and_then(|v| v.as_array()).is_some_and(|sps| {
                sps.iter().any(|sp| {
                    !sp.get("estado")
                        .and_then(|v| v.as_str())
                        .is_some_and(is_final)
                })
            })
        })
        .collect()
}
