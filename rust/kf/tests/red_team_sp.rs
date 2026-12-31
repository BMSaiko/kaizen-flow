#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Sandbox {
    base: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let base = kf_test::scratch(&format!("kf-red-team-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        Sandbox { base }
    }

    fn project(&self, name: &str) {
        std::fs::create_dir_all(self.base.join(name).join("sp/TODO")).unwrap();
    }

    fn sp_file(
        &self,
        folder: &str,
        slug: &str,
        project: &str,
        extra: &str,
        name: Option<&str>,
    ) -> PathBuf {
        let dir = self.base.join("central").join(project).join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(
            name.map(String::from)
                .unwrap_or(format!("{slug}-2026-10-20.md")),
        );
        std::fs::write(
            &file,
            format!(
                "---\nstatus: {folder}\ncreated: 2026-10-20T00:00:00Z\nupdated: 2026-10-20T00:00:00Z\nslug: {slug}\nproject: {project}\npriority: P2\n{extra}---\n# x\n"
            ),
        )
        .unwrap();
        file
    }

    fn markdown_files(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "md") {
                    out.push(path);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.base, &mut out);
        out.sort();
        out
    }

    fn kf(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kf"))
            .env_remove("KF_ROOT")
            .env_remove("KF_WT_REDIRECT")
            .env("KF_SP_ROOT", self.base.join("central"))
            .env("KF_CLAUDE_PROJECTS", self.base.join("projects"))
            .current_dir(&self.base)
            .args(args)
            .output()
            .unwrap()
    }

    fn root(&self) -> String {
        self.base.to_string_lossy().into_owned()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn sp_new(s: &Sandbox, extra: &[&str]) -> Output {
    let root = s.root();
    let mut args = vec![
        "sp-new",
        "--root",
        &root,
        "--project",
        "p",
        "--priority",
        "P2",
    ];
    args.extend_from_slice(extra);
    s.kf(&args)
}

fn sp_move(s: &Sandbox, args: &[&str]) -> Output {
    let root = s.root();
    let mut all = vec!["sp-move", "--root", &root];
    all.extend_from_slice(args);
    s.kf(&all)
}

fn sp_list(s: &Sandbox, args: &[&str]) -> Output {
    let root = s.root();
    let mut all = vec!["sp-list", "--root", &root];
    all.extend_from_slice(args);
    s.kf(&all)
}

#[test]
fn sp_new_rejects_hostile_slugs() {
    for bad in ["a\n", "../x", "a b", "ação", "A", "-a", ""] {
        let s = Sandbox::new("slug");
        s.project("p");
        let out = sp_new(&s, &["--slug", bad]);
        assert_ne!(code(&out), 0, "slug {bad:?}: {}", text(&out));
        assert!(s.markdown_files().is_empty(), "slug {bad:?} wrote files");
    }
}

#[test]
fn sp_new_rejects_duplicate() {
    let s = Sandbox::new("dup");
    s.project("p");
    assert_eq!(code(&sp_new(&s, &["--slug", "a"])), 0);
    assert_ne!(code(&sp_new(&s, &["--slug", "a"])), 0);
}

#[test]
fn sp_new_rejects_cyclic_children() {
    for children in ["a:b,b:a", "a:a", "a:b,b:c,c:a"] {
        let s = Sandbox::new("cycle");
        s.project("p");
        let out = sp_new(
            &s,
            &["--slug", "m", "--program", "m", "--children", children],
        );
        assert_ne!(code(&out), 0, "children {children}: {}", text(&out));
        assert!(
            s.markdown_files().is_empty(),
            "children {children} wrote files"
        );
    }
}

#[test]
fn sp_new_program_with_child_slug_equal_writes_nothing() {
    let s = Sandbox::new("prog-child");
    s.project("p");
    let out = sp_new(&s, &["--slug", "a", "--program", "a", "--children", "a,b"]);
    assert_ne!(code(&out), 0, "{}", text(&out));
    assert!(s.markdown_files().is_empty());
}

#[test]
fn sp_new_missing_dependency_or_parent_fails() {
    let s = Sandbox::new("missing-dep");
    s.project("p");
    assert_eq!(
        code(&sp_new(&s, &["--slug", "a", "--depends-on", "nao-existe"])),
        1
    );
    assert_eq!(
        code(&sp_new(&s, &["--slug", "b", "--parent", "nao-existe"])),
        1
    );
    assert!(s.markdown_files().is_empty());
}

#[test]
fn sp_new_frontmatter_injection_via_depends_on_fails() {
    let s = Sandbox::new("inject");
    s.project("p");
    let out = sp_new(
        &s,
        &["--slug", "a", "--depends-on", "x]\nstatus: Done\ny: ["],
    );
    assert_eq!(code(&out), 1, "{}", text(&out));
    assert!(s.markdown_files().is_empty());
}

#[test]
fn sp_move_missing_slug_fails() {
    let s = Sandbox::new("move-missing");
    s.project("p");
    assert_eq!(code(&sp_move(&s, &["nada", "doing"])), 1);
}

#[test]
fn sp_move_already_done_is_untouched() {
    let s = Sandbox::new("move-done");
    let path = s.sp_file("Done", "a", "p", "", None);
    let before = std::fs::read(&path).unwrap();
    let out = sp_move(&s, &["--project", "p", "a", "done"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("já está"), "{}", text(&out));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn sp_move_without_status_fails_without_moving() {
    let s = Sandbox::new("move-nostatus");
    let dir = s.base.join("central/p/TODO");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.md");
    std::fs::write(&path, "---\nslug: a\nproject: p\n---\n# x\n").unwrap();
    assert_ne!(code(&sp_move(&s, &["a", "doing"])), 0);
    assert!(path.exists());
    assert!(!s.base.join("central/p/Doing").exists());
}

#[test]
fn sp_move_same_slug_in_two_folders_is_ambiguous() {
    let s = Sandbox::new("move-ambiguous");
    let todo = s.sp_file("TODO", "a", "p", "", None);
    let doing = s.sp_file("Doing", "a", "p", "", None);
    let out = sp_move(&s, &["--project", "p", "a", "doing"]);
    assert_ne!(code(&out), 0);
    assert!(text(&out).contains("ambíguo"), "{}", text(&out));
    assert!(todo.exists() && doing.exists());
}

#[test]
fn sp_move_closing_removes_todo_copy() {
    let s = Sandbox::new("move-close");
    let todo = s.sp_file("TODO", "a", "p", "", None);
    let doing = s.sp_file("Doing", "a", "p", "", None);
    let out = sp_move(&s, &["--project", "p", "a", "done"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("Done"));
    assert!(!todo.exists() && !doing.exists());
    assert!(s
        .base
        .join("central/p/Done")
        .join(doing.file_name().unwrap())
        .exists());
}

#[test]
fn sp_move_busy_destination_does_not_delete_the_other() {
    let s = Sandbox::new("move-busy");
    s.sp_file("TODO", "a", "p", "", None);
    let other = s.sp_file("Doing", "b", "p", "", Some("a-2026-10-20.md"));
    let before = std::fs::read(&other).unwrap();
    assert_ne!(code(&sp_move(&s, &["--project", "p", "a", "doing"])), 0);
    assert_eq!(std::fs::read(&other).unwrap(), before);
    assert!(s.base.join("central/p/TODO/a-2026-10-20.md").exists());
}

#[test]
fn sp_move_next_without_eligible_nor_parent() {
    let s = Sandbox::new("next-none");
    s.sp_file("Doing", "a", "p", "", None);
    let out = sp_move(&s, &["--project", "p", "a", "done", "--next"]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("a: Doing → Done"), "{}", text(&out));
}

#[test]
fn sp_move_next_with_cycle_opens_nothing() {
    let s = Sandbox::new("next-cycle");
    s.sp_file("TODO", "m", "p", "kind: program\n", None);
    s.sp_file("Doing", "a", "p", "parent: m\n", None);
    s.sp_file("TODO", "b", "p", "parent: m\ndepends_on: [c]\n", None);
    s.sp_file("TODO", "c", "p", "parent: m\ndepends_on: [b]\n", None);
    let out = sp_move(&s, &["--project", "p", "a", "done", "--next"]);
    assert!(!text(&out).contains("/michi"), "{}", text(&out));
    let doing = s.base.join("central/p/Doing");
    let opened = std::fs::read_dir(&doing)
        .map(|d| {
            d.filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().starts_with("b-"))
        })
        .unwrap_or(false);
    assert!(!opened);
}

#[test]
fn sp_move_next_with_missing_parent_fails_cleanly() {
    let s = Sandbox::new("next-noparent");
    s.sp_file("Doing", "a", "p", "parent: fantasma\n", None);
    assert_eq!(code(&sp_move(&s, &["a", "done", "--next"])), 1);
}

#[test]
fn sp_list_ignores_corrupt_file() {
    let s = Sandbox::new("list-corrupt");
    s.sp_file("TODO", "ok", "p", "", None);
    std::fs::write(
        s.base.join("central/p/TODO/bad.md"),
        b"---\nslug: \xff\xfe\n---\n",
    )
    .unwrap();
    let out = sp_list(&s, &[]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    assert!(text(&out).contains("ok"));
}

#[test]
fn sp_list_self_parent_does_not_duplicate() {
    let s = Sandbox::new("list-selfparent");
    s.sp_file("TODO", "a", "p", "parent: a\n", None);
    let out = sp_list(&s, &[]);
    assert_eq!(code(&out), 0, "{}", text(&out));
    let rows = text(&out)
        .lines()
        .filter(|l| l.contains("TODO") && format!(" {l} ").contains(" a ") && !l.starts_with("Pr"))
        .count();
    assert_eq!(rows, 1, "{}", text(&out));
}

#[test]
fn sp_list_parent_cycle_does_not_crash() {
    let s = Sandbox::new("list-cycle");
    s.sp_file("TODO", "a", "p", "parent: b\n", None);
    s.sp_file("TODO", "b", "p", "parent: a\n", None);
    assert_eq!(code(&sp_list(&s, &[])), 0);
    let repo = s.root();
    let rc = code(&sp_list(&s, &["--tree-closed", "a", "--repo", &repo]));
    assert!(rc == 0 || rc == 1, "rc {rc}");
}

#[test]
fn tree_closed_repeated_slugs_across_projects() {
    let s = Sandbox::new("tree-projects");
    std::fs::write(s.base.join("COMMIT_x.md"), "x").unwrap();
    s.sp_file("Done", "m", "p1", "kind: program\n", None);
    s.sp_file("Done", "k", "p1", "parent: m\n", None);
    s.sp_file("Done", "m", "p2", "kind: program\n", None);
    s.sp_file("TODO", "k", "p2", "parent: m\n", None);
    let repo = s.root();
    let p1 = code(&sp_list(
        &s,
        &["--tree-closed", "m", "--repo", &repo, "--project", "p1"],
    ));
    let p2 = code(&sp_list(
        &s,
        &["--tree-closed", "m", "--repo", &repo, "--project", "p2"],
    ));
    let all = code(&sp_list(&s, &["--tree-closed", "m", "--repo", &repo]));
    assert_eq!((p1, p2), (0, 1));
    assert_eq!(
        all, 1,
        "an open project must not stay hidden without --project"
    );
}

#[test]
fn tree_closed_missing_dependency_fails() {
    let s = Sandbox::new("tree-missingdep");
    std::fs::write(s.base.join("COMMIT_x.md"), "x").unwrap();
    s.sp_file("Done", "m", "p", "kind: program\n", None);
    s.sp_file(
        "Done",
        "k",
        "p",
        "parent: m\ndepends_on: [fantasma]\n",
        None,
    );
    let repo = s.root();
    assert_eq!(
        code(&sp_list(&s, &["--tree-closed", "m", "--repo", &repo])),
        1
    );
}

#[test]
fn sp_handoff_write_to_deleted_file_fails() {
    let s = Sandbox::new("handoff-write");
    let progress = s.base.join("prog.md");
    std::fs::write(&progress, "x").unwrap();
    let missing = s.base.join("nao-existe.md");
    let out = s.kf(&[
        "sp-handoff",
        "--write",
        missing.to_str().unwrap(),
        "--file",
        progress.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 1, "{}", text(&out));
}

#[test]
fn sp_handoff_write_reports_every_problem_and_leaves_the_sp_alone() {
    let s = Sandbox::new("handoff-all");
    let sp = s.sp_file("Doing", "a", "p", "", None);
    let before = std::fs::read_to_string(&sp).unwrap();
    let progress = s.base.join("prog.md");
    let write = |body: &str| {
        std::fs::write(&progress, body).unwrap();
        s.kf(&[
            "sp-handoff",
            "--write",
            sp.to_str().unwrap(),
            "--file",
            progress.to_str().unwrap(),
        ])
    };
    let out = write("Próximo passo: x\nJobs em fundo: nenhum\nLer: nao-existe.rs\n");
    assert_eq!(code(&out), 1, "{}", text(&out));
    for part in ["Fase", "nao-existe.rs"] {
        assert!(text(&out).contains(part), "{part}: {}", text(&out));
    }
    assert_eq!(std::fs::read_to_string(&sp).unwrap(), before);
    let long = format!(
        "Fase: da\nPróximo passo: x\nJobs em fundo: nenhum\n{}",
        "- a\n".repeat(30)
    );
    let out = write(&long);
    assert_eq!(code(&out), 0, "{}", text(&out));
}

#[test]
fn sp_handoff_auto_refuses_done_sp() {
    let s = Sandbox::new("handoff-done");
    let path = s.sp_file("Done", "a", "p", "", None);
    let out = s.kf(&[
        "sp-handoff",
        "--launch",
        path.to_str().unwrap(),
        "--auto",
        "--dry-run",
        "--pane",
        "1",
    ]);
    assert_eq!(code(&out), 1, "{}", text(&out));
}

#[test]
fn sp_handoff_resolve_unknown_slug_fails() {
    let s = Sandbox::new("handoff-resolve");
    s.project("p");
    let root = s.root();
    let out = s.kf(&["sp-handoff", "--resolve", "nada", "--root", &root]);
    assert_ne!(code(&out), 0, "{}", text(&out));
}

#[test]
fn kf_init_in_unicode_path_is_idempotent() {
    let s = Sandbox::new("init-unicode");
    let dest = s.base.join("pasta ção x");
    let d = dest.to_string_lossy().into_owned();
    let run = || s.kf(&["init", &d]);
    assert_eq!(code(&run()), 0);
    assert!(dest
        .join("knowledge/projects/kaizen/_default/sp/TODO")
        .exists());
    let names: Vec<String> = std::fs::read_dir(&s.base)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["pasta ção x".to_string()]);
    assert!(String::from_utf8_lossy(&run().stdout).contains("init:"));
}

#[test]
fn kf_init_invalid_target_has_no_stacktrace() {
    let s = Sandbox::new("init-invalid");
    let file = s.base.join("f");
    std::fs::write(&file, "x").unwrap();
    let out = s.kf(&["init", &file.to_string_lossy()]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(code(&out), 1);
    assert!(
        err.starts_with("error:") && !err.contains("panicked"),
        "{err}"
    );
}
