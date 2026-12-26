use crate::sp_close::{gh_pr_json, ship_blocker};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const USAGE: &str = "usage: kf ship-proof [--root DIR]\nfails when a Done SP of a code repo has no merged PR in its Report\n";

const WORKERS: usize = 8;

fn done_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(root) else {
        return out;
    };
    let mut projects: Vec<PathBuf> = projects.flatten().map(|e| e.path()).collect();
    projects.sort();
    for p in projects {
        let Some(name) = p.file_name().and_then(|n| n.to_str()).map(String::from) else {
            continue;
        };
        let Ok(files) = std::fs::read_dir(p.join("Done")) else {
            continue;
        };
        let mut files: Vec<PathBuf> = files
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.extension().is_some_and(|x| x == "md"))
            .collect();
        files.sort();
        out.extend(files.into_iter().map(|f| (name.clone(), f)));
    }
    out
}

fn check(
    name: &str,
    file: &Path,
    view: &(dyn Fn(&str) -> Result<String, String> + Sync),
) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let b = ship_blocker(&text, name, view)?;
    let slug = file.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
    Some(format!("{name}/{slug}: {b}"))
}

pub fn scan(root: &Path, view: &(dyn Fn(&str) -> Result<String, String> + Sync)) -> Vec<String> {
    let files = done_files(root);
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, String)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..WORKERS.min(files.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((name, file)) = files.get(i) else {
                            return mine;
                        };
                        mine.extend(check(name, file, view).map(|b| (i, b)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    found.sort_by_key(|(i, _)| *i);
    found.into_iter().map(|(_, b)| b).collect()
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut root: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" if i + 1 < args.len() => {
                root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "-h" | "--help" => return (USAGE.into(), String::new(), 0),
            other => {
                return (
                    String::new(),
                    format!("erro: argumento '{other}'\n{USAGE}"),
                    64,
                )
            }
        }
    }
    let root = root.unwrap_or_else(kf_sp::sp_resolve::sp_root);
    let bad = scan(&root, &gh_pr_json);
    if bad.is_empty() {
        ("ship-proof: ok\n".into(), String::new(), 0)
    } else {
        (String::new(), format!("{}\n", bad.join("\n")), 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(root: &Path, project: &str, slug: &str, body: &str) {
        let d = root.join(project).join("Done");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join(format!("{slug}.md")),
            format!("---\nproject: {project}\ndate: 2026-12-20\n---\n# x\n\n{body}"),
        )
        .unwrap();
    }

    #[test]
    fn flags_done_sp_without_merged_pr() {
        let d = std::env::temp_dir().join(format!("kf-ship-proof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        sp(
            &d,
            "kaizen-flow",
            "good",
            "## Report\nhttps://github.com/o/r/pull/1\n",
        );
        sp(&d, "kaizen-flow", "bad", "## Report\nsem pr\n");
        sp(&d, "demo", "other", "## Report\nsem pr\n");
        let view =
            |_: &str| Ok(r#"{"state":"MERGED","mergedAt":"2026-12-20T1:00:00Z"}"#.to_string());
        let bad = scan(&d, &view);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("kaizen-flow/bad:"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn report_keeps_the_project_and_slug_order_whatever_the_reply_times() {
        let d = tempfile::tempdir().unwrap();
        let mut expected = Vec::new();
        for project in ["foodlister", "kaizen-flow"] {
            for i in 0..12 {
                let slug = format!("s{i:02}");
                let url = format!("https://github.com/o/{project}/pull/{}", i + 1);
                sp(d.path(), project, &slug, &format!("## Report\n{url}\n"));
                expected.push(format!("{project}/{slug}"));
            }
        }
        let view = |url: &str| {
            let n: u64 = url.rsplit('/').next().unwrap().parse().unwrap();
            std::thread::sleep(std::time::Duration::from_millis((13 - n) * 3));
            Ok(r#"{"state":"OPEN","mergedAt":null}"#.to_string())
        };
        let found: Vec<String> = scan(d.path(), &view)
            .iter()
            .map(|line| line.split(':').next().unwrap().to_string())
            .collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn missing_root_is_ok() {
        assert!(scan(Path::new("/nonexistent-ship-proof"), &|_| Err("x".into())).is_empty());
    }
}
