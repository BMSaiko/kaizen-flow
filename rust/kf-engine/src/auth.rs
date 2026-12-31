use crate::parse_permitir;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::{Command, Stdio};

pub type Forbidden = fn(&str) -> Option<&'static str>;

fn field<'a>(fm: &'a Map<String, Value>, key: &str) -> &'a str {
    fm.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn current_branch(repo: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub(crate) fn authorizations(
    fm: &Map<String, Value>,
    repo: Option<&Path>,
    branch: Option<&str>,
) -> Map<String, Value> {
    let base = repo
        .map(|r| {
            let cfg = kf_config::ler(r);
            let b = branch.map_or_else(|| current_branch(r), String::from);
            kf_config::method_authorizations(&cfg, &b)
        })
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    ["commit", "push", "pr"]
        .iter()
        .map(|k| {
            let own = field(fm, k);
            let value = if own.is_empty() {
                base.get(*k).and_then(Value::as_str).unwrap_or("pergunta")
            } else {
                own
            };
            ((*k).to_string(), json!(value))
        })
        .collect()
}

pub(crate) fn needs_question(
    fm: &Map<String, Value>,
    action: &str,
    repo: Option<&Path>,
    branch: Option<&str>,
    forbidden: Forbidden,
) -> bool {
    match action {
        "commit" | "push" | "pr" => authorizations(fm, repo, branch)[action] != "auto",
        "merge" => field(fm, "merge") != "auto",
        other => {
            let cmd = other.trim();
            forbidden(cmd).is_some()
                || !parse_permitir(fm.get("permitir").and_then(Value::as_str))
                    .iter()
                    .any(|c| c == cmd)
        }
    }
}

pub fn relocate(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dir = src.parent().unwrap_or(Path::new("."));
    let name = src.file_name().ok_or("src without file name")?;
    let tracked = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["ls-files", "--error-unmatch"])
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if tracked {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .arg("mv")
            .arg(src)
            .arg(dst)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(())
    } else {
        std::fs::rename(src, dst).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fm(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn deny(cmd: &str) -> Option<&'static str> {
        cmd.contains("--force").then_some("--force")
    }

    fn repo_with(method: &str) -> tempdir::Dir {
        let d = tempdir::Dir::new();
        std::fs::write(
            d.path().join("kaizen.config.json"),
            format!("{{\"desenvolvimento\":{{\"metodo\":\"{method}\"}}}}"),
        )
        .unwrap();
        d
    }

    mod tempdir {
        use std::path::{Path, PathBuf};
        pub(crate) struct Dir(PathBuf);
        impl Dir {
            pub(super) fn new() -> Self {
                let p = kf_test::scratch(&format!(
                    "kf-engine-{}-{:?}",
                    std::process::id(),
                    std::thread::current().id()
                ));
                let _ = std::fs::remove_dir_all(&p);
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
            pub(super) fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn sp_overrides_method_and_defaults_to_ask() {
        let r = repo_with("worktree-pr");
        let a = authorizations(
            &fm(json!({"commit": "nunca"})),
            Some(r.path()),
            Some("agent/x"),
        );
        assert_eq!(a["commit"], "nunca");
        assert_eq!(a["push"], "auto");
        assert_eq!(a["pr"], "auto");
        let none = authorizations(&fm(json!({})), None, None);
        assert_eq!(none["commit"], "pergunta");
    }

    #[test]
    fn main_branch_guard_downgrades_auto() {
        let r = repo_with("worktree-pr");
        let a = authorizations(&fm(json!({})), Some(r.path()), Some("main"));
        assert_eq!(a["push"], "pergunta");
    }

    #[test]
    fn needs_question_table() {
        let f = fm(json!({"commit": "auto", "merge": "auto", "permitir": "ls; cargo test"}));
        assert!(!needs_question(&f, "commit", None, None, deny));
        assert!(needs_question(&f, "push", None, None, deny));
        assert!(!needs_question(&f, "merge", None, None, deny));
        assert!(!needs_question(&f, " cargo test ", None, None, deny));
        assert!(needs_question(&f, "rm -rf x", None, None, deny));
        let g = fm(json!({"permitir": "git push --force"}));
        assert!(needs_question(&g, "git push --force", None, None, deny));
    }

    #[test]
    fn relocate_untracked_renames() {
        let d = tempdir::Dir::new();
        let src = d.path().join("a.md");
        std::fs::write(&src, "x").unwrap();
        let dst = d.path().join("sub/b.md");
        relocate(&src, &dst).unwrap();
        assert!(dst.is_file() && !src.exists());
    }

    #[test]
    fn relocate_tracked_uses_git_mv() {
        let d = tempdir::Dir::new();
        let g = |args: &[&str]| {
            assert!(Command::new("git")
                .arg("-C")
                .arg(d.path())
                .args(args)
                .output()
                .unwrap()
                .status
                .success());
        };
        g(&["init", "-q"]);
        let src = d.path().join("a.md");
        std::fs::write(&src, "x").unwrap();
        g(&["add", "a.md"]);
        let dst = d.path().join("sub/b.md");
        relocate(&src, &dst).unwrap();
        let out = Command::new("git")
            .arg("-C")
            .arg(d.path())
            .args(["status", "--short"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("A  sub/b.md"));
    }
}
