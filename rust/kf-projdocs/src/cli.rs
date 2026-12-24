use crate::index::{is_secret, read};
use crate::profile::extract;
use crate::route::{select, Pick, Query, DEFAULT_BUDGET};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const USAGE_FOR: &str =
    "usage: kf docs-for [--repo R] (--task T | --sp S | --paths a,b) [--budget-bytes N] [--inline] [--json]\n";
pub const USAGE_PROFILE: &str = "usage: kf docs-profile [--repo R] [--json]\n";
const HINT: &str = "kf docs-init";

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn fail(usage: &str, name: &str, msg: &str) -> (String, String, i32) {
    (String::new(), format!("kf {name}: {msg}\n{usage}"), 2)
}

fn repo(args: &[String]) -> PathBuf {
    PathBuf::from(option(args, "--repo").unwrap_or("."))
}

fn sp_text(root: &Path, sp: &str) -> String {
    let direct = Path::new(sp);
    let text = if is_secret(sp) {
        String::new()
    } else {
        std::fs::read_to_string(direct)
            .or_else(|_| std::fs::read_to_string(root.join(sp)))
            .unwrap_or_default()
    };
    let slug = direct.file_stem().and_then(|s| s.to_str()).unwrap_or(sp);
    let objective = text
        .lines()
        .skip_while(|l| !l.starts_with("## 3."))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .collect::<Vec<_>>()
        .join(" ");
    let seams = text
        .lines()
        .skip_while(|l| !l.starts_with("## 6."))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .collect::<Vec<_>>()
        .join(" ");
    format!("{slug} {objective} {seams}")
}

pub fn run_for(args: &[String]) -> (String, String, i32) {
    let root = repo(args);
    if !root.is_dir() {
        return fail(
            USAGE_FOR,
            "docs-for",
            &format!("not a directory: {}", root.display()),
        );
    }
    let budget = match option(args, "--budget-bytes") {
        None => DEFAULT_BUDGET,
        Some(v) => match v.parse::<usize>() {
            Ok(n) => n,
            Err(_) => {
                return fail(
                    USAGE_FOR,
                    "docs-for",
                    &format!("invalid --budget-bytes {v:?}"),
                )
            }
        },
    };
    let mut query = Query::default();
    if let Some(t) = option(args, "--task") {
        query.task.push_str(t);
    }
    if let Some(s) = option(args, "--sp") {
        query.task.push(' ');
        query.task.push_str(&sp_text(&root, s));
    }
    if let Some(p) = option(args, "--paths") {
        query.paths = p
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
    }
    if query.task.trim().is_empty() && query.paths.is_empty() {
        return fail(USAGE_FOR, "docs-for", "give --task, --sp or --paths");
    }
    let picks: Vec<Pick> = select(&root, &query, budget);
    let empty = picks.is_empty();
    if args.iter().any(|a| a == "--json") {
        let mut v = json!({"v": 1, "docs": picks});
        if empty {
            v["hint"] = json!(HINT);
        }
        return (format!("{v}\n"), String::new(), 0);
    }
    if empty {
        return (format!("hint: {HINT}\n"), String::new(), 0);
    }
    let inline = args.iter().any(|a| a == "--inline");
    let out = picks
        .iter()
        .map(|p| {
            let head = format!(
                "{}\t{}-{}\t{}\t{}\n",
                p.path, p.lines[0], p.lines[1], p.bytes, p.why
            );
            if !inline {
                return head;
            }
            let body = strip_read_order(&read(&root, &p.path).unwrap_or_default());
            let slice: Vec<&str> = body
                .lines()
                .skip(p.lines[0].saturating_sub(1))
                .take(p.lines[1].saturating_sub(p.lines[0].saturating_sub(1)))
                .collect();
            let mut text = slice.join("\n");
            if p.why != "always" && text.len() > INLINE_CAP {
                let mut cut = INLINE_CAP;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                text.truncate(cut);
                text.push_str(&format!(
                    "\n[cut at {INLINE_CAP} bytes; read lines {}-{} of {} only if needed]",
                    p.lines[0], p.lines[1], p.path
                ));
            }
            format!("{head}{text}\n\n")
        })
        .collect();
    let mut out: String = out;
    if inline {
        out.insert_str(0, INLINE_HEADER);
        if wants_sp(&query.task) {
            out.push_str(SP_HEADER);
            out.push_str(SP_SKELETON);
        }
        let files = likely_files(&root, &query.task);
        if !files.is_empty() {
            out.push_str("Likely files (keyword hits in the code):\n");
            for (f, n) in files {
                out.push_str(&format!("{f}\t{n}\n"));
            }
        }
    }
    (out, String::new(), 0)
}

