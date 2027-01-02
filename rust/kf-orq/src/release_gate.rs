use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::proc;

pub const USAGE: &str = "kf release-gate (link|backup|notes --url BASE) [--repo DIR]";

const DUMP_TIMEOUT: Duration = Duration::from_secs(900);
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

type Output = (String, String, i32);

struct Args<'a> {
    action: &'a str,
    repo: PathBuf,
    url: Option<&'a str>,
}

pub fn run(args: &[String]) -> Output {
    let Some(parsed) = parse(args) else {
        return (String::new(), format!("usage: {USAGE}\n"), 2);
    };
    let result = match parsed.action {
        "link" => link(&parsed.repo),
        "backup" => backup(&parsed.repo),
        "notes" => match parsed.url {
            Some(url) => notes(&parsed.repo, url),
            None => return (String::new(), format!("usage: {USAGE}\n"), 2),
        },
        _ => return (String::new(), format!("usage: {USAGE}\n"), 2),
    };
    match result {
        Ok(message) => (format!("{message}\n"), String::new(), 0),
        Err(message) => (String::new(), format!("release-gate: {message}\n"), 1),
    }
}

fn parse(args: &[String]) -> Option<Args<'_>> {
    let mut action = None;
    let mut repo = PathBuf::from(".");
    let mut url = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--repo" => repo = PathBuf::from(it.next()?),
            "--url" => url = Some(it.next()?.as_str()),
            value if action.is_none() && !value.starts_with('-') => action = Some(value),
            _ => return None,
        }
    }
    Some(Args {
        action: action?,
        repo,
        url,
    })
}

fn link(repo: &Path) -> Result<String, String> {
    let linked = fs::metadata(repo.join("supabase/.temp/project-ref")).is_ok_and(|m| m.len() > 0);
    if linked {
        Ok("supabase project linked".into())
    } else {
        Err(format!(
            "supabase project not linked in {}: run `supabase link --project-ref <ref>` there first",
            repo.display()
        ))
    }
}

fn backup(repo: &Path) -> Result<String, String> {
    link(repo)?;
    let config = kf_config::ler(repo);
    let text = |key: &str| {
        config
            .get("migrationBackup")
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
    };
    let (Some(path), Some(dump)) = (text("path"), text("dump")) else {
        return Err("define `migrationBackup` {path, dump} in kaizen.config.json".into());
    };
    let root = expand_home(repo, path);
    let started = SystemTime::now() - Duration::from_secs(1);
    let cwd = repo.to_string_lossy();
    let done = proc::run(&["sh", "-c", dump], Some(&cwd), DUMP_TIMEOUT)?;
    if done.rc != 0 {
        return Err(format!(
            "backup command failed with rc {}: run `{dump}` to see why",
            done.rc
        ));
    }
    let fresh = kf_guard::commands::newest_backup_mtime(&root).is_some_and(|m| m >= started);
    let empty = empty_files_since(&root, started);
    if !fresh || !empty.is_empty() {
        return Err(format!(
            "backup is empty or missing in {}{}",
            root.display(),
            empty
                .iter()
                .map(|p| format!("\n  empty: {}", p.display()))
                .collect::<String>()
        ));
    }
    Ok(format!("backup verified in {}", root.display()))
}

fn expand_home(repo: &Path, path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => repo.join(path),
    }
}

fn empty_files_since(root: &Path, since: SystemTime) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            found.extend(empty_files_since(&entry.path(), since));
        } else if meta.len() == 0 && meta.modified().is_ok_and(|m| m >= since) {
            found.push(entry.path());
        }
    }
    found
}

fn released_versions(changelog: &str) -> Vec<&str> {
    changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## [")?.split_once(']'))
        .filter(|(version, rest)| {
            version.starts_with(|c: char| c.is_ascii_digit()) && rest.trim_start().starts_with('-')
        })
        .map(|(version, _)| version)
        .collect()
}

fn notes(repo: &Path, url: &str) -> Result<String, String> {
    let changelog = fs::read_to_string(repo.join("CHANGELOG.md"))
        .map_err(|e| format!("cannot read CHANGELOG.md: {e}"))?;
    let versions = released_versions(&changelog);
    if versions.is_empty() {
        return Err("CHANGELOG.md has no released version".into());
    }
    let base = url.trim_end_matches('/');
    let mut missing = Vec::new();
    for version in &versions {
        let page = format!("{base}/novidades/{version}");
        let done = proc::run(
            &[
                "curl",
                "-s",
                "-L",
                "-o",
                "/dev/null",
                "-w",
                "%{http_code}",
                "--max-time",
                "20",
                &page,
            ],
            None,
            HTTP_TIMEOUT,
        )?;
        if done.stdout.trim() != "200" {
            missing.push(format!("{version} (http {})", done.stdout.trim()));
        }
    }
    if missing.is_empty() {
        Ok(format!(
            "{} release notes visible at {base}/novidades",
            versions.len()
        ))
    } else {
        Err(format!(
            "release notes missing at {base}/novidades: {}",
            missing.join(", ")
        ))
    }
}
