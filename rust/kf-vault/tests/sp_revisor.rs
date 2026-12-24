use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kf_orq::proc::{RunError, Saida};
use kf_vault::cmd::sp_revisor as sr;

const FINDING: &str = "[bloqueante] a.py:3 limite trocado | verificar: teste do último índice";
const MINOR: &str = "[menor] a.py:9 nome vago | verificar: ler";

fn fx(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sp_revisor")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

fn stat(_: &str, _: &str) -> Result<String, String> {
    Ok(" a.py | 2 +-\n 1 file changed".into())
}

fn fixed_base(_: &str) -> Option<String> {
    Some("master".into())
}

fn failing_stat(_: &str, _: &str) -> Result<String, String> {
    Err("git diff HEAD...HEAD falhou".into())
}

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("proj-algo-2026-11-11.md"), fx("sp.md")).unwrap();
        std::fs::write(dir.path().join("modelos.json"), fx("modelos.json")).unwrap();
        Env { dir }
    }
    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_string_lossy().into_owned()
    }
    fn sp(&self) -> PathBuf {
        self.dir.path().join("proj-algo-2026-11-11.md")
    }
    fn models(&self) -> PathBuf {
        self.dir.path().join("modelos.json")
    }
    fn set_role(&self, role: &str) {
        let text = format!(r#"{{"papeis":{{"revisor":{role}}}}}"#);
        std::fs::write(self.models(), text).unwrap();
    }
}

struct Call {
    argv: Vec<String>,
    input: String,
    cwd: String,
    timeout: Duration,
}

struct Outcome {
    rc: i32,
    out: String,
    err: String,
    calls: Vec<Call>,
}

type Reply = Result<(i32, &'static str, &'static str), RunError>;

fn cli_with(
    e: &Env,
    args: &[&str],
    reply: Reply,
    stat: &dyn Fn(&str, &str) -> Result<String, String>,
) -> Outcome {
    cli_at(e, args, reply, stat, &fixed_base)
}

