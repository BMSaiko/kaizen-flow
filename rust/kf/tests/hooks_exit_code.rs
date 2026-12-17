use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run_hook_full(args: &[&str], envs: &[(&str, &str)], stdin: &str) -> (i32, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kf"));
    cmd.env_remove("KF_ROOT")
        .env_remove("KF_GUARD")
        .env_remove("KF_PHASE_GUARD")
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
    let dir = std::env::temp_dir().join(format!("hooks-exit-{}-{label}", std::process::id()));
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
fn sp_close_guard_blocks_waiver_with_rc_2() {
    let payload =
        r#"{"tool_name":"Bash","tool_input":{"command":"kf sp-fechar demo --sem-fases"}}"#;
    let (rc, err) = run_hook(&["sp-close-guard"], &[], payload);
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("--sem-fases"), "{err}");
}

#[test]
fn sp_close_guard_ignores_unrelated_command() {
    let payload = r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#;
    let (rc, err) = run_hook(&["sp-close-guard"], &[], payload);
    assert_eq!(rc, 0, "{err}");
}
