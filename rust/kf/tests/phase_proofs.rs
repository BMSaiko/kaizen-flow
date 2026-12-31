#![cfg(test)]
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Fx {
    dir: tempfile::TempDir,
}

impl Fx {
    fn new(gate: &str) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let fx = Fx { dir };
        let repo = fx.repo();
        fs::create_dir_all(&repo).unwrap();
        kf_test::git(fx.dir.path(), &["init", "-q", "--bare", "origin.git"]);
        kf_test::git(&repo, &["init", "-q", "-b", "main"]);
        fs::write(
            repo.join("kaizen.config.json"),
            format!("{{\"gate\":{{\"full\":[\"{gate}\"]}},\"desenvolvimento\":{{\"metodo\":\"worktree-pr\"}}}}"),
        )
        .unwrap();
        kf_test::git(&repo, &["add", "kaizen.config.json"]);
        kf_test::git(&repo, &["commit", "-q", "-m", "init"]);
        kf_test::git(&repo, &["remote", "add", "origin", "../origin.git"]);
        kf_test::git(&repo, &["push", "-q", "origin", "main"]);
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
        self.kf_in(&self.repo(), None, args)
    }

    fn kf_in(&self, cwd: &Path, slug: Option<&str>, args: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.dir.path().join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kf"));
        cmd.env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        );
        cmd.env_remove("KF_SLUG");
        if let Some(s) = slug {
            cmd.env("KF_SLUG", s);
        }
        let out = cmd
            .current_dir(cwd)
            .env("PATH", path)
            .env("KF_SP_ROOT", self.dir.path().join("sps"))
            .env("KF_CLAUDE_PROJECTS", self.dir.path().join("projects"))
            .env("KF_STATE_DIR", self.dir.path().join("state"))
            .env("TMPDIR", self.dir.path())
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
fn green_full_gate_proves_the_build_phase_when_code_changed() {
    for (file, proven) in [("lib.rs", true), ("notes.md", false)] {
        let fx = Fx::new("true");
        fx.sp(SLUG);
        kf_test::git(&fx.repo(), &["checkout", "-q", "-b", "agent/work"]);
        fs::write(fx.repo().join(file), "x\n").unwrap();
        kf_test::git(&fx.repo(), &["add", file]);
        kf_test::git(&fx.repo(), &["commit", "-q", "-m", "work"]);
        let (rc, out) = fx.kf(&["gate", "--full"]);
        assert_eq!(rc, 0, "{out}");
        let j = fx.journal(SLUG);
        assert_eq!(j.contains("\"fase\": \"fazer\""), proven, "{file}: {j}");
    }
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
    let (rc, out) = fx.done(SLUG, "review", "note in proofs/");
    assert_ne!(rc, 0, "review is no longer a phase: {out}");
    let (rc, out) = fx.kf(&["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    let (rc, out) = fx.kf(&["fase-check", "--slug", SLUG]);
    assert_ne!(rc, 0, "ship needs the merge: {out}");
    fx.fake_gh("{\"state\":\"MERGED\",\"statusCheckRollup\":[]}");
    let (rc, out) = fx.kf(&["pr-fechar", "7", "--sp", SLUG]);
    assert_eq!(rc, 0, "{out}");
    let (rc, out) = fx.kf(&close);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn green_ci_watch_records_the_proof_without_shipping() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.fake_gh(&pr_view("OPEN", "SUCCESS", "agent/proj-proofs"));
    let (rc, out) = fx.kf(&["ci-watch", "7", "--once"]);
    assert_eq!(rc, 0, "{out}");
    let j = fx.journal(SLUG);
    assert!(j.contains("\"passo\": \"ci\""), "{j}");
    let (_, out) = fx.kf(&["fase-check", "--slug", SLUG]);
    assert!(out.contains("fechar"), "{out}");
}

fn pr_view(state: &str, conclusion: &str, branch: &str) -> String {
    format!(
        "{{\"state\":\"{state}\",\"mergeable\":\"MERGEABLE\",\"headRefName\":\"{branch}\",\"statusCheckRollup\":[{{\"name\":\"t\",\"status\":\"COMPLETED\",\"conclusion\":\"{conclusion}\"}}]}}"
    )
}

const OTHER: &str = "proj-other-2026-12-23";
const MERGED: &str = "{\"state\":\"MERGED\",\"statusCheckRollup\":[]}";

#[test]
fn explicit_sp_slug_picks_the_journal_and_names_the_pr() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.sp(OTHER);
    fx.fake_gh(MERGED);
    let (rc, out) = fx.kf(&["pr-fechar", "--intervalo", "60", "7", "--sp", SLUG]);
    assert_eq!(rc, 0, "{out}");
    let j = fx.journal(SLUG);
    assert!(
        j.contains("\"passo\": \"pr\"") && j.contains("PR 7 merged"),
        "{j}"
    );
    assert_eq!(fx.journal(OTHER), "");
}

#[test]
fn main_checkout_never_proves_the_gates_of_another_worktree() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    let wt = fx.dir.path().join("wt");
    kf_test::git(
        &fx.repo(),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/proj-proofs",
            wt.to_str().unwrap(),
        ],
    );
    let (rc, out) = fx.kf(&["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal(SLUG), "");
    let (rc, out) = fx.kf_in(&wt, None, &["gate", "--full"]);
    assert_eq!(rc, 0, "{out}");
    assert!(fx.journal(SLUG).contains("\"passo\": \"gates\""), "{out}");
    fx.fake_gh("{\"state\":\"MERGED\",\"statusCheckRollup\":[],\"headRefName\":\"fix/unrelated\"}");
    let (rc, out) = fx.kf(&["pr-fechar", "6"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("phase not recorded"), "{out}");
    assert!(!fx.journal(SLUG).contains("PR 6"), "{out}");
    fx.fake_gh(
        "{\"state\":\"MERGED\",\"statusCheckRollup\":[],\"headRefName\":\"agent/proj-proofs\"}",
    );
    let (rc, out) = fx.kf(&["pr-fechar", "7"]);
    assert_eq!(rc, 0, "{out}");
    assert!(fx.journal(SLUG).contains("PR 7 merged"), "{out}");
}

#[test]
fn slug_from_the_environment_must_be_a_doing_sp_of_this_repo() {
    let fx = Fx::new("true");
    let sp = fx.sp(SLUG);
    let (_, out) = fx.kf_in(&fx.repo(), Some("ghost-sp"), &["gate", "--full"]);
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal("ghost-sp"), "");
    let text = fs::read_to_string(&sp).unwrap();
    let foreign = text.replace(
        &format!("repo: {}", fx.repo().display()),
        &format!("repo: {}", fx.dir.path().join("sps").display()),
    );
    fs::write(&sp, foreign).unwrap();
    let (_, out) = fx.kf_in(&fx.repo(), Some(SLUG), &["gate", "--full"]);
    assert!(out.contains("phase not recorded"), "{out}");
    let done = fx.dir.path().join("sps/proj/Done");
    fs::create_dir_all(&done).unwrap();
    fs::write(
        done.join(format!("{SLUG}.md")),
        text.replace("status: Doing", "status: Done"),
    )
    .unwrap();
    fs::remove_file(&sp).unwrap();
    let (_, out) = fx.kf_in(&fx.repo(), Some(SLUG), &["gate", "--full"]);
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn audit_is_recorded_only_when_it_read_files_and_found_nothing() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    let (rc, out) = fx.kf(&["auditar"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("no files audited"), "{out}");
    let (rc, out) = fx.kf(&["auditar", "checklist", "codigo"]);
    assert_eq!(rc, 0, "{out}");
    assert_eq!(fx.journal(SLUG), "");
    kf_test::git(&fx.repo(), &["checkout", "-q", "-b", "work"]);
    fs::write(fx.repo().join("note.txt"), "plain\n").unwrap();
    kf_test::git(&fx.repo(), &["add", "note.txt"]);
    kf_test::git(&fx.repo(), &["commit", "-q", "-m", "note"]);
    let repo = format!("--repo={}", fx.repo().display());
    let (rc, out) = fx.kf_in(
        fx.dir.path(),
        None,
        &["auditar", &repo, "--base", "origin/main"],
    );
    assert_eq!(rc, 0, "{out}");
    let j = fx.journal(SLUG);
    assert!(
        j.contains("\"passo\": \"auditar\"") && j.contains("1 files since origin/main"),
        "{j}"
    );
}

#[test]
fn audit_with_findings_records_nothing() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fs::write(fx.repo().join("id_rsa"), "x\n").unwrap();
    kf_test::git(&fx.repo(), &["add", "id_rsa"]);
    let (rc, out) = fx.kf(&["auditar"]);
    assert_eq!(rc, 1, "{out}");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn ci_of_another_repository_is_not_recorded() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.fake_gh(&pr_view("OPEN", "SUCCESS", "agent/proj-proofs"));
    let (rc, out) = fx.kf(&["ci-watch", "9", "--once", "--repo", "other/unrelated"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal(SLUG), "");
    kf_test::git(
        &fx.repo(),
        &["remote", "set-url", "origin", "github.com:Own/Proj.git"],
    );
    let (rc, out) = fx.kf(&["ci-watch", "9", "--once", "--repo", "own/proj"]);
    assert_eq!(rc, 0, "{out}");
    assert!(
        fx.journal(SLUG).contains("PR 9 checks green in own/proj"),
        "{out}"
    );
}

#[test]
fn ci_watch_reads_the_flake_list_of_the_checkout_with_a_repo_slug() {
    let fx = Fx::new("true");
    fs::write(
        fx.repo().join("flakes.toml"),
        "pattern = \"network-blip\"\n",
    )
    .unwrap();
    let view = pr_view("OPEN", "FAILURE", "network-blip").replace(
        "\"name\":\"t\"",
        "\"name\":\"t\",\"detailsUrl\":\"https://github.com/own/proj/actions/runs/7/job/8\"",
    );
    fx.fake_gh(&view);
    let (_, out) = fx.kf(&["ci-watch", "9", "--once", "--repo", "own/proj"]);
    assert!(out.contains("FLAKY"), "{out}");
}

#[test]
fn pending_ci_is_not_recorded() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.fake_gh(
        "{\"state\":\"OPEN\",\"statusCheckRollup\":[{\"name\":\"t\",\"status\":\"IN_PROGRESS\"}]}",
    );
    let (rc, out) = fx.kf(&["ci-watch", "7", "--once"]);
    assert_eq!(rc, 0, "{out}");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn audit_goes_to_the_requested_sp_only() {
    let fx = Fx::new("true");
    let sp = fx.sp(SLUG);
    let gated = |text: &str| text.replacen("\nslug:", "\ngates:\n  - cmd: cargo test\nslug:", 1);
    let text = fs::read_to_string(&sp).unwrap();
    fs::write(&sp, gated(&text)).unwrap();
    fx.sp(OTHER);
    fs::write(fx.repo().join("note.txt"), "plain\n").unwrap();
    let (rc, out) = fx.kf(&["auditar", "--sp", sp.to_str().unwrap()]);
    assert_eq!(rc, 0, "{out}");
    assert!(fx.journal(SLUG).contains("auditar"), "{out}");
    assert_eq!(fx.journal(OTHER), "");
    let todo = fx.dir.path().join("third.md");
    fs::write(
        &todo,
        gated(&text)
            .replace("status: Doing", "status: TODO")
            .replace(SLUG, "proj-third-2026-12-23"),
    )
    .unwrap();
    let before = fx.journal(SLUG);
    let (rc, out) = fx.kf(&["auditar", "--sp", todo.to_str().unwrap()]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("phase not recorded"), "{out}");
    assert_eq!(fx.journal(SLUG), before);
    assert_eq!(fx.journal("proj-third-2026-12-23"), "");
}

#[test]
fn audit_that_skips_branch_commits_is_not_recorded() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    kf_test::git(&fx.repo(), &["checkout", "-q", "-b", "work"]);
    fs::write(fx.repo().join("note.txt"), "plain\n").unwrap();
    kf_test::git(&fx.repo(), &["add", "note.txt"]);
    kf_test::git(&fx.repo(), &["commit", "-q", "-m", "note"]);
    fs::write(fx.repo().join("junk.txt"), "plain\n").unwrap();
    let (rc, out) = fx.kf(&["auditar"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("use --base origin/main"), "{out}");
    assert_eq!(fx.journal(SLUG), "");
    let (rc, out) = fx.kf(&["auditar", "--modo", "total"]);
    assert_eq!(rc, 0, "{out}");
    assert!(
        fx.journal(SLUG).contains("files in the whole repository"),
        "{out}"
    );
}

#[test]
fn done_needs_an_sp_in_doing() {
    let fx = Fx::new("true");
    let (rc, out) = fx.done("ghost", "dr", "x");
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("not in Doing"), "{out}");
    let args = ["sp-journal", "done", "--fase", "dr", "--evidencia", "x"];
    let (rc, out) = fx.kf_in(&fx.repo(), Some("ghost"), &args);
    assert_eq!(rc, 1, "{out}");
    let sp = fx.sp(SLUG);
    let done = fx.dir.path().join("sps/proj/Done");
    fs::create_dir_all(&done).unwrap();
    let text = fs::read_to_string(&sp).unwrap();
    fs::write(
        done.join(format!("{SLUG}.md")),
        text.replace("status: Doing", "status: Done"),
    )
    .unwrap();
    fs::remove_file(&sp).unwrap();
    let (rc, out) = fx.done(SLUG, "dr", "x");
    assert_eq!(rc, 1, "{out}");
    assert_eq!(fx.journal("ghost"), "");
    assert_eq!(fx.journal(SLUG), "");
}

#[test]
fn ci_of_a_merged_or_unrelated_pr_is_not_recorded() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    for view in [
        pr_view("MERGED", "FAILURE", "agent/proj-proofs"),
        pr_view("OPEN", "SUCCESS", "fix/unrelated"),
    ] {
        fx.fake_gh(&view);
        let (rc, out) = fx.kf(&["ci-watch", "9", "--once"]);
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("phase not recorded"), "{out}");
        assert_eq!(fx.journal(SLUG), "");
    }
}

