use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

pub const EVERY_SHELL_CALL: &str = "@shell";

fn is_name(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
}

fn leading_name(word: Option<&str>) -> Option<String> {
    let name: String = word?.chars().take_while(|c| is_name(*c)).collect();
    (!name.is_empty() && !name.starts_with('-')).then_some(name)
}

pub fn commands_in(script: &str) -> Vec<String> {
    script
        .split(['\n', ';', '|', '&', '(', '`'])
        .filter_map(|part| {
            let mut words = part.split_whitespace();
            let program = words.next()?;
            if program != "kf" && !program.ends_with("/kf") {
                return None;
            }
            let name = leading_name(words.next())?;
            let pair = leading_name(words.next()).map(|sub| format!("{name} {sub}"));
            Some([Some(name), pair])
        })
        .flatten()
        .flatten()
        .collect()
}

fn add_line(line: &str, counts: &mut HashMap<String, u64>) {
    if !line.contains("\"tool_use\"") {
        return;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    let Some(items) = value["message"]["content"].as_array() else {
        return;
    };
    for item in items {
        if item["type"] != "tool_use" || item["name"] != "Bash" {
            continue;
        }
        *counts.entry(EVERY_SHELL_CALL.to_string()).or_default() += 1;
        for name in commands_in(item["input"]["command"].as_str().unwrap_or_default()) {
            *counts.entry(name).or_default() += 1;
        }
    }
}

pub fn count(dir: &Path) -> HashMap<String, u64> {
    let mut counts = HashMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                let Ok(file) = std::fs::File::open(&path) else {
                    continue;
                };
                for line in BufReader::new(file).lines().map_while(Result::ok) {
                    add_line(&line, &mut counts);
                }
            }
        }
    }
    counts
}
