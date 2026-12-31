use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

pub(crate) fn expand(args: &[String], root: &Path) -> Vec<String> {
    if !args.iter().any(|a| a == "--estimar") {
        return args.to_vec();
    }
    let mut rest = Vec::new();
    let mut slug = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--slug" {
            slug = iter.next().cloned();
        } else if let Some(value) = arg.strip_prefix("--slug=") {
            slug = Some(value.to_string());
        } else {
            rest.push(arg.clone());
        }
    }
    let explicit = rest
        .iter()
        .any(|a| a == "--ficheiro" || a.starts_with("--ficheiro="));
    if explicit && slug.is_none() {
        return rest;
    }
    let journal = match slug {
        Some(slug) => Some(kf_sp::sp_journal::paths(root, &slug).1),
        None => latest_journal(root),
    };
    let touched = if explicit {
        Vec::new()
    } else {
        changed_files()
    };
    for file in journal.into_iter().chain(touched) {
        rest.push(format!("--ficheiro={}", file.display()));
    }
    rest
}

fn latest_journal(root: &Path) -> Option<PathBuf> {
    kf_disco::state_dirs(root)
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".journal.jsonl"))
        .filter_map(|e| {
            let modified: SystemTime = e.metadata().ok()?.modified().ok()?;
            Some((modified, e.path()))
        })
        .max()
        .map(|(_, path)| path)
}

fn git(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn changed_files() -> Vec<PathBuf> {
    let Some(top) = git(&["rev-parse", "--show-toplevel"]) else {
        return Vec::new();
    };
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim_end());
    let names = [
        git(&[
            "-C",
            &top.to_string_lossy(),
            "diff",
            "--name-only",
            "-z",
            "HEAD",
        ]),
        git(&[
            "-C",
            &top.to_string_lossy(),
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
        ]),
    ];
    names
        .into_iter()
        .flatten()
        .flat_map(|bytes| {
            bytes
                .split(|&b| b == 0)
                .filter(|n| !n.is_empty())
                .map(|n| top.join(String::from_utf8_lossy(n).as_ref()))
                .collect::<Vec<_>>()
        })
        .collect()
}
