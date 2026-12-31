#![cfg(test)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kf-ctx-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".claude")).unwrap();
    dir
}

fn guard(dir: &Path, envs: &[(&str, &str)], args: &[&str], stdin: &str) -> (String, i32) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kf"));
    cmd.arg("context-guard")
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("SB_VAULT_ROOT", dir)
        .env("KF_VAULT_ROOT", dir)
        .env_remove("KF_CONTEXT_LIMIT")
        .env_remove("CLAUDE_CONTEXT_LIMIT")
        .env_remove("KF_STATE_DIR")
        .env_remove("KF_MODELOS_JSON")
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
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        out.status.code().unwrap(),
    )
}

fn class(out: &str) -> String {
    out.split(' ').nth(1).unwrap_or_default().to_string()
}

#[test]
fn transcript_tokens_stdin_and_estimate_agree_at_thresholds() {
    let dir = sandbox("agree");
    for (tokens, expected) in [(1_000, "ok"), (90_000, "aviso"), (100_000, "limite")] {
        let n = tokens.to_string();
        let transcript = dir.join("t.jsonl");
        std::fs::write(
            &transcript,
            format!("{{\"type\":\"assistant\",\"message\":{{\"usage\":{{\"input_tokens\":{tokens}}}}}}}\n"),
        )
        .unwrap();
        let touched = dir.join("touched.txt");
        std::fs::write(&touched, "x".repeat(tokens * 4)).unwrap();
        let runs = [
            guard(
                &dir,
                &[],
                &[
                    "--transcript",
                    transcript.to_str().unwrap(),
                    "--limite",
                    "100000",
                ],
                "",
            ),
            guard(&dir, &[], &["--tokens", &n, "--limite", "100000"], ""),
            guard(
                &dir,
                &[],
                &["--stdin-json", "--limite", "100000"],
                &format!("{{\"tokens\":{tokens}}}"),
            ),
            guard(
                &dir,
                &[],
                &[
                    "--estimar",
                    "--ficheiro",
                    touched.to_str().unwrap(),
                    "--limite",
                    "100000",
                ],
                "",
            ),
        ];
        for (out, rc) in &runs {
            assert_eq!((class(out).as_str(), *rc), (expected, 0), "{tokens}: {out}");
        }
        assert!(runs[3].0.ends_with(" estimado"), "{}", runs[3].0);
    }
}

#[test]
fn stdin_json_without_tokens_is_a_usage_error() {
    let dir = sandbox("stdin");
    assert_eq!(guard(&dir, &[], &["--stdin-json"], "{}").1, 2);
    assert_eq!(guard(&dir, &[], &["--stdin-json"], "nope").1, 2);
}

#[test]
fn estimate_without_data_fails_instead_of_reporting_zero() {
    let dir = sandbox("empty");
    assert_eq!(guard(&dir, &[], &["--estimar"], "").1, 1);
}

#[test]
fn estimate_reads_the_latest_session_journal() {
    let dir = sandbox("journal");
    let state = dir.join("state").display().to_string();
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(dir.join("state/demo.journal.jsonl"), "x".repeat(400)).unwrap();
    let (out, rc) = guard(
        &dir,
        &[("KF_STATE_DIR", state.as_str())],
        &["--estimar", "--slug", "demo"],
        "",
    );
    assert_eq!((out.as_str(), rc), ("100 ok estimado", 0));
}

#[test]
fn limit_comes_from_flag_then_env_then_config_then_default() {
    let dir = sandbox("limit");
    let args = ["--tokens", "60000"];
    assert_eq!(class(&guard(&dir, &[], &args, "").0), "ok");
    std::fs::write(
        dir.join(".claude/modelos.json"),
        "{\"context\":{\"limit\":50000}}",
    )
    .unwrap();
    assert_eq!(class(&guard(&dir, &[], &args, "").0), "limite");
    let env = [("KF_CONTEXT_LIMIT", "200000")];
    assert_eq!(class(&guard(&dir, &env, &args, "").0), "ok");
    let flagged = ["--tokens", "60000", "--limite", "60000"];
    assert_eq!(class(&guard(&dir, &env, &flagged, "").0), "limite");
}

#[test]
fn precompact_gives_the_same_handoff_by_hand_and_from_a_script() {
    let dir = sandbox("precompact");
    let doing = dir.join("x/sp/demo/Doing");
    std::fs::create_dir_all(&doing).unwrap();
    std::fs::write(
        doing.join("demo.md"),
        "---\nstatus: Doing\nslug: demo\n---\n# SP\n\n## Progresso\n\nFase: da\nPróximo passo: kf gate\n",
    )
    .unwrap();
    let kf = env!("CARGO_BIN_EXE_kf");
    let body = |mut cmd: Command| {
        let out = cmd
            .current_dir(&dir)
            .env("HOME", &dir)
            .env("SB_VAULT_ROOT", &dir)
            .env("KF_VAULT_ROOT", &dir)
            .env_remove("KF_STATE_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let path = String::from_utf8(out.stdout).unwrap();
        let text = std::fs::read_to_string(path.trim()).unwrap();
        std::fs::remove_file(path.trim()).unwrap();
        text.lines()
            .filter(|l| !l.starts_with("created:") && !l.starts_with("# Handoff"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let args = ["handoff", "--precompact", "--slug", "demo"];
    let mut by_hand = Command::new(kf);
    by_hand.args(args);
    let mut script = Command::new("sh");
    script.args(["-c", "\"$0\" \"$@\"", kf]).args(args);
    let first = body(by_hand);
    assert!(first.contains("**SP**: demo"), "{first}");
    assert_eq!(first, body(script));
}
