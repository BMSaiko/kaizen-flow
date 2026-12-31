use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

pub(super) const DEFAULT_DAYS: u64 = 14;
const EXPLORE: [&str; 4] = ["Read", "Grep", "Glob", "Agent"];
const EDIT: [&str; 3] = ["Edit", "Write", "NotebookEdit"];
const SHELL_EDITS: [&str; 5] = ["git commit", "git apply", "sed -i", "cat >", "write_text("];
const SHELL_READS: [&str; 10] = [
    "cat ", "head ", "tail ", "sed -n", "rg ", "grep ", "fd ", "ls ", "git show", "git log",
];

#[derive(Debug, PartialEq)]
pub(crate) struct Resume {
    pub day: String,
    pub kind: &'static str,
    pub calls: usize,
    pub reads: usize,
    pub tokens: u64,
    pub edited: bool,
}

fn prompt_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn kind_of(prompt: &str) -> Option<&'static str> {
    if prompt.contains("kf handoff --consume") {
        Some("handoff")
    } else if prompt.contains("<command-name>/michi") {
        Some("sp")
    } else {
        None
    }
}

fn is_edit(name: &str, input: &Value) -> bool {
    if EDIT.contains(&name) {
        let path = input["file_path"].as_str().unwrap_or("");
        return !path.starts_with("/tmp/") && !path.contains("/scratchpad/");
    }
    let command = input["command"].as_str().unwrap_or("");
    name == "Bash" && SHELL_EDITS.iter().any(|m| command.contains(m))
}

fn is_read(name: &str, input: &Value) -> bool {
    let command = input["command"].as_str().unwrap_or("");
    let shell = command
        .split(['|', ';', '&', '\n'])
        .any(|part| SHELL_READS.iter().any(|r| part.trim_start().starts_with(r)));
    EXPLORE.contains(&name) || (name == "Bash" && shell)
}

fn context(message: &Value) -> u64 {
    [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .map(|k| message["usage"][k].as_u64().unwrap_or(0))
    .sum()
}

pub(crate) fn measure(lines: impl Iterator<Item = String>) -> Option<Resume> {
    let mut out: Option<Resume> = None;
    let mut first = 0;
    for line in lines {
        let is_user = line.contains("\"type\":\"user\"");
        if !is_user && !line.contains("\"type\":\"assistant\"") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if entry["isSidechain"] == true {
            continue;
        }
        let message = &entry["message"];
        if entry["type"] == "user" {
            if out.is_none() {
                if let Some(kind) = kind_of(&prompt_text(&message["content"])) {
                    out = Some(Resume {
                        day: entry["timestamp"].as_str()?.get(..10)?.to_string(),
                        kind,
                        calls: 0,
                        reads: 0,
                        tokens: 0,
                        edited: false,
                    });
                }
            }
            continue;
        }
        if entry["type"] != "assistant" {
            continue;
        }
        let r = out.as_mut()?;
        let now = context(message);
        if first == 0 {
            first = now;
        }
        r.tokens = r.tokens.max(now.saturating_sub(first));
        for tool in message["content"].as_array().into_iter().flatten() {
            if tool["type"] != "tool_use" {
                continue;
            }
            let name = tool["name"].as_str().unwrap_or("");
            if is_edit(name, &tool["input"]) {
                r.edited = true;
                return out;
            }
            r.calls += 1;
            if is_read(name, &tool["input"]) {
                r.reads += 1;
            }
        }
    }
    out.filter(|_| first > 0)
}

fn transcripts(root: &Path, since: std::time::SystemTime) -> Vec<PathBuf> {
    let dirs = std::fs::read_dir(root).into_iter().flatten().flatten();
    dirs.filter_map(|d| std::fs::read_dir(d.path()).ok())
        .flat_map(|files| files.flatten())
        .filter(|f| {
            f.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m >= since)
        })
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect()
}

fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

