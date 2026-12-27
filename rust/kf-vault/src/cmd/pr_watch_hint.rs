use serde_json::Value;
use std::path::{Path, PathBuf};

const PR_HOST: &str = "https://github.com/";

fn creates_pr(words: &[&str]) -> bool {
    let gh = words.windows(3).any(|w| w == ["gh", "pr", "create"]);
    let kf = words.windows(2).any(|w| w == ["kf", "pr-corpo"]) && words.contains(&"--criar");
    gh || kf
}

fn created_pr(stdout: &str) -> Option<(String, String)> {
    stdout.split_whitespace().find_map(|word| {
        let mut parts = word.strip_prefix(PR_HOST)?.split('/');
        let (owner, name, kind, number) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        let valid = kind == "pull"
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
            && parts.next().is_none();
        valid.then(|| (format!("{owner}/{name}"), number.to_string()))
    })
}

fn working_dir(words: &[&str], cwd: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    words
        .windows(2)
        .filter(|w| w[0] == "cd")
        .fold(PathBuf::from(cwd), |dir, w| {
            let target = w[1].trim_end_matches(';').trim_matches(['"', '\'']);
            match target.strip_prefix("~/") {
                Some(rest) => Path::new(&home).join(rest),
                None => dir.join(target),
            }
        })
}

fn has_ci(dir: &Path) -> bool {
    let Some(root) = dir.ancestors().find(|a| a.join(".git").exists()) else {
        return false;
    };
    std::fs::read_dir(root.join(".github/workflows")).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x == "yml" || x == "yaml")
        })
    })
}

pub fn hint(raw: &str) -> Option<String> {
    let payload: Value = serde_json::from_str(raw).ok()?;
    let command = payload.get("tool_input")?.get("command")?.as_str()?;
    let words: Vec<&str> = command.split_whitespace().collect();
    if !creates_pr(&words) {
        return None;
    }
    let stdout = payload.get("tool_response")?.get("stdout")?.as_str()?;
    let (repo, number) = created_pr(stdout)?;
    let named = words
        .iter()
        .any(|w| *w == "-R" || *w == "--repo" || w.starts_with("--repo="));
    let cwd = payload.get("cwd").and_then(Value::as_str).unwrap_or("");
    let elsewhere = named && words.contains(&"gh");
    if !elsewhere && !has_ci(&working_dir(&words, cwd)) {
        return None;
    }
    Some(format!(
        "PR #{number} criado: vigia já o CI, sem perguntar, com `kf ci-watch {number} --repo {repo}` em run_in_background"
    ))
}
