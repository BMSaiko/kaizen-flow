use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const REDIRECTED: &str = "KF_WT_REDIRECT";

fn redirected_from_env(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

use crate::sb_worktree::{ensure, find, git, is_vault, main_root, resolve_name, sp_por_slug};

fn canon(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn worktree_of(repo: &Path, slug: &str) -> (Option<PathBuf>, bool) {
    if !is_vault(repo) {
        return (None, false);
    }
    let Ok(main) = main_root(repo) else {
        return (None, false);
    };
    if canon(&main) != canon(repo) {
        return (None, false);
    }
    match resolve_name(repo, slug).and_then(|n| find(repo, &n)) {
        Ok(found) => (found, true),
        Err(_) => (None, false),
    }
}

pub fn worktree_of_sp(repo: &Path, slug: &str) -> Option<PathBuf> {
    if !is_vault(repo) {
        return None;
    }
    let main = main_root(repo).ok()?;
    let name = resolve_name(&main, slug).ok()?;
    find(&main, &name).ok().flatten()
}

fn carry_file(repo: &Path, wt: &Path, src: &Path) {
    let src = canon(src);
    let Ok(rel) = src.strip_prefix(canon(repo)) else {
        return;
    };
    let rel_str = rel.to_string_lossy().replace('\\', "/");
    let tracked = git(repo, &["ls-files", "--error-unmatch", &rel_str]).is_ok();
    let dst = wt.join(rel);
    if tracked {
        let dirty = git(repo, &["status", "--porcelain", "--", &rel_str])
            .is_ok_and(|s| !s.trim().is_empty());
        if !dirty {
            return;
        }
        let Some(parent) = dst.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let Ok(data) = fs::read(&src) else {
            return;
        };
        let _ = fs::write(&dst, &data);
        return;
    }
    if dst.exists() {
        return;
    }
    if let Some(parent) = dst.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let Ok(data) = fs::read(&src) else {
        return;
    };
    if fs::write(&dst, &data).is_err() {
        return;
    }
    if fs::read(&dst).ok().as_deref() == Some(data.as_slice()) {
        let _ = fs::remove_file(&src);
    }
}

fn has_parent(path: &Path, slug: &str) -> bool {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut parts = text.splitn(3, "---");
    parts.next();
    parts.next().is_some_and(|front| {
        front
            .lines()
            .any(|l| l.strip_prefix("parent:").is_some_and(|v| v.trim() == slug))
    })
}

fn carry_uncommitted(repo: &Path, wt: &Path, slug: &str) {
    let Some((_, path)) = sp_por_slug(repo, slug) else {
        return;
    };
    let children: Vec<PathBuf> = path
        .parent()
        .and_then(|d| fs::read_dir(d).ok())
        .map(|it| {
            it.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "md") && *p != path)
                .filter(|p| has_parent(p, slug))
                .collect()
        })
        .unwrap_or_default();
    carry_file(repo, wt, &path);
    for child in children {
        carry_file(repo, wt, &child);
    }
}

fn declares_repo(wt: &Path, slug: &str) -> bool {
    let Some((_, path)) = sp_por_slug(wt, slug) else {
        return false;
    };
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut parts = text.splitn(3, "---");
    parts.next();
    let Some(front) = parts.next() else {
        return false;
    };
    parts.next().is_some()
        && front.lines().any(|l| {
            l.strip_prefix("repo:")
                .map(|v| {
                    v.trim_start()
                        .chars()
                        .next()
                        .is_some_and(|c| !c.is_whitespace())
                })
                .unwrap_or(false)
        })
}

pub fn redirect(root: &Path, slug: &str, program: &Path, args: &[String]) -> Option<i32> {
    let already = redirected_from_env(std::env::var_os(REDIRECTED).as_deref());
    redirect_in(root, slug, program, args, already)
}

