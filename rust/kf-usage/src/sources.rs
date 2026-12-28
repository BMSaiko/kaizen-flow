use crate::local::{parse_local, LOCAL_FORMATS};
use jiff::Timestamp;
use kf_core::parallel::map_balanced;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

pub struct Record {
    pub ts: Timestamp,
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

fn parse_ts(value: Option<&Value>) -> Option<Timestamp> {
    let s = value.and_then(Value::as_str)?;
    parse_local(s, &LOCAL_FORMATS)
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

fn jsonl_files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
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
                if path.extension().and_then(|e| e.to_str()) == Some("jsonl") && path.is_file() {
                    files.push(path);
                }
            }
        }
        files.sort();
        out.extend(files);
    }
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

pub fn scan_claude(root: &Path, known: Option<&HashSet<String>>) -> (SourceResult, Vec<Mention>) {
    let files = jsonl_files(root);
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

pub struct Mention {
    pub ts: Timestamp,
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
        let files: Vec<std::path::PathBuf> = (0..40)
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