#[test]
fn red_gate_revokes_the_earlier_green_one() {
    let fx = Fx::new("test ! -f red");
    let sp = fx.sp(SLUG);
    let (rc, out) = fx.done(SLUG, "da", "note in proofs/");
    assert_eq!(rc, 0, "{out}");
    for args in [
        &["skip", "--fase", "fazer", "--motivo", "t"][..],
        &["passo", "--fase", "fechar", "--passo", "commit"],
        &["fim", "--fase", "fechar", "--passo", "commit"],
    ] {
        let mut call = vec!["sp-journal"];
        call.extend(args);
        call.extend(["--slug", SLUG]);
        let (rc, out) = fx.kf(&call);
        assert_eq!(rc, 0, "{out}");
    }
    let missing = || {
        let (_, out) = fx.kf(&["fase-check", "--slug", SLUG]);
        out.lines()
            .any(|l| l.starts_with("EM FALTA") && l.contains("fechar"))
    };
    let red = fx.repo().join("red");
    let gate = |expected: i32| {
        let (rc, out) = fx.kf(&["gate", "--full"]);
        assert_eq!(rc, expected, "{out}");
    };
    gate(0);
    assert!(!missing());
    fs::write(&red, "").unwrap();
    gate(1);
    assert!(missing());
    fs::remove_file(&red).unwrap();
    gate(0);
    assert!(!missing());
    let text = fs::read_to_string(&sp).unwrap();
    fs::write(
        &sp,
        text.replacen("\nslug:", "\ngates:\n  - cmd: exit 3\nslug:", 1),
    )
    .unwrap();
    let (rc, out) = fx.kf(&["sp-gates", sp.to_str().unwrap()]);
    assert_eq!(rc, 1, "{out}");
    assert!(missing());
}

