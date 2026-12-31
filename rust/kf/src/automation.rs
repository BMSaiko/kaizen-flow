use std::path::{Path, PathBuf};

type Output = (String, String, i32);

const BACKLOG_PROJECT: &str = "improvement-backlog";

fn take_value(args: &[String], flag: &str) -> (Vec<String>, Option<String>) {
    let mut rest = Vec::new();
    let mut value = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == flag {
            value = it.next().cloned();
        } else {
            rest.push(a.clone());
        }
    }
    (rest, value)
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

pub(crate) fn bottlenecks(args: &[String]) -> Output {
    if !args.iter().any(|a| a == "--create-sps") {
        return kf_bottlenecks::run(args);
    }
    let mut query: Vec<String> = args
        .iter()
        .filter(|a| *a != "--create-sps" && *a != "--candidates")
        .cloned()
        .collect();
    query.push("--candidates".to_string());
    let (out, mut err, rc) = kf_bottlenecks::run(&query);
    if rc != 0 {
        return (out, err, rc);
    }
    let Ok(found) = serde_json::from_str::<serde_json::Value>(&out) else {
        return (
            out,
            "kf bottlenecks: unreadable candidates\n".to_string(),
            1,
        );
    };
    let (_, root) = take_value(args, "--sps");
    let mut report = out.clone();
    let mut status = 0;
    for candidate in found["candidates"].as_array().into_iter().flatten() {
        if !candidate["existing"].is_null() {
            continue;
        }
        let cause = candidate["cause"].as_str().unwrap_or_default();
        let note = format!("bottleneck {cause}: {} occurrences", candidate["count"]);
        let mut new = strings(&[
            "--project",
            "kaizen-flow",
            "--slug",
            candidate["slug"].as_str().unwrap_or_default(),
            "--priority",
            "P2",
            "--modo",
            "manual",
            "--gate",
            "cargo test --manifest-path rust/Cargo.toml",
            "--decisao",
            &note,
        ]);
        if let Some(root) = &root {
            new.extend(strings(&["--root", root]));
        }
        let (created, problem, rc) = kf_sp::sp_new::run(&new);
        report.push_str(&created);
        err.push_str(&problem);
        status = status.max(rc);
    }
    (report, err, status)
}

fn open_backlog_sp(root: &Path, gap: &str) -> Option<PathBuf> {
    let marker = format!("{BACKLOG_PROJECT}-{gap}-");
    for project in std::fs::read_dir(root).ok()?.flatten() {
        for state in ["TODO", "Doing"] {
            let Ok(files) = std::fs::read_dir(project.path().join(state)) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                let dated = name
                    .strip_prefix(&marker)
                    .is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()));
                if dated {
                    return Some(file.path());
                }
            }
        }
    }
    None
}

fn with_occurrence(text: &str, line: &str) -> String {
    match text.find("\n## Context\n") {
        Some(at) => {
            let cut = at + "\n## Context\n".len();
            format!("{}\n{line}\n{}", &text[..cut], &text[cut..])
        }
        None => format!("{}\n\n## Context\n\n{line}\n", text.trim_end()),
    }
}

pub(crate) fn sp_reflect(args: &[String]) -> Output {
    let (rest, gap) = take_value(args, "--backlog");
    let Some(gap) = gap else {
        return kf_orq::sp_reflect::run(args);
    };
    let (mut out, mut err, rc) = kf_orq::sp_reflect::run(&rest);
    if rc != 0 {
        return (out, err, rc);
    }
    let (_, sp) = take_value(&rest, "--sp");
    let (_, cause) = take_value(&rest, "--causa");
    let (sp, cause) = (sp.unwrap_or_default(), cause.unwrap_or_default());
    let root = kf_sp::sp_resolve::sp_root();
    let path = match open_backlog_sp(&root, &gap) {
        Some(path) => path,
        None => {
            let new = strings(&[
                "--project",
                BACKLOG_PROJECT,
                "--slug",
                &gap,
                "--priority",
                "P3",
                "--decisao",
                &cause,
                "--root",
                &root.to_string_lossy(),
            ]);
            let (created, problem, rc) = kf_sp::sp_new::run(&new);
            out.push_str(&created);
            err.push_str(&problem);
            match open_backlog_sp(&root, &gap) {
                Some(path) if rc == 0 => path,
                _ => return (out, err, 1),
            }
        }
    };
    let line = format!("- {} {sp}: {cause}", jiff::Zoned::now().date());
    let written = std::fs::read_to_string(&path)
        .and_then(|text| std::fs::write(&path, with_occurrence(&text, &line)));
    match written {
        Ok(()) => out.push_str(&format!("backlog: {}\n", path.display())),
        Err(e) => return (out, format!("{err}kf sp-reflect: {e}\n"), 1),
    }
    (out, err, 0)
}
