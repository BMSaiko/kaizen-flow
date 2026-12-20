use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const TTL_SECONDS: f64 = 900.0;

#[derive(Debug, PartialEq)]
pub enum Status {
    None,
    Recent(String),
    Expired(String),
    Unreadable(String),
    Future(String),
}

pub(crate) fn marker_path(loops_dir: &Path, skill: &str) -> PathBuf {
    loops_dir.join(format!("{skill}.handoff"))
}

pub fn write(loops_dir: &Path, skill: &str, file: &str, now: f64) -> io::Result<()> {
    fs::create_dir_all(loops_dir)?;
    let body = serde_json::json!({ "ts": now, "file": file });
    let target = marker_path(loops_dir, skill);
    let tmp = loops_dir.join(format!(".{skill}.handoff.{}.tmp", std::process::id()));
    fs::write(&tmp, body.to_string())?;
    fs::rename(&tmp, &target).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn read(path: &Path) -> Option<(f64, String)> {
    let value: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let ts = value.get("ts")?.as_f64()?;
    let file = value.get("file")?.as_str()?.to_string();
    Some((ts, file))
}

pub fn status(loops_dir: &Path, skill: &str, now: f64) -> Status {
    let path = marker_path(loops_dir, skill);
    if !path.exists() {
        return Status::None;
    }
    match read(&path) {
        None => Status::Unreadable(path.display().to_string()),
        Some((ts, file)) if ts - now > TTL_SECONDS => Status::Future(file),
        Some((ts, file)) if now - ts <= TTL_SECONDS => Status::Recent(file),
        Some((_, file)) => Status::Expired(file),
    }
}

pub fn clear(loops_dir: &Path, skill: &str) {
    let _ = fs::remove_file(marker_path(loops_dir, skill));
}

pub fn clear_file(loops_dir: &Path, file: &str) {
    let Ok(entries) = fs::read_dir(loops_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("handoff") {
            continue;
        }
        if read(&path).is_some_and(|(_, f)| f == file) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn missing_marker_is_none() {
        assert_eq!(status(dir().path(), "sp-loop", 1.0), Status::None);
    }

    #[test]
    fn recent_then_expired() {
        let d = dir();
        write(d.path(), "sp-loop", "/h/a.md", 100.0).unwrap();
        assert_eq!(
            status(d.path(), "sp-loop", 100.0 + TTL_SECONDS),
            Status::Recent("/h/a.md".into())
        );
        assert_eq!(
            status(d.path(), "sp-loop", 101.0 + TTL_SECONDS),
            Status::Expired("/h/a.md".into())
        );
    }

    #[test]
    fn corrupt_marker_is_unreadable() {
        let d = dir();
        fs::write(marker_path(d.path(), "sp-loop"), "not json").unwrap();
        assert!(matches!(
            status(d.path(), "sp-loop", 1.0),
            Status::Unreadable(_)
        ));
    }

    #[test]
    fn marker_from_the_future_is_flagged() {
        let d = dir();
        write(d.path(), "sp-loop", "/h/a.md", 100_000.0).unwrap();
        assert_eq!(
            status(d.path(), "sp-loop", 1.0),
            Status::Future("/h/a.md".into())
        );
    }

    #[test]
    fn clear_removes_marker() {
        let d = dir();
        write(d.path(), "sp-loop", "/h/a.md", 1.0).unwrap();
        clear(d.path(), "sp-loop");
        assert_eq!(status(d.path(), "sp-loop", 1.0), Status::None);
        clear(d.path(), "sp-loop");
    }

    #[test]
    fn clear_file_removes_only_matching_markers() {
        let d = dir();
        write(d.path(), "sp-loop", "/h/a.md", 1.0).unwrap();
        write(d.path(), "ronda", "/h/b.md", 1.0).unwrap();
        clear_file(d.path(), "/h/a.md");
        assert_eq!(status(d.path(), "sp-loop", 1.0), Status::None);
        assert_eq!(
            status(d.path(), "ronda", 1.0),
            Status::Recent("/h/b.md".into())
        );
    }

    #[test]
    fn markers_are_not_loop_states() {
        let d = dir();
        write(d.path(), "sp-loop", "/h/a.md", 1.0).unwrap();
        let json_files = fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .count();
        assert_eq!(json_files, 0);
    }
}