fn cli_at(
    e: &Env,
    args: &[&str],
    reply: Reply,
    stat: &dyn Fn(&str, &str) -> Result<String, String>,
    main_base: &dyn Fn(&str) -> Option<String>,
) -> Outcome {
    let calls = RefCell::new(vec![]);
    let reply = RefCell::new(Some(reply));
    let run = |argv: &[String], input: &str, cwd: &str, timeout: Duration| {
        calls.borrow_mut().push(Call {
            argv: argv.to_vec(),
            input: input.into(),
            cwd: cwd.into(),
            timeout,
        });
        let (rc, stdout, stderr) = reply.borrow_mut().take().expect("one launch only")?;
        Ok(Saida {
            rc,
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    };
    let ctx = sr::Ctx {
        models: e.models(),
        main_base,
        stat,
        run: &run,
    };
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (String::new(), String::new());
    let rc = sr::execute(&argv, &ctx, &mut out, &mut err);
    Outcome {
        rc,
        out,
        err,
        calls: calls.into_inner(),
    }
}

fn cli(e: &Env, args: &[&str], reply: Reply) -> Outcome {
    cli_with(e, args, reply, &stat)
}

fn review(e: &Env, reply: Reply) -> Outcome {
    let (sp, ach, cwd) = (
        e.path("proj-algo-2026-11-11.md"),
        e.path("a.md"),
        e.path(""),
    );
    cli(e, &["--sp", &sp, "--achados", &ach, "--cwd", &cwd], reply)
}

fn session_of(o: &Outcome) -> String {
    let argv = &o.calls[0].argv;
    let at = argv.iter().position(|x| x == "--session-id").unwrap();
    argv[at + 1].clone()
}

fn review_fails(reply: Reply, rc: i32, reason: &str) -> Outcome {
    let e = Env::new();
    let ach = e.path("a.md");
    std::fs::write(&ach, format!("{FINDING}\n")).unwrap();
    let o = review(&e, reply);
    assert_eq!(o.rc, rc, "{}{}", o.out, o.err);
    assert!(o.err.contains(reason), "{}", o.err);
    assert!(!Path::new(&ach).exists(), "{reason}");
    let left: Vec<_> = std::fs::read_dir(e.dir.path())
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    o
}

#[test]
fn repo_config_pins_the_reviewer() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/.claude/modelos.json");
    let data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let role = &data["papeis"]["revisor"];
    assert_eq!(role["model"], "claude-opus-5-6");
    assert_eq!(role["effort"], "medium");
    assert!(role.get("fallback").is_none());
    assert!(sr::check_config(&path).is_ok());
}

#[test]
fn golden_command() {
    let e = Env::new();
    let cmd = sr::command(&e.models(), "ID").unwrap();
    let want: serde_json::Value = serde_json::from_str(&fx("comando.json")).unwrap();
    assert_eq!(serde_json::json!(cmd), want["cmd"]);
}

#[test]
fn command_is_read_only_and_pinned() {
    let e = Env::new();
    let cmd = sr::command(&e.models(), "ID").unwrap();
    let text = cmd.join(" ");
    assert!(text.contains("--model claude-opus-5-6"));
    assert!(text.contains("--effort medium"));
    for banned in ["--fallback-model", "--bare", "Edit", "Write", "kf sp-"] {
        assert!(!text.contains(banned), "{banned}");
    }
    assert!(!cmd.iter().any(|x| x == "Bash"));
    let denied = cmd.iter().position(|x| x == "--disallowedTools").unwrap();
    assert_eq!(cmd[denied + 1], "Bash(git * --output*)");
}

#[test]
fn wrong_config_is_refused_before_any_launch() {
    for (role, found, expected) in [
        (
            r#"{"model":"claude-fable-5-2","effort":"medium"}"#,
            "claude-fable-5-2",
            "claude-opus-5-6",
        ),
        (
            r#"{"model":"claude-opus-5-6","effort":"low"}"#,
            "'low'",
            "'medium'",
        ),
        (r#"{"model":"claude-opus-5-6"}"#, "effort é ''", "'medium'"),
        (
            r#"{"model":"claude-opus-5-6","effort":"medium","fallback":["claude-fable-5-2"]}"#,
            "claude-fable-5-2",
            "sem fallback",
        ),
    ] {
        let e = Env::new();
        e.set_role(role);
        std::fs::write(e.path("a.md"), "").unwrap();
        let o = review(&e, Ok((0, "VEREDICTO: 0 bloqueantes, 0 menores", "")));
        assert_eq!(o.rc, 2, "{role}");
        assert!(o.calls.is_empty(), "{role}");
        assert!(
            o.err.contains(found) && o.err.contains(expected),
            "{}",
            o.err
        );
        assert!(!Path::new(&e.path("a.md")).exists(), "{role}");
    }
}

#[test]
fn every_level_runs_headless_without_warnings() {
    for level in ["complexo", "simples", "default"] {
        let e = Env::new();
        let text = fx("sp.md").replace("michi_modelo: default", &format!("michi_modelo: {level}"));
        std::fs::write(e.sp(), text).unwrap();
        let o = review(&e, Ok((0, "VEREDICTO: 0 bloqueantes, 0 menores", "")));
        assert_eq!((o.rc, o.err.as_str()), (0, ""), "{level}");
        assert_eq!(o.calls.len(), 1, "{level}");
        assert!(o.calls[0].argv.join(" ").contains("claude-opus-5-6"));
    }
}

#[test]
fn success_saves_the_findings_and_reports_them() {
    let e = Env::new();
    let o = review(
        &e,
        Ok((
            0,
            "Li o diff.\n\n[bloqueante] a.py:3 limite trocado | verificar: teste do último índice\n[menor] a.py:9 nome vago | verificar: ler\n\nVEREDICTO: 1 bloqueantes, 1 menores\n",
            "",
        )),
    );
    assert_eq!(o.rc, 0, "{}", o.err);
    let saved = std::fs::read_to_string(e.path("a.md")).unwrap();
    assert_eq!(saved, format!("{FINDING}\n{MINOR}\n"));
    assert!(o.out.contains(&session_of(&o)), "{}", o.out);
    assert!(o.out.contains("1 bloqueantes, 1 menores"));
    assert!(o.out.contains(&e.path("a.md")));
    let call = &o.calls[0];
    assert_eq!(call.cwd, e.path(""));
    assert_eq!(call.timeout, Duration::from_secs(900));
    assert!(call.input.contains("Fazer X."));
}

#[test]
fn clean_review_leaves_an_empty_file_that_the_cycle_approves() {
    let e = Env::new();
    let o = review(&e, Ok((0, "VEREDICTO: 0 bloqueantes, 0 menores", "")));
    assert_eq!(o.rc, 0, "{}", o.err);
    assert_eq!(std::fs::read_to_string(e.path("a.md")).unwrap(), "");
    let args = [
        "ciclo",
        &e.path("estado.json"),
        "--achados",
        &e.path("a.md"),
    ]
    .map(String::from);
    let (out, err, rc) = kf_quality::auditar::run(&args);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(out.contains("APROVADO"), "{out}");
}

#[test]
fn sessions_are_valid_and_unique() {
    let ids: Vec<String> = (0..2)
        .map(|_| {
            let o = review(
                &Env::new(),
                Ok((0, "VEREDICTO: 0 bloqueantes, 0 menores", "")),
            );
            session_of(&o)
        })
        .collect();
    assert_ne!(ids[0], ids[1]);
    for id in ids {
        let sizes: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(sizes, [8, 4, 4, 4, 12], "{id}");
        assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert_eq!(&id[14..15], "4", "{id}");
        assert!("89ab".contains(&id[19..20]), "{id}");
    }
}

#[test]
fn missing_program_fails() {
    let o = review_fails(
        Err(RunError::Failed("claude: No such file".into())),
        1,
        "claude: No such file",
    );
    assert!(!o.out.contains("sessão"), "{}", o.out);
}

#[test]
fn failures_after_the_start_keep_the_session_id() {
    let cases: [(Reply, i32, &str); 7] = [
        (Ok((1, "", "limite atingido")), 1, "limite atingido"),
        (Ok((1, "erro de login", "")), 1, "erro de login"),
        (Err(RunError::Timeout("x".into())), 3, "excedeu 900s"),
        (Ok((0, " \n", "")), 1, "não escreveu nada"),
        (Ok((0, "Está tudo bem.", "")), 1, "sem veredicto"),
        (
            Ok((0, "VEREDICTO: 1 bloqueantes, 0 menores", "")),
            1,
            "não bate",
        ),
        (
            Ok((
                0,
                "[bloqueante]: a.py partido\nVEREDICTO: 0 bloqueantes, 0 menores",
                "",
            )),
            1,
            "achado malformado",
        ),
    ];
    for (reply, rc, reason) in cases {
        let o = review_fails(reply, rc, reason);
        assert!(o.out.contains(&session_of(&o)), "{reason}: {}", o.out);
    }
}

#[test]
fn a_failed_exit_never_counts_even_with_a_verdict() {
    review_fails(
        Ok((1, "VEREDICTO: 0 bloqueantes, 0 menores", "")),
        1,
        "rc 1",
    );
}

#[test]
fn verdict_must_be_exact_and_last() {
    for bad in [
        "VEREDICTO: 0 bloqueantes, 0 menores\nMais uma nota.",
        "VEREDICTO: 0 bloqueantes, 0 menores.",
        "**VEREDICTO: 0 bloqueantes, 0 menores**",
        "VEREDICTO: +0 bloqueantes, 0 menores",
        "VEREDICTO: <N> bloqueantes, <M> menores",
        "VEREDICTO:  bloqueantes, 0 menores",
    ] {
        assert!(sr::parse_review(bad).is_err(), "{bad}");
    }
    let dashed = "- [bloqueante] a.py:1 x | verificar: y\nVEREDICTO: 1 bloqueantes, 0 menores";
    assert!(sr::parse_review(dashed).is_err());
    let ok = sr::parse_review("nota\n[outra] coisa\nVEREDICTO: 0 bloqueantes, 0 menores\n\n");
    assert_eq!((ok.as_ref().unwrap().blocking, ok.unwrap().minor), (0, 0));
}

#[test]
fn findings_need_a_line_and_a_check() {
    for bad in [
        "[bloqueante] a.py partido",
        "[bloqueante] a.py:3 limite trocado",
        "[bloqueante] limite trocado em a.py | verificar: y",
        "[bloqueante] a.py:3 limite trocado | verificar:",
        "[bloqueante] a.py:3 | verificar: y",
    ] {
        let text = format!("{bad}\nVEREDICTO: 1 bloqueantes, 0 menores");
        let e = sr::parse_review(&text).unwrap_err();
        assert!(e.contains("achado malformado"), "{bad}: {e}");
    }
    for good in [FINDING, "[bloqueante] src/a.rs:3-9 x a | b | verificar: y"] {
        let text = format!("{good}\nVEREDICTO: 1 bloqueantes, 0 menores");
        assert_eq!(sr::parse_review(&text).unwrap().findings, [good]);
    }
}

#[test]
fn golden_prompts() {
    let e = Env::new();
    let stat = " a.py | 2 +-\n 1 file changed";
    let all = sr::prompt(&e.sp(), "master", stat, "codigo", &[]).unwrap();
    assert_eq!(all, fx("prompt.txt"));
    let only = ["a.py".to_string(), "b.py".to_string()];
    let some = sr::prompt(&e.sp(), "main", stat, "ui", &only).unwrap();
    assert_eq!(some, fx("prompt_rever.txt"));
}

#[test]
fn prompt_has_the_sections_the_verdict_and_no_orders_to_run_kf() {
    let e = Env::new();
    let t = sr::prompt(&e.sp(), "master", "a.py | 2 +-", "codigo", &[]).unwrap();
    assert!(t.contains("Fazer X.") && t.contains("X funciona.") && t.contains("só lê."));
    assert!(!t.contains("## 1. Role") && !t.contains("## 6. Seams"));
    assert!(t.contains("Só lês") && t.contains("nunca corrijas"));
    assert!(t.contains(sr::VERDICT_FORMAT) && t.contains(sr::FORMAT));
    assert!(!t.contains("kf sp-") && !t.contains("painel"));
}

#[test]
fn prompt_reviews_a_root_commit_against_the_empty_tree() {
    let e = Env::new();
    let base = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let text = sr::prompt(&e.sp(), base, "x", "codigo", &[]).unwrap();
    assert!(
        text.contains(&format!("git diff {base} HEAD --stat")),
        "{text}"
    );
}

#[test]
fn dry_run_shows_the_command_and_touches_nothing() {
    let e = Env::new();
    let (sp, ach) = (e.path("proj-algo-2026-11-11.md"), e.path("a.md"));
    std::fs::write(&ach, FINDING).unwrap();
    let args = [
        "--sp",
        &sp,
        "--achados",
        &ach,
        "--dry-run",
        "--cwd",
        "/work/dir",
    ];
    let o = cli(&e, &args, Err(RunError::Failed("unused".into())));
    assert_eq!(o.rc, 0, "{}", o.err);
    assert_eq!(o.out, fx("dry_run.txt"));
    assert!(o.calls.is_empty());
    assert_eq!(std::fs::read_to_string(&ach).unwrap(), FINDING);
}

#[test]
fn removed_and_invalid_flags_are_refused_with_the_usage() {
    let e = Env::new();
    let (sp, ach) = (e.path("proj-algo-2026-11-11.md"), e.path("a.md"));
    for bad in [
        &["--inline"][..],
        &["--esperar"],
        &["--backend", "herdr"],
        &["X"],
        &["--checklist", "foo"],
        &["--timeout", "abc"],
        &["--timeout", "0"],
        &["--cwd"],
    ] {
        let mut args = vec!["--sp", &sp, "--achados", &ach];
        std::fs::write(&ach, "").unwrap();
        args.extend_from_slice(bad);
        let o = cli(&e, &args, Err(RunError::Failed("unused".into())));
        assert_eq!(o.rc, 2, "{bad:?}");
        assert!(o.calls.is_empty(), "{bad:?}");
        assert!(!Path::new(&ach).exists(), "{bad:?}");
        if bad[0].starts_with("--inline") || bad[0] == "--esperar" || bad[0] == "--backend" {
            assert!(o.err.contains(&format!("uso: {}", sr::USAGE)), "{}", o.err);
        }
        let (_, hint) = o.err.split_once("correr: kf sp-revisor ").unwrap();
        let hint: Vec<String> = hint.split_whitespace().map(String::from).collect();
        assert!(sr::parse(&hint).is_ok(), "{}", o.err);
    }
}

#[test]
fn missing_arguments_name_the_full_command() {
    let e = Env::new();
    let sp = e.path("proj-algo-2026-11-11.md");
    let unused = || Err(RunError::Failed("unused".into()));
    let args = ["--sp", &sp, "--base", "origin/main", "--cwd", "/a b"];
    let o = cli(&e, &args, unused());
    assert_eq!(o.rc, 2);
    let want =
        format!("kf sp-revisor --sp {sp} --base origin/main --cwd '/a b' --achados <ficheiro>\n");
    assert!(o.err.contains(&want), "{}", o.err);
    let o = cli(&e, &["--achados", "a.md"], unused());
    assert_eq!(o.rc, 2);
    assert!(
        o.err.contains("kf sp-revisor --achados a.md --sp <SP.md>"),
        "{}",
        o.err
    );
}

#[test]
fn suggestions_replace_what_was_wrong() {
    let e = Env::new();
    let (sp, ach) = (e.path("proj-algo-2026-11-11.md"), e.path("a.md"));
    let unused = || Err(RunError::Failed("unused".into()));
    let o = cli(&e, &["--sp", "nope.md", "--achados", &ach], unused());
    assert_eq!(o.rc, 1);
    assert!(o.err.contains("--sp <SP.md>"), "{}", o.err);
    let args = [
        "--sp",
        &sp,
        "--achados",
        &ach,
        "--cwd",
        "/nope/x",
        "--base",
        "HEAD",
    ];
    let o = cli_with(&e, &args, unused(), &failing_stat);
    assert_eq!(o.rc, 1);
    assert!(o.err.contains("--cwd <dir> --base HEAD"), "{}", o.err);
    let args = ["--sp", &sp, "--achados", &ach, "--base", ""];
    let o = cli_with(&e, &args, unused(), &failing_stat);
    assert!(o.err.contains("--base <ramo>"), "{}", o.err);
}

#[test]
fn timeout_suggests_more_time_and_quotes_paths() {
    let e = Env::new();
    std::fs::create_dir_all(e.path("a b")).unwrap();
    let sp = e.path("a b/proj-algo-2026-11-11.md");
    std::fs::copy(e.sp(), &sp).unwrap();
    let ach = e.path("a.md");
    let args = [
        "--sp",
        &sp,
        "--achados",
        &ach,
        "--timeout",
        "10",
        "--timeout",
        "600",
    ];
    let o = cli(&e, &args, Err(RunError::Timeout("x".into())));
    assert_eq!(o.rc, sr::RC_TIMEOUT);
    assert_eq!(o.calls[0].timeout, Duration::from_secs(600));
    assert!(o.err.contains("excedeu 600s"), "{}", o.err);
    assert!(
        o.err.contains(&format!(
            "--sp '{sp}' --achados {ach} --timeout 10 --timeout 1200"
        )),
        "{}",
        o.err
    );
}

#[test]
fn a_missing_findings_folder_fails_before_the_review_is_paid() {
    let e = Env::new();
    let (sp, ach) = (e.path("proj-algo-2026-11-11.md"), e.path("nope/a.md"));
    let o = cli(
        &e,
        &["--sp", &sp, "--achados", &ach],
        Err(RunError::Failed("unused".into())),
    );
    assert_eq!(o.rc, 1);
    assert!(o.calls.is_empty());
    assert!(o.err.contains("pasta inexistente"), "{}", o.err);
}

#[test]
fn only_a_findings_file_is_ever_deleted() {
    let e = Env::new();
    let sp = e.path("proj-algo-2026-11-11.md");
    let unused = || Err(RunError::Failed("unused".into()));
    for args in [
        &["--sp", &sp, "--achados", &sp][..],
        &["--sp", &sp, "--achados", &sp, "--inline"],
        &["--achados", &sp],
    ] {
        let o = cli(&e, args, unused());
        assert_eq!(o.rc, 2, "{}", o.err);
        assert!(o.calls.is_empty());
        assert!(o.err.contains("não é um ficheiro de achados"), "{}", o.err);
        assert_eq!(std::fs::read_to_string(&sp).unwrap(), fx("sp.md"));
    }
}

#[test]
fn a_repeated_flag_uses_the_last_value_everywhere() {
    let e = Env::new();
    let (a, b) = (e.path("a.md"), e.path("b.md"));
    std::fs::write(&a, "").unwrap();
    std::fs::write(&b, "").unwrap();
    let args = ["--achados", &a, "--achados", &b, "--inline"];
    let o = cli(&e, &args, Err(RunError::Failed("unused".into())));
    assert_eq!(o.rc, 2);
    assert!(Path::new(&a).exists() && !Path::new(&b).exists());
    assert!(o.err.contains(&format!("--achados {b}")), "{}", o.err);
}

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {err}");
}

fn repo(e: &Env, branch: &str) -> PathBuf {
    let dir = e.dir.path().join("repo");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", branch]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
    dir
}

fn use_dev(repo: &Path) {
    let text = r#"{"desenvolvimento":{"metodo":"worktree-pr","ramo_principal":"dev"}}"#;
    std::fs::write(repo.join("kaizen.config.json"), text).unwrap();
}

fn in_repo(e: &Env, cwd: &Path, extra: &[&str]) -> Outcome {
    let (sp, ach) = (e.path("proj-algo-2026-11-11.md"), e.path("a.md"));
    let cwd = cwd.to_string_lossy();
    let mut args = vec!["--sp", &sp, "--achados", &ach, "--cwd", &cwd];
    args.extend_from_slice(extra);
    let reply = Err(RunError::Failed("unused".into()));
    cli_at(e, &args, reply, &stat, &sr::main_base)
}

fn assert_base(o: &Outcome, base: &str) {
    assert_eq!(o.rc, 0, "{}", o.err);
    let want = format!("`git diff {base}...HEAD`");
    assert!(o.out.contains(&want), "{want}: {}", o.out);
}

#[test]
fn default_base_is_the_only_main_branch_of_the_repo() {
    for branch in ["main", "master"] {
        let e = Env::new();
        let dir = repo(&e, branch);
        assert_base(&in_repo(&e, &dir, &["--dry-run"]), branch);
    }
}

#[test]
fn default_base_follows_the_configured_main_branch() {
    let e = Env::new();
    let dir = repo(&e, "main");
    use_dev(&dir);
    assert_base(&in_repo(&e, &dir, &["--dry-run"]), "dev");
}

#[test]
fn an_explicit_base_wins_over_the_config_and_the_branches() {
    let e = Env::new();
    let dir = repo(&e, "main");
    let args = ["--dry-run", "--base", "other"];
    assert_base(&in_repo(&e, &dir, &args), "other");
    use_dev(&dir);
    assert_base(&in_repo(&e, &dir, &args), "other");
}

#[test]
fn a_linked_worktree_uses_the_config_of_the_main_checkout() {
    let e = Env::new();
    let dir = repo(&e, "main");
    let linked = e.dir.path().join("linked");
    let path = linked.to_string_lossy();
    git(&dir, &["worktree", "add", "-q", "-b", "topic", &path]);
    use_dev(&dir);
    assert!(!linked.join("kaizen.config.json").exists());
    assert_base(&in_repo(&e, &linked, &["--dry-run"]), "dev");
}

#[test]
fn without_a_main_branch_the_base_is_asked_for_and_nothing_is_launched() {
    let e = Env::new();
    let dir = repo(&e, "trunk");
    let o = in_repo(&e, &dir, &[]);
    assert_eq!(o.rc, sr::RC_USAGE, "{}", o.err);
    let (reason, hint) = o.err.split_once("correr: ").unwrap();
    assert!(reason.contains("--base"), "{reason}");
    assert!(hint.contains("--base <ramo>"), "{hint}");
    assert!(o.calls.is_empty());
}

#[test]
fn a_missing_folder_without_base_asks_for_the_folder() {
    let e = Env::new();
    let o = in_repo(&e, Path::new("/nope/x"), &[]);
    assert_eq!(o.rc, sr::RC_USAGE, "{}", o.err);
    assert!(o.err.contains("--cwd <dir>"), "{}", o.err);
    assert!(!o.err.contains("--base <ramo>"), "{}", o.err);
    assert!(o.calls.is_empty());
}
