use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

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

type Key = (Option<Value>, Option<Value>);

#[derive(Default)]
struct FileScan {
    records: Vec<(Key, Record)>,
    mentions: Vec<Mention>,
    unknown: usize,
}

fn scan_file(path: &Path, known: Option<&HashSet<String>>) -> FileScan {
    let mut scan = FileScan::default();
    let session: String = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .chars()
        .take(8)
        .collect();
    let Ok(raw) = std::fs::read(path) else {
        return scan;
    };
    for line in String::from_utf8_lossy(&raw).lines() {
        let assistant = line.contains("\"assistant\"");
        let mentionable = known.is_some()
            && (assistant || line.contains("\"user\""))
            && !line.contains("\"tool_result\"");
        if !assistant && !mentionable {
            continue;
        }
        let Ok(d) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(known) = known.filter(|_| mentionable) {
            scan.mentions.extend(mention(&d, &session, known));
        }
        if get_str(&d, "type") != Some("assistant") {
            continue;
        }
        let Some(m) = d.get("message").and_then(Value::as_object) else {
            continue;
        };
        let Some(usage) = m.get("usage").and_then(Value::as_object) else {
            if m.get("model").and_then(Value::as_str) != Some("<synthetic>") {
                scan.unknown += 1;
            }
            continue;
        };
        let key = (m.get("id").cloned(), d.get("requestId").cloned());
        let Some(ts) = parse_ts(d.get("timestamp")) else {
            continue;
        };
        let model = m.get("model").and_then(Value::as_str);
        if model == Some("<synthetic>") {
            continue;
        }
        let record = Record {
            ts,
            session: session.clone(),
            model: model.unwrap_or("?").to_string(),
            input: num(usage.get("input_tokens")),
            output: num(usage.get("output_tokens")),
            cache_read: num(usage.get("cache_read_input_tokens")),
            cache_write: num(usage.get("cache_creation_input_tokens")),
        };
        scan.records.push((key, record));
    }
    scan
}

fn map_balanced<T: Send>(files: &[PathBuf], map: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let mut queue: Vec<(u64, usize)> = files
        .iter()
        .enumerate()
        .map(|(i, p)| (std::fs::metadata(p).map_or(0, |m| m.len()), i))
        .collect();
    queue.sort_by_key(|&(size, i)| (std::cmp::Reverse(size), i));
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(files.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    while let Some(&(_, i)) = queue.get(next.fetch_add(1, Ordering::Relaxed)) {
                        out.push((i, map(&files[i])));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    done.sort_by_key(|&(i, _)| i);
    done.into_iter().map(|(_, t)| t).collect()
}

pub fn scan_claude(root: &Path, known: Option<&HashSet<String>>) -> (SourceResult, Vec<Mention>) {
    let files = jsonl_files(root, false);
    let scans = map_balanced(&files, |p| scan_file(p, known));
    let mut seen: HashSet<String> = HashSet::new();
    let mut records = Vec::new();
    let mut mentions = Vec::new();
    let mut unknown = 0;
    for scan in scans {
        unknown += scan.unknown;
        mentions.extend(scan.mentions);
        for (key, record) in scan.records {
            if key != (None, None) && !seen.insert(format!("{key:?}")) {
                continue;
            }
            records.push(record);
        }
    }
    records.sort_by_key(|a| a.ts);
    mentions.sort_by_key(|m| m.ts);
    (SourceResult { records, unknown }, mentions)
}

pub fn read_claude(root: &Path) -> SourceResult {
    scan_claude(root, None).0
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

pub struct Mention {
    pub ts: DateTime<Local>,
    pub session: String,
    pub slug: String,
}

fn referenced_text(d: &Value) -> String {
    if truthy(d.get("isMeta")) || truthy(d.get("isSidechain")) {
        return String::new();
    }
    let kind = get_str(d, "type");
    let Some(content) = d.get("message").and_then(|m| m.get("content")) else {
        return String::new();
    };
    match (kind, content) {
        (Some("user"), Value::String(s)) => s.clone(),
        (Some("user"), Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| get_str(b, "type") == Some("text"))
            .filter_map(|b| get_str(b, "text"))
            .collect::<Vec<_>>()
            .join(" "),
        (Some("assistant"), Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| get_str(b, "type") == Some("tool_use"))
            .filter_map(|b| b.get("input"))
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn mention(d: &Value, session: &str, known: &HashSet<String>) -> Option<Mention> {
    let text = referenced_text(d);
    let found: HashSet<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .filter(|t| t.contains('-') && known.contains(*t))
        .collect();
    let slug = found.iter().next().filter(|_| found.len() == 1)?;
    Some(Mention {
        ts: parse_ts(d.get("timestamp"))?,
        session: session.to_string(),
        slug: slug.to_string(),
    })
}

#[cfg(test)]
mod balanced_tests {
    use super::*;

    #[test]
    fn results_keep_the_input_order_whatever_the_file_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<PathBuf> = (0..40)
            .map(|i| {
                let path = dir.path().join(format!("{i:02}"));
                std::fs::write(&path, "x".repeat((i * 7) % 11)).unwrap();
                path
            })
            .collect();
        assert_eq!(map_balanced(&files, |p| p.to_path_buf()), files);
        assert!(map_balanced(&[], |p| p.to_path_buf()).is_empty());
    }
}

#[cfg(test)]
mod mention_source_tests {
    use super::*;

    #[test]
    fn user_text_and_assistant_tool_input_both_yield_mentions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session1.jsonl");
        let lines = [
            r#"{"type":"user","timestamp":"2026-01-01T00:00:00Z","message":{"content":"run alpha-one"}}"#,
            r#"{"type":"assistant","timestamp":"2026-01-01T00:01:00Z","message":{"content":[{"type":"tool_use","input":{"command":"kf sp-estado beta-two"}}]}}"#,
            r#"{"type":"system","timestamp":"2026-01-01T00:02:00Z","message":{"content":"gamma-three"}}"#,
        ];
        std::fs::write(&path, lines.join("\n")).unwrap();
        let known: HashSet<String> = ["alpha-one", "beta-two", "gamma-three"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let slugs: Vec<String> = scan_file(&path, Some(&known))
            .mentions
            .into_iter()
            .map(|m| m.slug)
            .collect();
        assert_eq!(slugs, ["alpha-one", "beta-two"]);
    }
}
