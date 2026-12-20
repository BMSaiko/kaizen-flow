use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const PREFIX: &str = "kf-";
const DAY: u64 = 86_400;

pub struct Report {
    pub lines: Vec<String>,
    pub removed: usize,
}

fn age_exceeds(path: &Path, limit: Duration) -> bool {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .is_some_and(|age| age > limit)
}

fn candidates(dir: &Path, limit: Duration) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(PREFIX))
                .map(|e| e.path())
                .filter(|p| age_exceeds(p, limit))
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn remove(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

pub fn prune(dir: &Path, days: u64, apply: bool) -> Report {
    let limit = Duration::from_secs(days.saturating_mul(DAY));
    let found = candidates(dir, limit);
    let mut lines = Vec::new();
    let mut removed = 0;
    for path in &found {
        if !apply {
            lines.push(format!("would remove {}", path.display()));
            continue;
        }
        match remove(path) {
            Ok(()) => removed += 1,
            Err(e) => lines.push(format!("failed {}: {e}", path.display())),
        }
    }
    let verb = if apply { "removed" } else { "would remove" };
    let count = if apply { removed } else { found.len() };
    lines.push(format!(
        "{verb} {count} entries older than {days} d in {}",
        dir.display()
    ));
    Report { lines, removed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    fn age(path: &Path, secs: u64) {
        let when = SystemTime::now() - Duration::from_secs(secs);
        let f = File::open(path).unwrap();
        f.set_modified(when).unwrap();
    }

    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let old_dir = t.path().join("kf-cg-old");
        fs::create_dir_all(old_dir.join("nested")).unwrap();
        fs::write(old_dir.join("nested/a"), "x").unwrap();
        age(&old_dir, 2 * DAY);
        let old_file = t.path().join("kf-old.txt");
        fs::write(&old_file, "x").unwrap();
        age(&old_file, 3 * DAY);
        fs::create_dir_all(t.path().join("kf-new")).unwrap();
        let foreign = t.path().join("other-old");
        fs::create_dir_all(&foreign).unwrap();
        age(&foreign, 9 * DAY);
        t
    }

    #[test]
    fn dry_run_removes_nothing() {
        let t = fixture();
        let r = prune(t.path(), 1, false);
        assert_eq!(r.removed, 0);
        assert!(t.path().join("kf-cg-old").exists());
        assert!(r.lines.last().unwrap().starts_with("would remove 2 "));
    }

    #[test]
    fn apply_removes_only_old_kf_entries() {
        let t = fixture();
        let r = prune(t.path(), 1, true);
        assert_eq!(r.removed, 2);
        assert!(!t.path().join("kf-cg-old").exists());
        assert!(!t.path().join("kf-old.txt").exists());
        assert!(t.path().join("kf-new").exists());
        assert!(t.path().join("other-old").exists());
    }

    #[test]
    fn symlink_is_unlinked_not_followed() {
        let t = fixture();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("keep"), "x").unwrap();
        let link = t.path().join("kf-link");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        let r = prune(t.path(), 0, true);
        assert!(r.removed >= 1);
        assert!(!link.exists());
        assert!(outside.path().join("keep").exists());
    }

    #[test]
    fn missing_dir_is_noop() {
        let r = prune(Path::new("/nonexistent-kf-dir"), 1, true);
        assert_eq!(r.removed, 0);
    }
}