fn drop_config(fx: &Fx) {
    kf_test::git(&fx.repo(), &["rm", "-q", "kaizen.config.json"]);
    kf_test::git(&fx.repo(), &["commit", "-q", "-m", "drop config"]);
}

fn fake_pr(fx: &Fx, state: &str, checks_rc: i32) {
    fx.fake_gh("");
    let merged_at = if state == "MERGED" {
        "\"2026-12-28T10:00:00Z\""
    } else {
        "null"
    };
    fs::write(
        fx.dir.path().join("bin").join("gh"),
        format!(
            "#!/bin/sh\nif [ \"$2\" = checks ]; then exit {checks_rc}; fi\ncat <<'JSON'\n{{\"state\":\"{state}\",\"mergedAt\":{merged_at},\"statusCheckRollup\":[],\"files\":[]}}\nJSON\n"
        ),
    )
    .unwrap();
}

fn reported_sp(fx: &Fx) -> PathBuf {
    let path = fx.sp(SLUG);
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        format!("{text}\n## Report\n\nhttps://github.com/o/r/pull/7\n"),
    )
    .unwrap();
    path
}

const CLOSE_FLAGS: [&str; 6] = [
    "--sem-reflect",
    "--sem-prova",
    "test",
    "--sem-commit",
    "--sem-testes",
    "--sem-budget",
];

