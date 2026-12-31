#![cfg(test)]
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run_hook_full(args: &[&str], envs: &[(&str, &str)], stdin: &str) -> (i32, String, String) {
    let loops = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kf"));
    cmd.env(
        "KF_ERRLOG",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
    );
    cmd.env_remove("KF_ROOT")
        .env_remove("KF_GUARD")
        .env_remove("KF_PHASE_GUARD")
        .env("SB_LOOPS_DIR", loops.path())
        .env("HOME", loops.path())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn run_hook(args: &[&str], envs: &[(&str, &str)], stdin: &str) -> (i32, String) {
    let (rc, _, err) = run_hook_full(args, envs, stdin);
    (rc, err)
}

fn temp_repo(label: &str) -> std::path::PathBuf {
    let dir = kf_test::scratch(&format!("hooks-exit-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn guard_blocks_force_push_with_rc_2() {
    let dir = temp_repo("guard");
    let payload = r#"{"tool_name":"Bash","tool_input":{"command":"git push --force origin main"}}"#;
    let (rc, err) = run_hook(
        &["guard"],
        &[
            ("KF_GUARD", "enforce"),
            ("CLAUDE_PROJECT_DIR", dir.to_str().unwrap()),
        ],
        payload,
    );
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("force-push"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn guard_allows_harmless_command_with_rc_0() {
    let dir = temp_repo("guard-ok");
    let payload = r#"{"tool_name":"Bash","tool_input":{"command":"ls"}}"#;
    let (rc, _) = run_hook(
        &["guard"],
        &[
            ("KF_GUARD", "enforce"),
            ("CLAUDE_PROJECT_DIR", dir.to_str().unwrap()),
        ],
        payload,
    );
    assert_eq!(rc, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sp_validate_hook_blocks_invalid_sp_with_rc_2() {
    let dir = temp_repo("spv");
    let sp_dir = dir.join("knowledge/x/sp/TODO");
    std::fs::create_dir_all(&sp_dir).unwrap();
    let file = sp_dir.join("a.md");
    std::fs::write(&file, "---\nstatus: TODO\n---\nx\n").unwrap();
    let payload = format!(r#"{{"tool_input":{{"file_path":"{}"}}}}"#, file.display());
    let (rc, err) = run_hook(&["sp-validate-hook"], &[], &payload);
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("a.md"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sp_validate_hook_ignores_unrelated_file_with_rc_0() {
    let payload = r#"{"tool_input":{"file_path":"/tmp/not-an-sp.txt"}}"#;
    assert_eq!(run_hook(&["sp-validate-hook"], &[], payload).0, 0);
}

fn phase_repo(label: &str, phase: &str) -> std::path::PathBuf {
    let dir = temp_repo(label);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/agent/demo\n").unwrap();
    std::fs::create_dir_all(dir.join(".kaizen/estado")).unwrap();
    std::fs::write(
        dir.join(".kaizen/estado/demo.json"),
        format!(r#"{{"slug":"demo","fase":"{phase}","interrompido":false}}"#),
    )
    .unwrap();
    dir
}

fn phase_payload(dir: &Path) -> String {
    format!(
        r#"{{"tool_name":"Write","cwd":"{0}","tool_input":{{"file_path":"{0}/src/lib.rs"}}}}"#,
        dir.display()
    )
}

#[test]
fn phase_guard_blocks_code_write_in_dr_phase_with_rc_2() {
    let dir = phase_repo("phase", "dr");
    let (rc, err) = run_hook(
        &["phase-guard"],
        &[("KF_PHASE_GUARD", "enforce")],
        &phase_payload(&dir),
    );
    assert_eq!(rc, 2, "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn phase_guard_shadow_never_blocks() {
    let dir = phase_repo("phase-shadow", "dr");
    let log = dir.join("durable.log");
    let (rc, _) = run_hook(
        &["phase-guard"],
        &[
            ("KF_PHASE_GUARD", "shadow"),
            ("KF_PHASE_GUARD_LOG", log.to_str().unwrap()),
        ],
        &phase_payload(&dir),
    );
    assert_eq!(rc, 0);
    assert!(std::fs::read_to_string(&log)
        .unwrap()
        .contains("shadow\tdr"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ask_loop_block_denies_through_json_with_rc_0() {
    let dir = temp_repo("loop");
    std::fs::write(
        dir.join("demo.json"),
        r#"{"fim":99999999999,"sessao":"s1","pid":0}"#,
    )
    .unwrap();
    let envs = [("SB_LOOPS_DIR", dir.to_str().unwrap())];
    let (rc, out, _) = run_hook_full(
        &["ask-loop-block"],
        &envs,
        r#"{"session_id":"s1","tool_name":"AskUserQuestion"}"#,
    );
    assert_eq!(rc, 0);
    assert!(out.contains(r#""permissionDecision": "deny""#), "{out}");
    let (rc, out, _) = run_hook_full(
        &["ask-loop-block"],
        &envs,
        r#"{"session_id":"other","tool_name":"AskUserQuestion"}"#,
    );
    assert_eq!((rc, out.trim()), (0, ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sp_close_guard_lets_the_agent_use_a_waiver() {
    let payload = r#"{"tool_name":"Bash","tool_input":{"command":"kf sp-fechar no-such-slug-zzz --sem-fases why"}}"#;
    let (rc, err) = run_hook(&["sp-close-guard"], &[], payload);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("waiver"), "{err}");
}

#[test]
fn sp_close_guard_ignores_unrelated_command() {
    let payload = r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#;
    let (rc, err) = run_hook(&["sp-close-guard"], &[], payload);
    assert_eq!(rc, 0, "{err}");
}

fn journal_da(root: &Path, central: &Path, slug: &str) -> (i32, String) {
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_kf"))
            .env(
                "KF_ERRLOG",
                concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
            )
            .current_dir(root)
            .env("KF_SP_ROOT", central)
            .env_remove("KF_ROOT")
            .arg("sp-journal")
            .args(args)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    for phase in ["dr", "grill", "dp"] {
        let (rc, err) = run(&[
            "skip", "--slug", slug, "--fase", phase, "--passo", phase, "--motivo", "test",
        ]);
        assert_eq!(rc, 0, "{err}");
    }
    run(&["passo", "--slug", slug, "--fase", "da", "--passo", "da"])
}

fn cuts_fixture(modo: &str, plan_tail: Option<&str>) -> (tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let central = tempfile::tempdir().unwrap();
    let dir = central.path().join("proj/TODO");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("proj-cuts-2026-12-20.md"),
        format!("---\nstatus: TODO\nslug: proj-cuts-2026-12-20\nproject: proj\nmodo: {modo}\ncreated: 2026-12-20T00:00:00Z\ndate: 2026-12-28\n---\n# x\n"),
    )
    .unwrap();
    if let Some(tail) = plan_tail {
        let plans = root.path().join("knowledge/projects/proj/plans/_approved");
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::write(
            plans.join("_PLAN_1.md"),
            format!("---\nstatus: APPROVED\n---\n# proj-cuts-2026-12-20\n## Risks\nx\n## Out of Scope\ny\n{tail}"),
        )
        .unwrap();
    }
    (root, central)
}

#[test]
fn da_in_auto_mode_without_cuts_is_refused_with_rc_1() {
    let (root, central) = cuts_fixture("auto", Some(""));
    let (rc, err) = journal_da(root.path(), central.path(), "proj-cuts-2026-12-20");
    assert_eq!(rc, 1, "{err}");
    assert!(
        err.contains("_PLAN_1.md") && err.contains("Cortes"),
        "{err}"
    );
}

#[test]
fn da_in_auto_mode_without_any_plan_is_refused_with_rc_1() {
    let (root, central) = cuts_fixture("auto", None);
    let (rc, err) = journal_da(root.path(), central.path(), "proj-cuts-2026-12-20");
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("lists no cuts"), "{err}");
}

#[test]
fn da_in_manual_mode_without_cuts_only_warns() {
    let (root, central) = cuts_fixture("manual", Some(""));
    let (rc, err) = journal_da(root.path(), central.path(), "proj-cuts-2026-12-20");
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("Cortes"), "{err}");
}

#[test]
fn da_with_cuts_or_nenhum_passes_in_auto_mode() {
    for cuts in [
        "## Cortes\n- fase extra\n",
        "## Cortes\n- nenhum: nada a cortar\n",
    ] {
        let (root, central) = cuts_fixture("auto", Some(cuts));
        let (rc, err) = journal_da(root.path(), central.path(), "proj-cuts-2026-12-20");
        assert_eq!(rc, 0, "{err}");
    }
}

#[test]
fn ask_guard_message_com_pergunta_bloqueia_rc_1() {
    let (rc, out, err) = run_hook_full(
        &["ask-guard", "--message", "queres que eu faca X?", "--json"],
        &[],
        "",
    );
    assert_eq!(rc, 1, "{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], serde_json::json!(false));
    let next = v["next"].as_str().unwrap();
    assert!(next.lines().count() <= 1, "{next}");
    assert!(!v["reason"].as_str().unwrap().is_empty());
}

#[test]
fn ask_guard_message_sem_pergunta_ok_rc_0() {
    let (rc, out, err) = run_hook_full(
        &[
            "ask-guard",
            "--message",
            "corri os testes e passaram todos",
            "--json",
        ],
        &[],
        "",
    );
    assert_eq!(rc, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], serde_json::json!(true));
}

#[test]
fn ask_guard_sem_args_diretos_da_uso_rc_2() {
    let (rc, _, err) = run_hook_full(&["ask-guard", "--json"], &[], "");
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("--message"), "{err}");
}

#[test]
fn ask_guard_stdin_alias_mantem_bloqueio_com_rc_0() {
    let (rc, out, err) = run_hook_full(
        &["ask-guard"],
        &[],
        r#"{"last_assistant_message":"queres que eu faca X?"}"#,
    );
    assert_eq!(rc, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["decision"], serde_json::json!("block"));
}

#[test]
fn ask_guard_stdin_alias_sem_pergunta_ok() {
    let (rc, out, err) = run_hook_full(
        &["ask-guard"],
        &[],
        r#"{"last_assistant_message":"corri os testes e passaram todos"}"#,
    );
    assert_eq!(rc, 0, "{err}");
    assert!(out.trim().is_empty(), "{out}");
}

#[test]
fn ask_guard_help_mostra_uso_novo() {
    let (rc, out, err) = run_hook_full(&["ask-guard", "--help"], &[], "");
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("--message"), "{out}");
    assert!(out.contains("--json"), "{out}");
}

#[test]
fn sp_validate_hook_help_mostra_uso_novo() {
    let (rc, out, err) = run_hook_full(&["sp-validate-hook", "--help"], &[], "");
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("sp-validate"), "{out}");
    assert!(out.to_lowercase().contains("deprecat"), "{out}");
}

#[test]
fn skills_mirror_warns_only_when_the_mirror_diverges() {
    let repo = tempfile::tempdir().unwrap();
    let core = repo.path().join("core/skills/x");
    let mirror = repo.path().join(".claude/skills/x");
    std::fs::create_dir_all(&core).unwrap();
    std::fs::create_dir_all(&mirror).unwrap();
    std::fs::write(core.join("SKILL.md"), "new\n").unwrap();
    std::fs::write(mirror.join("SKILL.md"), "old\n").unwrap();
    let payload =
        serde_json::json!({"tool_input": {"file_path": core.join("SKILL.md")}}).to_string();
    let (rc, err) = run_hook(&["skills-mirror"], &[], &payload);
    assert_eq!(rc, 2);
    assert!(err.contains(".claude/skills/x/SKILL.md"), "{err}");
    std::fs::write(mirror.join("SKILL.md"), "new\n").unwrap();
    assert_eq!(run_hook(&["skills-mirror"], &[], &payload).0, 0);
}

#[test]
fn da_on_a_new_sp_needs_the_three_steps_even_with_a_plan() {
    let answered = "## Cortes\n- requisitos: a (dono: B)\n- eliminado: c\n- simplificado: d\n";
    for (body, expected) in [
        (answered.to_string(), 0),
        (answered.replace("- eliminado: c\n", ""), 1),
    ] {
        let (root, central) = cuts_fixture("auto", Some("## Cortes\n- extra\n"));
        let path = central.path().join("proj/TODO/proj-cuts-2026-12-20.md");
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text.replace("date: 2026-12-28", "date: 2030-01-01") + &body;
        std::fs::write(&path, text).unwrap();
        let (rc, err) = journal_da(root.path(), central.path(), "proj-cuts-2026-12-20");
        assert_eq!(rc, expected, "{err}");
        assert_eq!(err.contains("- eliminado:"), expected == 1, "{err}");
    }
}