pub(crate) fn render(rows: &[Resume]) -> String {
    if rows.is_empty() {
        return "sem retomas no período".into();
    }
    let mut groups: BTreeMap<(&str, &str), Vec<&Resume>> = BTreeMap::new();
    for r in rows {
        groups.entry((&r.day, r.kind)).or_default().push(r);
    }
    let mut out = vec![
        "Até à 1.ª alteração (medianas das sessões que alteraram algo)".to_string(),
        "| Dia | Tipo | Retomas | Sem alterações | Chamadas | Leituras | Contexto |".to_string(),
        "|---|---|---|---|---|---|---|".to_string(),
    ];
    for ((day, kind), group) in groups {
        let done: Vec<&&Resume> = group.iter().filter(|r| r.edited).collect();
        let cells = if done.is_empty() {
            "- | - | -".to_string()
        } else {
            format!(
                "{} | {} | {}K",
                median(done.iter().map(|r| r.calls as u64).collect()),
                median(done.iter().map(|r| r.reads as u64).collect()),
                median(done.iter().map(|r| r.tokens).collect()) / 1000
            )
        };
        out.push(format!(
            "| {day} | {kind} | {} | {} | {cells} |",
            group.len(),
            group.len() - done.len()
        ));
    }
    out.join("\n")
}

pub(crate) fn run(days: u64) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let root = Path::new(&home).join(".claude/projects");
    let age = std::time::Duration::from_secs(days.saturating_mul(86_400));
    let since = std::time::SystemTime::now()
        .checked_sub(age)
        .unwrap_or(std::time::UNIX_EPOCH);
    let rows: Vec<Resume> = transcripts(&root, since)
        .iter()
        .filter_map(|p| std::fs::File::open(p).ok())
        .filter_map(|f| measure(BufReader::new(f).lines().map_while(Result::ok)))
        .collect();
    render(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> String {
        serde_json::json!({"type":"user","timestamp":"2026-12-24T10:00:00Z","message":{"content":text}}).to_string()
    }

    fn tool(name: &str, input: Value, tokens: u64) -> String {
        serde_json::json!({"type":"assistant","message":{"usage":{"input_tokens":tokens},"content":[{"type":"tool_use","name":name,"input":input}]}}).to_string()
    }

    fn run_on(lines: Vec<String>) -> Option<Resume> {
        measure(lines.into_iter())
    }

    #[test]
    fn counts_until_the_first_real_edit() {
        let r = run_on(vec![
            user("<command-name>/clear</command-name>"),
            user("corre `kf handoff --consume \"x\"`"),
            tool(
                "Bash",
                serde_json::json!({"command":"kf handoff --consume x"}),
                1000,
            ),
            tool("Read", serde_json::json!({}), 2000),
            tool(
                "Bash",
                serde_json::json!({"command":"cd x && rg foo src"}),
                3000,
            ),
            tool(
                "Write",
                serde_json::json!({"file_path":"/tmp/body.md"}),
                4000,
            ),
            tool("Edit", serde_json::json!({"file_path":"/r/a.rs"}), 9000),
            tool("Read", serde_json::json!({}), 90000),
        ])
        .unwrap();
        assert_eq!((r.calls, r.reads, r.tokens, r.edited), (4, 2, 8000, true));
        assert_eq!((r.day.as_str(), r.kind), ("2026-12-24", "handoff"));
    }

    #[test]
    fn ignores_other_sessions_and_flags_idle_ones() {
        let read = || tool("Read", serde_json::json!({}), 10);
        assert!(run_on(vec![user("olá"), read()]).is_none());
        assert!(run_on(vec![user("kf handoff --consume x")]).is_none());
        let idle = run_on(vec![user("<command-name>/michi</command-name>"), read()]).unwrap();
        assert!(!idle.edited && idle.kind == "sp");
        assert!(render(&[idle]).contains("| 2026-12-24 | sp | 1 | 1 | - | - | - |"));
        assert_eq!(render(&[]), "sem retomas no período");
    }
}
