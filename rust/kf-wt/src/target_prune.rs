use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const TARGET_DIRS: &[&str] = &["rust/target", "target"];
const MANIFEST: &str = "Cargo.toml";
const DAY: u64 = 86_400;
const SIDE_TARGETS: &[&str] = &["llvm-cov-target", "kani"];

pub struct Report {
    pub lines: Vec<String>,
    pub freed: u64,
}

fn git_stdout(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn worktree_paths(repo: &Path) -> Vec<PathBuf> {
    git_stdout(repo, &["worktree", "list", "--porcelain"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .map(PathBuf::from)
        .collect()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

fn git_dir(worktree: &Path) -> Option<PathBuf> {
    let dot = worktree.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let rel = text.trim().strip_prefix("gitdir:")?.trim();
    Some(PathBuf::from(rel))
}

fn last_activity(worktree: &Path, target: &Path) -> SystemTime {
    let mut candidates: Vec<PathBuf> = vec![
        target.join("debug"),
        target.join("release"),
        target.join("debug").join(".fingerprint"),
    ];
    if let Some(gd) = git_dir(worktree) {
        candidates.push(gd.join("index"));
        candidates.push(gd.join("HEAD"));
    }
    candidates
        .iter()
        .filter_map(|p| modified(p))
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

#[cfg(target_os = "linux")]
fn in_use(worktree: &Path) -> bool {
    let Ok(procs) = std::fs::read_dir("/proc") else {
        return false;
    };
    procs.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            && std::fs::read_link(e.path().join("cwd"))
                .map(|cwd| cwd.starts_with(worktree))
                .unwrap_or(false)
    })
}

#[cfg(not(target_os = "linux"))]
fn in_use(_worktree: &Path) -> bool {
    false
}

fn older_than(path: &Path, limit: Duration) -> bool {
    modified(path)
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .is_some_and(|age| age > limit)
}

fn stale_children(dir: &Path, limit: Duration) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| older_than(p, limit))
                .collect()
        })
        .unwrap_or_default()
}

fn remove(path: &Path, apply: bool) -> u64 {
    let size = dir_size(path);
    if apply {
        let result = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        if result.is_err() {
            return 0;
        }
    }
    size
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

fn prune_active(target: &Path, limit: Duration, apply: bool) -> u64 {
    let mut freed = 0;
    let debug = target.join("debug");
    let mut victims = stale_children(&debug.join("incremental"), limit);
    for crate_dir in std::fs::read_dir(debug.join("build"))
        .map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default()
    {
        victims.extend(stale_children(&crate_dir, limit));
    }
    for side in SIDE_TARGETS {
        let p = target.join(side);
        if older_than(&p, limit) {
            victims.push(p);
        }
    }
    for v in victims {
        freed += remove(&v, apply);
    }
    freed
}

fn cargo_targets(worktree: &Path) -> Vec<PathBuf> {
    TARGET_DIRS
        .iter()
        .map(|d| worktree.join(d))
        .filter(|t| t.is_dir() && t.parent().is_some_and(|p| p.join(MANIFEST).is_file()))
        .collect()
}

pub fn prune_all(root: &Path, days: u64, apply: bool) -> Report {
    let mut repos: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.join(".git").is_dir())
                .collect()
        })
        .unwrap_or_default();
    repos.sort();
    let mut lines = Vec::new();
    let mut freed = 0;
    for repo in repos {
        let mut report = prune(&repo, days, apply);
        report.lines.pop();
        lines.extend(report.lines);
        freed += report.freed;
    }
    lines.push(format!(
        "{}: {}",
        if apply { "freed" } else { "reclaimable" },
        gib(freed)
    ));
    Report { lines, freed }
}

