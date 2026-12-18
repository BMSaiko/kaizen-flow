use crate::sp_list::{collect, Sp};
use crate::sp_preflight::{branch_of_sp, worktrees};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub(crate) struct Location {
    pub sp: Sp,
    pub origin: String,
}

pub(crate) fn repo_toplevel(root: &Path) -> Option<PathBuf> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then(|| PathBuf::from(s))
}

pub(crate) fn agent_worktree_roots(root: &Path) -> Vec<(PathBuf, String)> {
    let Some(repo) = repo_toplevel(root) else {
        return Vec::new();
    };
    let rel = root.strip_prefix(&repo).unwrap_or(Path::new(""));
    let mut out = Vec::new();
    for wt in worktrees(&repo) {
        if wt.prunable {
            continue;
        }
        let path = PathBuf::from(&wt.path);
        if !path.is_dir() || same(&path, &repo) {
            continue;
        }
        let Some(branch) = wt.branch.filter(|b| b.starts_with("agent/")) else {
            continue;
        };
        out.push((path.join(rel), branch));
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn mtime(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn same_sp(a: &Path, b: &Path) -> bool {
    a.parent().and_then(Path::file_name) == b.parent().and_then(Path::file_name)
        && std::fs::read(a)
            .ok()
            .zip(std::fs::read(b).ok())
            .is_some_and(|(x, y)| x == y)
}

fn rank(origin: &str, slug: &str) -> u8 {
    if origin.is_empty() {
        2
    } else if branch_of_sp(slug, Some(origin.trim_start_matches('@'))) {
        0
    } else {
        1
    }
}

pub(crate) fn find_sp(root: &Path, slug: &str) -> (Vec<Location>, Vec<String>) {
    let mut found: Vec<Location> = Vec::new();
    let mut avisos = String::new();
    for sp in collect(root, true, &mut avisos)
        .into_iter()
        .filter(|s| s.slug == slug)
    {
        found.push(Location {
            sp,
            origin: String::new(),
        });
    }
    for (wt_root, branch) in agent_worktree_roots(root) {
        let mut w_avisos = String::new();
        for mut sp in collect(&wt_root, true, &mut w_avisos)
            .into_iter()
            .filter(|s| s.slug == slug)
        {
            if found.iter().any(|l| same_sp(&l.sp.path, &sp.path)) {
                continue;
            }
            sp.origin = format!("@{branch}");
            found.push(Location {
                origin: sp.origin.clone(),
                sp,
            });
        }
    }
    let mut warnings = Vec::new();
    if found.len() > 1 {
        let paths: Vec<String> = found
            .iter()
            .map(|l| l.sp.path.display().to_string())
            .collect();
        warnings.push(format!(
            "aviso: slug {slug} em várias localizações: {}",
            paths.join(" | ")
        ));
    }
    found.sort_by(|a, b| {
        rank(&a.origin, slug)
            .cmp(&rank(&b.origin, slug))
            .then_with(|| mtime(&b.sp.path).cmp(&mtime(&a.sp.path)))
    });
    (found, warnings)
}

pub(crate) fn list_all(root: &Path, avisos: &mut String) -> Vec<Sp> {
    let mut warned: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut sps = collect(root, true, avisos);
    let mut index: std::collections::HashMap<String, usize> = sps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.slug.clone(), i))
        .collect();
    let roots = agent_worktree_roots(root);
    let collected: Vec<Vec<Sp>> = std::thread::scope(|scope| {
        let handles: Vec<_> = roots
            .iter()
            .map(|(wt_root, _)| {
                scope.spawn(move || {
                    let mut w_avisos = String::new();
                    collect(wt_root, true, &mut w_avisos)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    for ((_, branch), wt_sps) in roots.iter().zip(collected) {
        for mut sp in wt_sps {
            match index.get(&sp.slug).copied() {
                None => {
                    sp.origin = format!("@{branch}");
                    index.insert(sp.slug.clone(), sps.len());
                    sps.push(sp);
                }
                Some(i) => {
                    if branch_of_sp(&sps[i].slug, Some(branch.as_str()))
                        && same_sp(&sps[i].path, &sp.path)
                    {
                        continue;
                    }
                    if branch_of_sp(&sps[i].slug, Some(branch.as_str())) {
                        sp.origin = format!("@{branch}");
                        avisos.push_str(&format!("aviso: {} vem da worktree {branch}\n", sp.slug));
                        sps[i] = sp;
                    } else if warned.insert(sp.slug.clone()) {
                        avisos.push_str(&format!(
                            "aviso: slug {} em {} e em {} ({branch})\n",
                            sp.slug,
                            sps[i].path.display(),
                            sp.path.display()
                        ));
                    }
                }
            }
        }
    }
    sps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn sp_md(slug: &str, status: &str) -> String {
        format!(
            "---\nstatus: {status}\ncreated: 2026-12-10T00:00:00Z\nupdated: 2026-12-10T00:00:00Z\nslug: {slug}\nproject: demo\n---\n# {slug}\n"
        )
    }

    struct Repo {
        main: PathBuf,
        _tmp: tempfile::TempDir,
    }

    fn repo(_name: &str) -> Repo {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join("knowledge/projects/demo/sp/TODO")).unwrap();
        git(&main, &["init", "-q", "-b", "master"]);
        git(&main, &["config", "user.email", "t@t"]);
        git(&main, &["config", "user.name", "t"]);
        std::fs::write(
            main.join("knowledge/projects/demo/sp/TODO/keep.md"),
            sp_md("keep", "TODO"),
        )
        .unwrap();
        git(&main, &["add", "-A"]);
        git(&main, &["commit", "-q", "-m", "init"]);
        Repo { main, _tmp: tmp }
    }

    fn sp_root(main: &Path) -> PathBuf {
        main.join("knowledge/projects/demo")
    }

    fn add_worktree(r: &Repo, name: &str, branch: &str) -> PathBuf {
        let wt = r.main.parent().unwrap().join(name);
        git(
            &r.main,
            &["worktree", "add", "-q", "-b", branch, wt.to_str().unwrap()],
        );
        std::fs::create_dir_all(wt.join("knowledge/projects/demo/sp/TODO")).unwrap();
        wt
    }

    #[test]
    fn sp_only_in_worktree_is_found_with_origin() {
        let r = repo("wt_found");
        let wt = add_worktree(&r, "wt1", "agent/wt-found");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/ghost.md"),
            sp_md("ghost", "TODO"),
        )
        .unwrap();
        let (found, warnings) = find_sp(&sp_root(&r.main), "ghost");
        assert_eq!(found.len(), 1, "{warnings:?}");
        assert_eq!(
            found[0].sp.path,
            wt.join("knowledge/projects/demo/sp/TODO/ghost.md")
        );
        assert_eq!(found[0].origin, "@agent/wt-found");
    }

    #[test]
    fn branch_of_sp_worktree_wins_over_main() {
        let r = repo("wt_prec");
        std::fs::write(
            r.main.join("knowledge/projects/demo/sp/TODO/dup.md"),
            sp_md("dup", "TODO"),
        )
        .unwrap();
        let wt = add_worktree(&r, "wt2", "agent/dup");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/dup.md"),
            sp_md("dup", "Doing"),
        )
        .unwrap();
        let (found, warnings) = find_sp(&sp_root(&r.main), "dup");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].origin, "@agent/dup");
        assert!(!warnings.is_empty());
    }

    #[test]
    fn identical_copy_in_master_wins_over_branch_worktree() {
        let r = repo("wt_ident");
        std::fs::write(
            r.main.join("knowledge/projects/demo/sp/TODO/dup3.md"),
            sp_md("dup3", "TODO"),
        )
        .unwrap();
        let wt = add_worktree(&r, "wt7", "agent/dup3");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/dup3.md"),
            sp_md("dup3", "TODO"),
        )
        .unwrap();
        let (found, warnings) = find_sp(&sp_root(&r.main), "dup3");
        assert_eq!(found.len(), 1, "{warnings:?}");
        assert_eq!(found[0].origin, "");
        assert_eq!(
            found[0].sp.path,
            r.main.join("knowledge/projects/demo/sp/TODO/dup3.md")
        );
        let mut avisos = String::new();
        let sps = list_all(&sp_root(&r.main), &mut avisos);
        let dup = sps.iter().find(|s| s.slug == "dup3").expect("dup3");
        assert_eq!(dup.origin, "");
        assert_eq!(
            dup.path,
            r.main.join("knowledge/projects/demo/sp/TODO/dup3.md")
        );
    }

    #[test]
    fn newest_worktree_wins_over_main_when_no_branch_match() {
        let r = repo("wt_new");
        std::fs::write(
            r.main.join("knowledge/projects/demo/sp/TODO/dup2.md"),
            sp_md("dup2", "TODO"),
        )
        .unwrap();
        let wt = add_worktree(&r, "wt3", "agent/other");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/dup2.md"),
            sp_md("dup2", "Doing"),
        )
        .unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(120);
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/dup2.md"),
            sp_md("dup2", "Doing"),
        )
        .unwrap();
        filetime_touch(&wt.join("knowledge/projects/demo/sp/TODO/dup2.md"), later);
        let (found, _) = find_sp(&sp_root(&r.main), "dup2");
        assert_eq!(found[0].origin, "@agent/other");
    }

    #[test]
    fn prunable_and_missing_worktrees_are_ignored() {
        let r = repo("wt_prune");
        let wt = add_worktree(&r, "wt4", "agent/gone");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/gone.md"),
            sp_md("gone", "TODO"),
        )
        .unwrap();
        std::fs::remove_dir_all(&wt).unwrap();
        git(&r.main, &["worktree", "prune"]);
        let (found, _) = find_sp(&sp_root(&r.main), "gone");
        assert!(found.is_empty());
    }

    #[test]
    fn non_agent_worktrees_are_not_scanned() {
        let r = repo("wt_nonagent");
        let wt = r.main.parent().unwrap().join("wt5");
        git(
            &r.main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "fix/other",
                wt.to_str().unwrap(),
            ],
        );
        std::fs::create_dir_all(wt.join("knowledge/projects/demo/sp/TODO")).unwrap();
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/outsider.md"),
            sp_md("outsider", "TODO"),
        )
        .unwrap();
        let (found, _) = find_sp(&sp_root(&r.main), "outsider");
        assert!(found.is_empty());
    }

    #[test]
    fn list_all_includes_worktree_only_sps_with_origin() {
        let r = repo("wt_list");
        let wt = add_worktree(&r, "wt6", "agent/list-only");
        std::fs::write(
            wt.join("knowledge/projects/demo/sp/TODO/only.md"),
            sp_md("only", "TODO"),
        )
        .unwrap();
        let mut avisos = String::new();
        let sps = list_all(&sp_root(&r.main), &mut avisos);
        let only = sps.iter().find(|s| s.slug == "only").expect("only");
        assert_eq!(only.origin, "@agent/list-only");
        assert!(sps.iter().any(|s| s.slug == "keep" && s.origin.is_empty()));
    }

    #[test]
    fn list_all_warns_once_per_duplicated_slug() {
        let r = repo("wt_warn_once");
        std::fs::write(
            r.main.join("knowledge/projects/demo/sp/TODO/dupw.md"),
            sp_md("dupw", "TODO"),
        )
        .unwrap();
        for (name, branch) in [("wtw1", "agent/other-a"), ("wtw2", "agent/other-b")] {
            let wt = add_worktree(&r, name, branch);
            std::fs::write(
                wt.join("knowledge/projects/demo/sp/TODO/dupw.md"),
                sp_md("dupw", "TODO"),
            )
            .unwrap();
        }
        let mut avisos = String::new();
        let sps = list_all(&sp_root(&r.main), &mut avisos);
        assert_eq!(sps.iter().filter(|s| s.slug == "dupw").count(), 1);
        assert_eq!(avisos.matches("slug dupw ").count(), 1, "{avisos}");
    }

    fn filetime_touch(path: &Path, when: std::time::SystemTime) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(when).unwrap();
    }
}