fn run_printed_command(fx: &Fx) -> (i32, String, String) {
    for phase in ["dr", "grill", "dp", "da", "docs", "report", "reflect"] {
        let (rc, out) = fx.done(SLUG, phase, "note in proofs/");
        assert_eq!(rc, 0, "{phase}: {out}");
    }
    let mut plain = vec!["sp-fechar", SLUG];
    plain.extend(CLOSE_FLAGS);
    let (rc, hint) = fx.kf(&plain);
    assert_ne!(rc, 0, "{hint}");
    let printed = hint
        .lines()
        .find_map(|l| l.find("kf sp-fechar ").map(|at| l[at + 3..].to_string()))
        .unwrap_or_else(|| panic!("no sp-fechar command in: {hint}"));
    let mut args: Vec<&str> = printed.split_whitespace().collect();
    args.extend(CLOSE_FLAGS);
    let (rc, out) = fx.kf(&args);
    (rc, out, printed)
}

#[test]
fn the_printed_command_closes_fechar_in_a_repo_without_config() {
    let fx = Fx::new("true");
    drop_config(&fx);
    let sp = reported_sp(&fx);
    fake_pr(&fx, "MERGED", 0);
    let (rc, out, printed) = run_printed_command(&fx);
    assert_eq!(rc, 0, "{printed}: {out}");
    assert!(!sp.is_file(), "{out}");
}

