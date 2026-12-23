#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Fx {
    dir: tempfile::TempDir,
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

impl Fx {
    fn new(gate: &str) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let fx = Fx { dir };
        let repo = fx.repo();
        fs::create_dir_all(&repo).unwrap();
        git(fx.dir.path(), &["init", "-q", "--bare", "origin.git"]);
        git(&repo, &["init", "-q", "-b", "main"]);
        fs::write(
            repo.join("kaizen.config.json"),
            format!("{{\"gate\":{{\"full\":[\"{gate}\"]}}}}"),
        )
        .unwrap();
        git(&repo, &["add", "kaizen.config.json"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        git(&repo, &["remote", "add", "origin", "../origin.git"]);
        git(&repo, &["push", "-q", "origin", "main"]);
        fx
    }

    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn sp(&self, slug: &str) -> PathBuf {
        let dir = self.dir.path().join("sps").join("proj").join("Doing");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{slug}.md"));
        fs::write(
            &path,
            format!(
                "---\nstatus: Doing\nupdated: 2026-12-23T00:00:00Z\nslug: {slug}\nproject: proj\nrepo: {}\nescalao: grande\nmodo: livre\n---\n# sp\n\n## Prova de done\n\ngates\n\nDocs: skip — test\n",
                self.repo().display()
            ),
        )
        .unwrap();
        path
    }

    fn kf(&self, args: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.dir.path().join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new(env!("CARGO_BIN_EXE_kf"))
            .current_dir(self.repo())
            .env("PATH", path)
            .env("KF_SP_ROOT", self.dir.path().join("sps"))
            .env("KF_STATE_DIR", self.dir.path().join("state"))
            .env_remove("KF_SLUG")
            .env_remove("KF_ROOT")
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .args(args)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    fn journal(&self, slug: &str) -> String {
        fs::read_to_string(
            self.dir
                .path()
                .join("state")
                .join(format!("{slug}.journal.jsonl")),
        )
        .unwrap_or_default()
    }

    fn done(&self, slug: &str, phase: &str, evidence: &str) -> (i32, String) {
        self.kf(&[
            "sp-journal",
            "done",
            "--slug",
            slug,
            "--fase",
            phase,
            "--evidencia",
            evidence,
        ])
    }

    fn fake_gh(&self, json: &str) {
        let bin = self.dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let gh = bin.join("gh");
        fs::write(&gh, format!("#!/bin/sh\ncat <<'JSON'\n{json}\nJSON\n")).unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

const SLUG: &str = "proj-proofs-2026-12-23";

#[test]
fn green_full_gate_records_gates_of_the_only_doing_sp() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    let (rc, out) = fx.kf(&["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    let j = fx.journal(SLUG);
    assert!(
        j.contains("\"passo\": \"gates\"") && j.contains("selo "),
        "{j}"
    );
}

#[test]
fn red_full_gate_records_nothing() {
    let fx = Fx::new("false");
    fx.sp(SLUG);
    let (rc, _) = fx.kf(&["gate", "--full"]);
    assert_ne!(rc, 0);
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn two_doing_sps_are_never_guessed() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.sp("proj-other-2026-12-23");
    let (rc, out) = fx.kf(&["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn done_refuses_phases_that_need_a_proving_command() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    for phase in ["gates", "auditar", "pr", "verificar", "ship"] {
        let (rc, out) = fx.done(SLUG, phase, "trust me");
        assert_ne!(rc, 0, "{phase}: {out}");
    }
    let (rc, out) = fx.done(SLUG, "review", "looks good");
    assert_ne!(rc, 0, "{out}");
    let (rc, out) = fx.done(SLUG, "docs", " ");
    assert_ne!(rc, 0, "{out}");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn close_passes_with_recorded_proofs_and_fails_without_them() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    let close = [
        "sp-fechar",
        SLUG,
        "--sem-reflect",
        "--sem-prova",
        "test",
        "--sem-commit",
        "--sem-testes",
        "--sem-budget",
    ];
    let (rc, out) = fx.kf(&close);
    assert_ne!(rc, 0, "{out}");
    assert!(out.contains("sp-journal done"), "{out}");
    for phase in ["dr", "grill", "dp", "da", "docs", "report", "reflect"] {
        let (rc, out) = fx.done(SLUG, phase, "note in proofs/");
        assert_eq!(rc, 0, "{phase}: {out}");
    }
    let verdict = fx.dir.path().join("review.json");
    fs::write(&verdict, "{\"veredicto\":\"APROVADO\"}").unwrap();
    let (rc, out) = fx.done(SLUG, "review", &verdict.to_string_lossy());
    assert_eq!(rc, 0, "{out}");
    let (rc, out) = fx.kf(&["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    let (rc, out) = fx.kf(&["fase-check", "--slug", SLUG]);
    assert_ne!(rc, 0, "ship needs the merge: {out}");
    let sp = fx.sp(SLUG);
    fx.fake_gh("{\"state\":\"MERGED\",\"statusCheckRollup\":[]}");
    let (rc, out) = fx.kf(&["pr-fechar", "7", "--sp", &sp.to_string_lossy()]);
    if rc == 64 {
        fs::write(
            fx.repo().join("kaizen.config.json"),
            "{\"gate\":{\"full\":[\"true\"]},\"desenvolvimento\":{\"metodo\":\"worktree-pr\"}}",
        )
        .unwrap();
        let (rc, out) = fx.kf(&["pr-fechar", "7", "--sp", &sp.to_string_lossy()]);
        assert_eq!(rc, 0, "{out}");
    } else {
        assert_eq!(rc, 0, "{out}");
    }
    let (rc, out) = fx.kf(&close);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn green_ci_watch_records_the_proof_without_shipping() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.fake_gh("{\"state\":\"MERGED\",\"statusCheckRollup\":[]}");
    let (rc, out) = fx.kf(&["ci-watch", "7", "--once"]);
    assert_eq!(rc, 0, "{out}");
    let j = fx.journal(SLUG);
    assert!(j.contains("\"passo\": \"ci\""), "{j}");
    let (_, out) = fx.kf(&["fase-check", "--slug", SLUG]);
    assert!(out.contains("ship"), "{out}");
}
