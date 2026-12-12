use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::path::Path;

pub struct Record {
    pub ts: DateTime<Local>,
    pub session: String,
    pub model: String,
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
}

pub struct SourceResult {
    pub records: Vec<Record>,
    pub unknown: usize,
}

pub fn num(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                return if i < 0 { 0 } else { i };
            }
            match n.as_f64() {
                Some(x) if x.is_finite() && x >= 0.0 => x as i64,
                _ => 0,
            }
        }
        _ => 0,
    }
}

fn lines(path: &Path) -> Vec<Value> {
    let raw = match std::fs::read(path) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&raw);
    let mut out = Vec::new();
    for line in text.lines() {
        if let Ok(Value::Object(d)) = serde_json::from_str::<Value>(line) {
            out.push(Value::Object(d));
        }
    }
    out
}

fn parse_ts(value: Option<&Value>) -> Option<DateTime<Local>> {
    let s = value.and_then(Value::as_str)?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Local));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d",
    ] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s, fmt) {
            return n.and_local_timezone(Local).single();
        }
        if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            if let Some(n) = d.and_hms_opt(0, 0, 0) {
                return n.and_local_timezone(Local).single();
            }
        }
    }
    None
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::Bool(b)) => *b,
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        _ => false,
    }
}

fn py_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn tail_slice(s: &str, from: usize, to: usize) -> String {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let start = len.saturating_sub(from);
    let end = len.saturating_sub(to);
    if start >= end {
        return String::new();
    }
    String::from_utf8_lossy(&bytes[start..end]).to_string()
}

fn jsonl_files(root: &Path, recursive: bool) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if !recursive {
        let subdirs = match std::fs::read_dir(root) {
            Ok(e) => e,
            Err(_) => return out,
        };
        let mut dirs: Vec<std::path::PathBuf> = subdirs
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let mut files: Vec<std::path::PathBuf> = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("jsonl") && path.is_file()
                    {
                        files.push(path);
                    }
                }
            }
            files.sort();
            out.extend(files);
        }
        return out;
    }
    let mut dirs = vec![root.to_path_buf()];
    let mut i = 0;
    while i < dirs.len() {
        let dir = dirs[i].clone();
        i += 1;
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let mut sub: Vec<std::path::PathBuf> = Vec::new();
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                sub.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") && path.is_file() {
                files.push(path);
            }
        }
        files.sort();
        out.extend(files);
        dirs.extend(sub);
    }
    out.sort();
    out
}

pub fn read_claude(root: &Path) -> SourceResult {
    let mut seen: Vec<(Option<Value>, Option<Value>)> = Vec::new();
    let mut out = Vec::new();
    let mut unknown = 0usize;
    for path in jsonl_files(root, false) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let sid: String = name.chars().take(8).collect();
        for d in lines(&path) {
            if get_str(&d, "type") != Some("assistant") {
                continue;
            }
            let m = match d.get("message").and_then(Value::as_object) {
                Some(m) => m.clone(),
                None => continue,
            };
            let usage = match m.get("usage").and_then(Value::as_object) {
                Some(u) => u.clone(),
                None => {
                    if m.get("model").and_then(Value::as_str) != Some("<synthetic>") {
                        unknown += 1;
                    }
                    continue;
                }
            };
            let key = (m.get("id").cloned(), d.get("requestId").cloned());
            if key != (None, None) {
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
            }
            let ts = match parse_ts(d.get("timestamp")) {
                Some(t) => t,
                None => continue,
            };
            let model = m.get("model");
            if model.and_then(Value::as_str) == Some("<synthetic>") {
                continue;
            }
            let model = model.and_then(Value::as_str).unwrap_or("?").to_string();
            out.push(Record {
                ts,
                session: sid.clone(),
                model,
                input: num(usage.get("input_tokens")),
                output: num(usage.get("output_tokens")),
                cache_read: num(usage.get("cache_read_input_tokens")),
                cache_write: num(usage.get("cache_creation_input_tokens")),
            });
        }
    }
    out.sort_by_key(|a| a.ts);
    SourceResult {
        records: out,
        unknown,
    }
}

pub fn read_codex(root: &Path) -> SourceResult {
    let mut out = Vec::new();
    let mut unknown = 0usize;
    for path in jsonl_files(root, true) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let mut sid: Option<String> = None;
        let mut model = "?".to_string();
        let mut last_total: Option<Value> = None;
        for d in lines(&path) {
            let p = match d.get("payload").and_then(Value::as_object) {
                Some(p) => p.clone(),
                None => continue,
            };
            let dtype = get_str(&d, "type").unwrap_or("");
            if dtype == "session_meta" {
                let picked = if truthy(p.get("id")) {
                    p.get("id")
                } else if truthy(p.get("session_id")) {
                    p.get("session_id")
                } else {
                    None
                };
                let s = py_str(picked);
                let short: String = s.chars().take(8).collect();
                sid = if short.is_empty() { None } else { Some(short) };
            } else if dtype == "turn_context" {
                if let Some(m) = p.get("model").and_then(Value::as_str) {
                    if !m.is_empty() {
                        model = m.to_string();
                    }
                }
            } else if dtype == "event_msg"
                && p.get("type").and_then(Value::as_str) == Some("token_count")
            {
                let info = p.get("info");
                if info.map(|v| v.is_null()).unwrap_or(true) {
                    continue;
                }
                let info = match info.and_then(Value::as_object) {
                    Some(i) => i.clone(),
                    None => {
                        unknown += 1;
                        continue;
                    }
                };
                if info
                    .get("last_token_usage")
                    .and_then(Value::as_object)
                    .is_none()
                {
                    unknown += 1;
                    continue;
                }
                let total = info.get("total_token_usage").cloned();
                if total.as_ref().map(|t| !t.is_null()).unwrap_or(false)
                    && last_total.as_ref() == Some(&total.clone().unwrap())
                {
                    continue;
                }
                last_total = total;
                let ts = match parse_ts(d.get("timestamp")) {
                    Some(t) => t,
                    None => continue,
                };
                let u = info
                    .get("last_token_usage")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap();
                let cached = num(u.get("cached_input_tokens"));
                let input = num(u.get("input_tokens")).saturating_sub(cached).max(0);
                let output = num(u.get("output_tokens"));
                let session = sid.clone().unwrap_or_else(|| tail_slice(&name, 14, 6));
                out.push(Record {
                    ts,
                    session,
                    model: model.clone(),
                    input,
                    output,
                    cache_read: cached,
                    cache_write: 0,
                });
            }
        }
    }
    out.sort_by_key(|a| a.ts);
    SourceResult {
        records: out,
        unknown,
    }
}