pub fn prune(repo: &Path, days: u64, apply: bool) -> Report {
    let limit = Duration::from_secs(days * DAY);
    let main = git_stdout(repo, &["rev-parse", "--show-toplevel"])
        .map(|s| PathBuf::from(s.trim()))
        .unwrap_or_else(|| repo.to_path_buf());
    let verb = if apply { "removed" } else { "would remove" };
    let mut report = Report {
        lines: Vec::new(),
        freed: 0,
    };
    for wt in worktree_paths(repo) {
        for target in cargo_targets(&wt) {
            let name = wt
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let idle = last_activity(&wt, &target);
            let stale = SystemTime::now()
                .duration_since(idle)
                .map(|d| d > limit)
                .unwrap_or(false);
            let is_main = wt == main || !wt.to_string_lossy().contains("-wt");
            let (freed, what) = if stale && !is_main && !in_use(&wt) {
                (remove(&target, apply), "target")
            } else if stale || is_main {
                (prune_active(&target, limit, apply), "stale artifacts")
            } else {
                (0, "")
            };
            if freed > 0 {
                report
                    .lines
                    .push(format!("{name}: {verb} {what} {}", gib(freed)));
                report.freed += freed;
            }
        }
    }
    report.lines.push(format!(
        "{}: {}",
        if apply { "freed" } else { "reclaimable" },
        gib(report.freed)
    ));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn age(path: &Path, days: u64) {
        let when = SystemTime::now() - Duration::from_secs(days * DAY);
        let f = fs::File::open(path).unwrap();
        f.set_modified(when).unwrap();
    }

    fn init_repo(dir: &Path) {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap();
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "i",
            ])
            .status()
            .unwrap();
    }

    #[test]
    fn stale_worktree_target_is_removed_only_on_apply() {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        fs::create_dir_all(&main).unwrap();
        init_repo(&main);
        let wt = tmp.path().join("main-wt").join("old");
        fs::create_dir_all(wt.parent().unwrap()).unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&main)
            .args(["worktree", "add", "-q", "-b", "agent/old"])
            .arg(&wt)
            .status()
            .unwrap();
        let target = wt.join("rust/target");
        fs::create_dir_all(target.join("debug")).unwrap();
        fs::write(wt.join("rust").join(MANIFEST), "").unwrap();
        fs::write(target.join("debug").join("blob"), vec![0u8; 4096]).unwrap();
        let gd = git_dir(&wt).unwrap();
        for p in [target.join("debug"), gd.join("index"), gd.join("HEAD")] {
            if p.exists() {
                age(&p, 10);
            }
        }
        let dry = prune(&main, 3, false);
        assert!(target.exists());
        assert!(dry.freed >= 4096);
        let done = prune(&main, 3, true);
        assert!(!target.exists());
        assert!(done.freed >= 4096);
    }

    #[test]
    fn fresh_worktree_target_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        fs::create_dir_all(&main).unwrap();
        init_repo(&main);
        let wt = tmp.path().join("main-wt").join("new");
        fs::create_dir_all(wt.parent().unwrap()).unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&main)
            .args(["worktree", "add", "-q", "-b", "agent/new"])
            .arg(&wt)
            .status()
            .unwrap();
        let target = wt.join("rust/target");
        fs::create_dir_all(target.join("debug")).unwrap();
        fs::write(wt.join("rust").join(MANIFEST), "").unwrap();
        fs::write(target.join("debug").join("blob"), vec![0u8; 4096]).unwrap();
        let done = prune(&main, 3, true);
        assert!(target.exists());
        assert_eq!(done.freed, 0);
    }

    #[test]
    fn all_repos_prunes_root_targets_that_have_a_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        for (name, manifest) in [("cargo", true), ("data", false)] {
            let repo = tmp.path().join(name);
            let debug = repo.join("target/debug/incremental/unit");
            fs::create_dir_all(&debug).unwrap();
            fs::write(debug.join("blob"), vec![0u8; 4096]).unwrap();
            if manifest {
                fs::write(repo.join(MANIFEST), "").unwrap();
            }
            init_repo(&repo);
            age(&debug, 10);
        }
        let done = prune_all(tmp.path(), 3, true);
        assert!(!tmp
            .path()
            .join("cargo/target/debug/incremental/unit")
            .exists());
        assert!(tmp
            .path()
            .join("data/target/debug/incremental/unit")
            .exists());
        assert!(done.freed >= 4096);
    }
}
