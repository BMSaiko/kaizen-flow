use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const CONFIG: &str = "neutrality.json";
const NAMES: &str = r"(?i)claude|anthropic|codex|gemini|openrouter|wezterm|herdr|(^|[^a-z0-9])(opus|sonnet|haiku|fable|pi)([^a-z0-9]|$)";
const LAYOUT: [&str; 2] = [".claude", "CLAUDE.md"];
pub const HELP: &str = "uso: kf neutralidade [--root DIR] [--write-baseline]\n";

#[derive(Default, Deserialize, Serialize)]
pub struct Config {
    pub adapters: Vec<String>,
    #[serde(default)]
    pub baseline: BTreeMap<String, usize>,
}

fn production(text: &str) -> String {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim() != "#[cfg(test)]" {
            out.push(line);
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let close = format!("{}}}", " ".repeat(indent));
        let Some(item) = lines.next() else { break };
        if item.trim_end().ends_with('{') {
            lines.by_ref().find(|l| l.trim_end() == close);
        }
    }
    out.join("\n")
}

fn count(text: &str, names: &Regex) -> usize {
    production(text)
        .lines()
        .filter(|line| {
            let mut line = line.to_string();
            for literal in LAYOUT {
                line = line.replace(literal, "");
            }
            names.is_match(&line)
        })
        .count()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
        {
            out.push(path);
        }
    }
}

pub fn scan(root: &Path, adapters: &[String]) -> Result<BTreeMap<String, usize>, String> {
    let names = Regex::new(NAMES).map_err(|e| e.to_string())?;
    let rust = root.join("rust");
    let crates = std::fs::read_dir(&rust).map_err(|e| format!("{}: {e}", rust.display()))?;
    let mut files = Vec::new();
    for entry in crates.flatten() {
        sources(&entry.path().join("src"), &mut files);
    }
    let mut found = BTreeMap::new();
    for file in files {
        let rel = file
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if adapters.iter().any(|a| rel.starts_with(a.as_str())) {
            continue;
        }
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{rel}: {e}"))?;
        let n = count(&text, &names);
        if n > 0 {
            found.insert(rel, n);
        }
    }
    Ok(found)
}

fn check(root: &Path, write: bool) -> Result<(String, i32), String> {
    let path = root.join(CONFIG);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut config: Config =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let found = scan(root, &config.adapters)?;
    if write {
        config.baseline = found;
        let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        std::fs::write(&path, json + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok((format!("baseline gravada em {CONFIG}\n"), 0));
    }
    let mut out = String::new();
    for (file, n) in &found {
        let allowed = config.baseline.get(file).copied().unwrap_or(0);
        if *n > allowed {
            out.push_str(&format!(
                "{file}: {n} linhas com nome de harness ou modelo (permitidas {allowed})\n"
            ));
        }
    }
    if !out.is_empty() {
        out.push_str(&format!("mover para um adaptador listado em {CONFIG}\n"));
        return Ok((out, 1));
    }
    let debt: usize = found.values().sum();
    Ok((
        format!(
            "neutralidade OK: {debt} linhas antigas em {} ficheiros fora dos adaptadores\n",
            found.len()
        ),
        0,
    ))
}

pub fn run_cli(args: &[String]) -> (String, String, i32) {
    let mut root = PathBuf::from(".");
    let mut write = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--root" => match rest.next() {
                Some(dir) => root = PathBuf::from(dir),
                None => return (String::new(), HELP.into(), 2),
            },
            "--write-baseline" => write = true,
            "--help" | "-h" => return (HELP.into(), String::new(), 0),
            _ => return (String::new(), HELP.into(), 2),
        }
    }
    match check(&root, write) {
        Ok((out, rc)) => (out, String::new(), rc),
        Err(error) => (String::new(), error + "\n", 2),
    }
}
