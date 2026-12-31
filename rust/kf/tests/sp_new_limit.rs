#![cfg(test)]
use std::path::PathBuf;
use std::process::{Command, Output};

struct Env {
    base: PathBuf,
}

impl Env {
    fn new(name: &str, limit: usize) -> Env {
        let base = kf_test::scratch(&format!("kf-splimit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sps/app/TODO")).unwrap();
        std::fs::create_dir_all(base.join("repo")).unwrap();
        std::fs::create_dir_all(base.join("vault/app")).unwrap();
        let ok = Command::new("git")
            .arg("-C")
            .arg(base.join("repo"))
            .args(["init", "-q", "-b", "master"])
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::write(
            base.join("repo/kaizen.config.json"),
            format!("{{\"todoLimit\": {limit}}}"),
        )
        .unwrap();
        Env { base }
    }

    fn seed(&self, slug: &str, created: &str, extra: &str) {
        let body = format!(
            "---\nstatus: TODO\ncreated: {created}T00:00:00Z\nproject: app\nslug: {slug}\npriority: P2\n{extra}---\n# {slug}\n"
        );
        std::fs::write(self.base.join(format!("sps/app/TODO/{slug}.md")), body).unwrap();
    }

    fn kf(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kf"))
            .env_remove("KF_ROOT")
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .env("KF_SP_ROOT", self.base.join("sps"))
            .env("SB_CODE_ROOT", self.base.join("code"))
            .current_dir(self.base.join("repo"))
            .args(args)
            .output()
            .unwrap()
    }

    fn new_sp(&self, slug: &str, extra: &[&str]) -> Output {
        let vault = self.base.join("vault");
        let mut args = vec![
            "sp-new",
            "--project",
            "app",
            "--slug",
            slug,
            "--priority",
            "P2",
            "--date",
            "2026-10-18",
            "--root",
            vault.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        self.kf(&args)
    }

    fn todo(&self, slug: &str) -> PathBuf {
        self.base.join(format!("sps/app/TODO/{slug}.md"))
    }

    fn created(&self, name: &str) -> PathBuf {
        self.todo(&format!("app-{name}-2026-10-18"))
    }
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn below_the_limit_creates() {
    let e = Env::new("below", 2);
    e.seed("app-old", "2026-01-01", "");
    let o = e.new_sp("fresh", &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(e.created("fresh").is_file());
}

#[test]
fn at_the_limit_refuses_and_lists_the_five_oldest() {
    let e = Env::new("full", 6);
    for i in 1..=6 {
        e.seed(&format!("app-t{i}"), &format!("2026-01-0{i}"), "");
    }
    let o = e.new_sp("fresh", &[]);
    assert_eq!(o.status.code(), Some(1));
    let text = err(&o);
    assert!(text.contains("EC-058"), "{text}");
    assert!(text.contains("6/6"), "{text}");
    assert!(text.contains("Próximo:"), "{text}");
    for i in 1..=5 {
        assert!(text.contains(&format!("app-t{i}")), "{text}");
    }
    assert!(!text.contains("app-t6"), "{text}");
    assert!(!e.created("fresh").exists());
}

#[test]
fn a_program_counts_once() {
    let e = Env::new("program", 2);
    e.seed("app-mother", "2026-01-01", "kind: program\n");
    e.seed("app-kid-a", "2026-01-01", "parent: app-mother\n");
    e.seed("app-kid-b", "2026-01-01", "parent: app-mother\n");
    let o = e.new_sp("fresh", &[]);
    assert!(o.status.success(), "{}", err(&o));
}

#[test]
fn a_child_of_a_counted_program_is_accepted_at_the_limit() {
    let e = Env::new("child", 1);
    e.seed(
        "app-mother-2026-10-18",
        "2026-01-01",
        "kind: program\nchildren:\n  - slug: app-kid\n    depends_on: []\n    state: TODO\n",
    );
    let o = e.new_sp("fresh", &["--parent", "app-mother-2026-10-18"]);
    assert!(o.status.success(), "{}", err(&o));
}

#[test]
fn substitui_moves_the_old_one_to_done_with_a_reason() {
    let e = Env::new("swap", 1);
    e.seed("app-old", "2026-01-01", "");
    let o = e.new_sp("fresh", &["--substitui", "app-old"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(e.created("fresh").is_file());
    assert!(!e.todo("app-old").exists());
    let done = std::fs::read_to_string(e.base.join("sps/app/Done/app-old.md")).unwrap();
    assert!(done.contains("\nstatus: Done\n"), "{done}");
    assert!(
        done.contains("closed_reason: replaced by app-fresh-2026-10-18"),
        "{done}"
    );
    assert!(done.contains("# app-old"), "{done}");
}

#[test]
fn substitui_refuses_what_does_not_free_a_slot() {
    let e = Env::new("swap-bad", 1);
    e.seed("app-mother", "2026-01-01", "kind: program\n");
    for target in ["app-mother", "app-missing"] {
        let o = e.new_sp("fresh", &["--substitui", target]);
        assert_eq!(o.status.code(), Some(1), "{target}");
        assert!(!e.created("fresh").exists());
    }
    assert!(e.todo("app-mother").is_file());
}

#[test]
fn substitui_keeps_the_old_one_when_creation_fails() {
    let e = Env::new("swap-fail", 1);
    e.seed("app-old", "2026-01-01", "");
    let o = e.new_sp("fresh", &["--substitui", "app-old", "--michi", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(e.todo("app-old").is_file());
}

#[test]
fn forcar_records_the_reason() {
    let e = Env::new("force", 1);
    e.seed("app-old", "2026-01-01", "");
    let o = e.new_sp("fresh", &["--forcar", "urgent: prod down"]);
    assert!(o.status.success(), "{}", err(&o));
    let text = std::fs::read_to_string(e.created("fresh")).unwrap();
    assert!(
        text.contains("limit_override: 'urgent: prod down'"),
        "{text}"
    );
    let empty = e.new_sp("other", &["--forcar", "  "]);
    assert_eq!(empty.status.code(), Some(1));
}

#[test]
fn a_new_program_is_refused_at_the_limit() {
    let e = Env::new("newprog", 1);
    e.seed("app-old", "2026-01-01", "");
    let o = e.kf(&[
        "sp-new",
        "--project",
        "app",
        "--program",
        "big",
        "--children",
        "one,two",
        "--priority",
        "P2",
        "--root",
        e.base.join("vault").to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("EC-058"), "{}", err(&o));
}

#[test]
fn sp_list_shows_count_and_limit() {
    let e = Env::new("list", 3);
    e.seed("app-old", "2026-01-01", "");
    let vault = e.base.join("vault");
    for extra in [&[][..], &["--flat"][..]] {
        let mut args = vec!["sp-list", "--root", vault.to_str().unwrap()];
        args.extend_from_slice(extra);
        let o = e.kf(&args);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(out.contains("TODO/limite: app 1/3"), "{out}");
    }
}