fn redirect_in(
    root: &Path,
    slug: &str,
    program: &Path,
    args: &[String],
    already: bool,
) -> Option<i32> {
    if already {
        return None;
    }
    let (mut wt, main) = worktree_of(root, slug);
    if wt.is_none() && main && sp_por_slug(root, slug).is_some() {
        match ensure(root, slug) {
            Ok(p) => wt = Some(p),
            Err(e) => {
                eprintln!("error: could not create the worktree of '{slug}': {}", e.0);
                return Some(2);
            }
        }
    }
    let wt = wt?;
    if !wt.is_dir() {
        return None;
    }
    if main {
        carry_uncommitted(root, &wt, slug);
    }
    let mut cmd = Command::new(program);
    cmd.args(args).env("KF_ROOT", &wt).env(REDIRECTED, "1");
    if !declares_repo(&wt, slug) {
        cmd.current_dir(&wt);
    }
    let status = cmd.status().ok()?;
    Some(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sb_worktree::name_of;
    use std::os::unix::fs::PermissionsExt;

    fn sh(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn write(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn sp_text(repo_line: &str) -> String {
        format!("---\nslug: s\nstatus: Doing\n{repo_line}---\nbody\n")
    }

    fn vault(base: &Path, sp_commit: bool, repo_line: &str) -> PathBuf {
        let root = base.join("main");
        fs::create_dir_all(&root).unwrap();
        sh(&root, &["init", "-q", "-b", "master"]);
        write(&root.join("scripts/sb-agent.py"), "");
        write(&root.join("seed.txt"), "x");
        let sp = root.join("knowledge/projects/p/sp/Doing/s.md");
        if sp_commit {
            write(&sp, &sp_text(repo_line));
        }
        sh(&root, &["add", "-A"]);
        sh(&root, &["commit", "-qm", "seed"]);
        if !sp_commit {
            write(&sp, &sp_text(repo_line));
        }
        root
    }

    fn fake_program(base: &Path) -> PathBuf {
        let p = base.join("fake.sh");
        fs::write(
            &p,
            "#!/bin/sh\n[ -n \"$KF_PROBE\" ] && exit 0\npwd > \"$(dirname \"$0\")/out.txt\"\necho \"$KF_ROOT\" >> \"$(dirname \"$0\")/out.txt\"\necho \"$KF_WT_REDIRECT\" >> \"$(dirname \"$0\")/out.txt\"\nexit 7\n",
        )
        .unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        kf_test::wait_until_executable(&p);
        p
    }

    #[test]
    fn without_agent_script_there_is_no_redirect() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(redirect(t.path(), "s", Path::new("/bin/true"), &[]), None);
        assert_eq!(worktree_of_sp(t.path(), "s"), None);
    }

    #[test]
    fn unknown_sp_without_worktree_returns_none() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "");
        assert_eq!(redirect(&root, "other", Path::new("/bin/true"), &[]), None);
    }

    #[test]
    fn worktree_owned_by_another_slug_is_not_reused() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "");
        let name = name_of("s").unwrap();
        let other = t.path().join("other-wt");
        sh(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                other.to_str().unwrap(),
                "-b",
                &format!("agent/{name}"),
            ],
        );
        sh(
            &root,
            &["config", &format!("sbwt.{name}.slug"), "another-slug"],
        );
        assert_eq!(worktree_of_sp(&root, "s"), None);
        assert_eq!(worktree_of(&root, "s").0, None);
    }

    #[test]
    fn runs_in_the_worktree_with_its_cwd_and_returns_the_rc() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "");
        let program = fake_program(t.path());
        let out = t.path().join("out.txt");
        let rc = redirect_in(&root, "s", &program, &[], false);
        assert_eq!(rc, Some(7));
        let wt = worktree_of_sp(&root, "s").unwrap();
        let lines: Vec<String> = fs::read_to_string(&out)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(canon(Path::new(&lines[0])), canon(&wt));
        assert_eq!(canon(Path::new(&lines[1])), canon(&wt));
        assert_eq!(redirect(&wt, "s", &program, &[]), None);
    }

    #[test]
    fn only_a_non_empty_flag_counts_as_redirected() {
        assert!(!redirected_from_env(None));
        assert!(!redirected_from_env(Some(OsStr::new(""))));
        assert!(redirected_from_env(Some(OsStr::new("1"))));
    }

    #[test]
    fn the_child_is_told_it_was_redirected_and_does_not_redirect_again() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "repo: other\n");
        let program = fake_program(t.path());
        let out = t.path().join("out.txt");
        assert_eq!(redirect_in(&root, "s", &program, &[], false), Some(7));
        let lines: Vec<String> = fs::read_to_string(&out)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        assert_eq!(lines[2], "1");
        fs::remove_file(&out).unwrap();
        assert_eq!(redirect_in(&root, "s", &program, &[], true), None);
        assert!(!out.exists());
    }

    #[test]
    fn declared_repo_keeps_the_callers_cwd() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "repo: other\n");
        let program = fake_program(t.path());
        let out = t.path().join("out.txt");
        let here = canon(&std::env::current_dir().unwrap());
        assert_eq!(redirect_in(&root, "s", &program, &[], false), Some(7));
        let first = fs::read_to_string(&out).unwrap();
        assert_eq!(canon(Path::new(first.lines().next().unwrap())), here);
    }

    #[test]
    fn uncommitted_sp_moves_to_the_worktree() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), false, "");
        let program = fake_program(t.path());
        assert_eq!(redirect_in(&root, "s", &program, &[], false), Some(7));
        let wt = worktree_of_sp(&root, "s").unwrap();
        assert!(wt.join("knowledge/projects/p/sp/Doing/s.md").is_file());
        assert!(!root.join("knowledge/projects/p/sp/Doing/s.md").exists());
    }

    #[test]
    fn tracked_dirty_sp_in_main_is_copied_to_the_worktree() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "");
        let sp = root.join("knowledge/projects/p/sp/Doing/s.md");
        write(&sp, "---\nslug: s\nstatus: Doing\n---\nbody v2\n");
        let program = fake_program(t.path());
        assert_eq!(redirect_in(&root, "s", &program, &[], false), Some(7));
        let wt = worktree_of_sp(&root, "s").unwrap();
        let carried = fs::read_to_string(wt.join("knowledge/projects/p/sp/Doing/s.md")).unwrap();
        assert!(carried.contains("body v2"));
        assert!(sp.is_file());
    }

    #[test]
    fn uncommitted_children_of_the_program_move_with_the_parent() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), false, "");
        let dir = root.join("knowledge/projects/p/sp/Doing");
        write(
            &dir.join("kid.md"),
            "---\nslug: kid\nparent: s\n---\nbody\n",
        );
        write(
            &dir.join("other.md"),
            "---\nslug: other\nparent: x\n---\nbody\n",
        );
        let program = fake_program(t.path());
        assert_eq!(redirect_in(&root, "s", &program, &[], false), Some(7));
        let wt = worktree_of_sp(&root, "s").unwrap();
        let wt_dir = wt.join("knowledge/projects/p/sp/Doing");
        assert!(wt_dir.join("kid.md").is_file());
        assert!(!dir.join("kid.md").exists());
        assert!(!wt_dir.join("other.md").exists());
        assert!(dir.join("other.md").is_file());
    }

    #[test]
    fn ensure_failure_returns_2_without_running() {
        let t = tempfile::tempdir().unwrap();
        let root = vault(t.path(), true, "");
        fs::create_dir_all(t.path().join("code-wt/sb-s")).unwrap();
        assert_eq!(
            redirect_in(&root, "s", Path::new("/bin/true"), &[], false),
            Some(2)
        );
    }
}