const INLINE_CAP: usize = 1500;
const INLINE_HEADER: &str = "This brief is complete for the task: edit now; read a file only if it is listed under likely files or named by an error.\n\n";
const SP_HEADER: &str = "\nSuper Prompt format (kf sp-validate rejects anything else): keep the frontmatter, all 8 numbered sections non-empty and a non-empty `## Decisões`; replace every <placeholder>; `gates` lists runnable commands.\n";
const SP_SKELETON: &str = include_str!("templates/sp-skeleton.md");

fn wants_sp(task: &str) -> bool {
    let t = task.to_lowercase();
    t.contains("super prompt") || t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "sp")
}

fn strip_read_order(text: &str) -> String {
    let mut skip = false;
    let mut out: Vec<&str> = Vec::new();
    for l in text.lines() {
        if l.starts_with('#') {
            skip = l.to_lowercase().contains("read order");
        }
        if !skip {
            out.push(l);
        }
    }
    out.join("\n")
}

const STOP: [&str; 14] = [
    "should", "which", "there", "their", "write", "about", "using", "every", "those", "these",
    "other", "with", "that", "from",
];

fn keywords(task: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in task.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')) {
        let w = w.to_lowercase();
        if w.len() >= 6 && !STOP.contains(&w.as_str()) && !out.contains(&w) {
            out.push(w);
        }
    }
    out.truncate(6);
    out
}

fn likely_files(root: &std::path::Path, task: &str) -> Vec<(String, usize)> {
    let mut score: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for kw in keywords(task) {
        let Ok(o) = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["grep", "-l", "-i", "-F", "-e", &kw])
            .output()
        else {
            continue;
        };
        let weight = if kw.contains('-') || kw.contains('_') {
            5
        } else {
            1
        };
        let files: Vec<String> = String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|f| {
                !f.starts_with("docs/")
                    && !f.starts_with('.')
                    && !f.ends_with(".md")
                    && !f.ends_with(".lock")
                    && !f.ends_with(".json")
            })
            .map(str::to_string)
            .collect();
        if files.is_empty() || files.len() > 80 {
            continue;
        }
        for f in &files {
            *score.entry(f.clone()).or_insert(0) += weight * 1000 / files.len();
        }
    }
    let mut v: Vec<(String, usize)> = score.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(5);
    v
}