#[test]
fn auto_evidence_clears_fechar_even_when_the_close_stops_later() {
    let fx = Fx::new("true");
    drop_config(&fx);
    let sp = reported_sp(&fx);
    let text = fs::read_to_string(&sp).unwrap();
    fs::write(&sp, text.replace("## Prova de done\n\ngates\n", "")).unwrap();
    fake_pr(&fx, "MERGED", 0);
    for phase in ["dr", "grill", "dp", "da", "docs", "report", "reflect"] {
        fx.done(SLUG, phase, "note in proofs/");
    }
    let (rc, out) = fx.kf(&["sp-fechar", SLUG, "--auto-evidencia"]);
    assert_ne!(rc, 0, "{out}");
    let (rc, out) = fx.kf(&["fase-check", "--slug", SLUG]);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn the_printed_command_refuses_an_open_or_red_pr() {
    for (state, checks_rc) in [("OPEN", 0), ("MERGED", 1)] {
        let fx = Fx::new("true");
        drop_config(&fx);
        let sp = reported_sp(&fx);
        fake_pr(&fx, state, checks_rc);
        let (rc, out, printed) = run_printed_command(&fx);
        assert_ne!(rc, 0, "{state} {checks_rc} {printed}: {out}");
        assert!(sp.is_file(), "{out}");
    }
}

#[test]
fn a_worktree_pr_repo_keeps_the_gate_hint() {
    let fx = Fx::new("true");
    reported_sp(&fx);
    let mut plain = vec!["sp-fechar", SLUG];
    plain.extend(CLOSE_FLAGS);
    let (_, out) = fx.kf(&plain);
    assert!(out.contains("kf gate --full"), "{out}");
    assert!(!out.contains("--auto-evidencia"), "{out}");
}

#[test]
fn ci_watch_on_a_merged_pr_names_the_closing_command() {
    let fx = Fx::new("true");
    fx.sp(SLUG);
    fx.fake_gh(&pr_view("MERGED", "SUCCESS", "agent/proj-proofs"));
    let (rc, out) = fx.kf(&["ci-watch", "9", "--once"]);
    assert_eq!(rc, 0, "{out}");
    assert!(
        out.contains(&format!("kf sp-fechar {SLUG} --auto-evidencia")),
        "{out}"
    );
    assert_eq!(fx.journal(SLUG), "");
}