pub fn run_profile(args: &[String]) -> (String, String, i32) {
    let root = repo(args);
    if !root.is_dir() {
        return fail(
            USAGE_PROFILE,
            "docs-profile",
            &format!("not a directory: {}", root.display()),
        );
    }
    let has_docs = read(&root, "AGENTS.md").is_some() || root.join("docs").is_dir();
    let p = extract(&root);
    if args.iter().any(|a| a == "--json") {
        let mut v = json!({
            "v": 1,
            "gates": p.gates,
            "rules": p.rules,
            "out_of_scope": p.out_of_scope,
            "perfil": p.perfil,
            "restricoes": p.restricoes,
        });
        if !has_docs {
            v["hint"] = json!(HINT);
        }
        return (format!("{v}\n"), String::new(), 0);
    }
    let mut out = format!("perfil\t{}\n", p.perfil);
    for (k, list) in [
        ("gate", &p.gates),
        ("rule", &p.rules),
        ("out_of_scope", &p.out_of_scope),
        ("restricao", &p.restricoes),
    ] {
        for item in list {
            out.push_str(&format!("{k}\t{item}\n"));
        }
    }
    if !has_docs {
        out.push_str(&format!("hint: {HINT}\n"));
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        std::fs::create_dir_all(r.join("docs")).unwrap();
        std::fs::write(r.join("AGENTS.md"), "# A\n## Hard rules\n- Never leak.\n").unwrap();
        std::fs::write(r.join("docs/mvp.md"), "# MVP\n## Out of scope\n- TMS.\n").unwrap();
        std::fs::write(
            r.join("docs/development.md"),
            "## Gates\n```\ncargo test\n```\n",
        )
        .unwrap();
        t
    }

    #[test]
    fn inline_cuts_big_non_pinned_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        let big = "word docs line\n".repeat(400);
        std::fs::write(dir.path().join("docs/big.md"), &big).unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "# A\nrules\n").unwrap();
        let root = dir.path().to_str().unwrap();
        let (o, _, _) = run_for(&a(&["--repo", root, "--task", "docs", "--inline"]));
        assert!(o.len() < big.len());
    }

    #[test]
    fn strip_read_order_drops_only_that_section() {
        let t = "# A\nkeep\n## Read order\n1. docs/x.md\n## Commands\nrun\n";
        let o = strip_read_order(t);
        assert!(o.contains("keep") && o.contains("run") && !o.contains("docs/x.md"));
    }

    #[test]
    fn sp_tasks_get_the_skeleton() {
        assert!(wants_sp("Write a Super Prompt in out/sp.md"));
        assert!(wants_sp("draft an SP for it"));
        assert!(!wants_sp("add a spec flag"));
    }

    #[test]
    fn docs_for_inline_prints_the_listed_lines() {
        let t = repo();
        let root = t.path().to_str().unwrap();
        let (plain, _, _) = run_for(&a(&["--repo", root, "--task", "x"]));
        let (inline, _, rc) = run_for(&a(&["--repo", root, "--task", "x", "--inline"]));
        assert_eq!(rc, 0);
        assert!(inline.len() > plain.len());
        assert!(inline.contains("Never leak."));
        assert!(!plain.contains("Never leak."));
    }

    #[test]
    fn docs_for_inline_lists_likely_files_from_the_task_keywords() {
        let t = repo();
        let r = t.path();
        std::fs::create_dir_all(r.join("src")).unwrap();
        std::fs::write(r.join("src/vessels.rs"), "fn vessels_router() {}\n").unwrap();
        for args in [vec!["init", "-q"], vec!["add", "-A"]] {
            assert!(std::process::Command::new("git")
                .arg("-C")
                .arg(r)
                .args(&args)
                .status()
                .unwrap()
                .success());
        }
        let (out, _, rc) = run_for(&a(&[
            "--repo",
            r.to_str().unwrap(),
            "--task",
            "Add the vessels endpoint",
            "--inline",
        ]));
        assert_eq!(rc, 0);
        assert!(out.contains("Likely files"));
        assert!(out.contains("src/vessels.rs"));
        assert!(!out.split_once("Likely files").unwrap().1.contains("docs/"));
    }

    #[test]
    fn docs_for_json_lists_pinned_docs() {
        let t = repo();
        let (out, _, rc) = run_for(&a(&[
            "--repo",
            t.path().to_str().unwrap(),
            "--task",
            "x",
            "--json",
        ]));
        assert_eq!(rc, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["docs"][0]["path"], "AGENTS.md");
        assert_eq!(v["docs"][0]["lines"][0], 1);
        assert!(v["docs"][0]["bytes"].as_u64().unwrap() > 0);
        assert!(v.get("hint").is_none());
    }

    #[test]
    fn no_docs_gives_empty_list_hint_and_rc_zero() {
        let t = tempfile::tempdir().unwrap();
        let (out, _, rc) = run_for(&a(&[
            "--repo",
            t.path().to_str().unwrap(),
            "--task",
            "x",
            "--json",
        ]));
        assert_eq!(rc, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v["docs"].as_array().unwrap().is_empty());
        assert_eq!(v["hint"], "kf docs-init");
        let (plain, _, _) = run_for(&a(&[
            "--repo",
            t.path().to_str().unwrap(),
            "--paths",
            "src/a.rs",
        ]));
        assert_eq!(plain, "hint: kf docs-init\n");
    }

    #[test]
    fn bad_arguments_are_rc_two() {
        let t = repo();
        let r = t.path().to_str().unwrap();
        assert_eq!(run_for(&a(&["--repo", r])).2, 2);
        assert_eq!(
            run_for(&a(&["--repo", r, "--task", "x", "--budget-bytes", "z"])).2,
            2
        );
        assert_eq!(
            run_for(&a(&["--repo", "/nonexistent-kf-docs-for", "--task", "x"])).2,
            2
        );
        assert_eq!(
            run_profile(&a(&["--repo", "/nonexistent-kf-docs-for"])).2,
            2
        );
    }

    #[test]
    fn sp_slug_and_objective_feed_the_query() {
        let t = repo();
        let sp = t.path().join("my-sp.md");
        std::fs::write(&sp, "## 3. Objective\nFix Development gates\n## 4. x\n").unwrap();
        let (out, _, rc) = run_for(&a(&[
            "--repo",
            t.path().to_str().unwrap(),
            "--sp",
            sp.to_str().unwrap(),
        ]));
        assert_eq!(rc, 0);
        assert!(out.contains("docs/development.md"), "{out}");
    }

    #[test]
    fn profile_json_has_every_field() {
        let t = repo();
        let (out, _, rc) = run_profile(&a(&["--repo", t.path().to_str().unwrap(), "--json"]));
        assert_eq!(rc, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["gates"][0], "cargo test");
        assert_eq!(v["rules"][0], "Never leak.");
        assert_eq!(v["out_of_scope"][0], "TMS.");
        assert_eq!(v["perfil"], "normal");
        assert_eq!(v["restricoes"][0], "Never leak.");
    }

    #[test]
    fn profile_without_docs_hints() {
        let t = tempfile::tempdir().unwrap();
        let (out, _, rc) = run_profile(&a(&["--repo", t.path().to_str().unwrap()]));
        assert_eq!(rc, 0);
        assert!(out.contains("hint: kf docs-init"));
    }

    #[test]
    fn sp_text_never_reads_secret_files() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(".env"), "## 3. Objective\nTOPSECRET\n").unwrap();
        let text = sp_text(t.path(), t.path().join(".env").to_str().unwrap());
        assert!(!text.contains("TOPSECRET"));
        let rel = sp_text(t.path(), ".env");
        assert!(!rel.contains("TOPSECRET"));
    }
}
