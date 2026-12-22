use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Env {
    root: tempfile::TempDir,
}

impl Env {
    fn new() -> Self {
        Env {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
        c.args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.path())
            .env("KF_QUESTION_DIR", self.root.path().join("questions"))
            .env("SB_LOOPS_DIR", self.root.path().join("loops"))
            .current_dir(self.root.path());
        c
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        finish(self.command(args), "")
    }

    fn own_loop(&self, session: &str) {
        let dir = self.root.path().join("loops");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("sp-loop.json"),
            format!(r#"{{"skill":"sp-loop","fim":99999999999,"sessao":"{session}"}}"#),
        )
        .unwrap();
    }
}

fn finish(mut c: Command, stdin: &str) -> (i32, String, String) {
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const ASK: &[&str] = &[
    "perguntar",
    "--pergunta",
    "Avançar?",
    "--opcao",
    "Sim",
    "--opcao",
    "Não",
];

fn ask<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut v: Vec<&'a str> = ASK.to_vec();
    v.extend_from_slice(extra);
    v
}

#[test]
fn ask_prints_decision_block_with_recommended_first_and_registers_pending() {
    let e = Env::new();
    let (rc, out, err) = e.run(&ask(&["--recomendada", "Não"]));
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("Avançar?"), "{out}");
    assert!(out.contains("1) Não (recomendada)"), "{out}");
    assert!(out.contains("2) Sim"), "{out}");
    assert!(out.contains("kf resposta"), "{out}");
    let (rc, out, _) = e.run(&["resposta", "--listar"]);
    assert_eq!(rc, 0);
    assert!(out.contains("Avançar?"), "{out}");
}

#[test]
fn answer_by_number_is_recorded_and_readable() {
    let e = Env::new();
    e.run(&ask(&["--recomendada", "Não"]));
    let (rc, out, err) = e.run(&["resposta", "2"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("resposta: Sim"), "{out}");
    let (rc, out, _) = e.run(&["resposta", "--ler"]);
    assert_eq!(rc, 0);
    assert!(out.contains("resposta: Sim (origem: utilizador)"), "{out}");
    let (_, out, _) = e.run(&["resposta", "--listar"]);
    assert!(!out.contains("Avançar?"), "{out}");
}

#[test]
fn free_text_answer_is_kept() {
    let e = Env::new();
    e.run(&ask(&[]));
    let (rc, out, _) = e.run(&["resposta", "só depois do CI"]);
    assert_eq!(rc, 0);
    assert!(out.contains("resposta: só depois do CI"), "{out}");
}

#[test]
fn reading_a_pending_question_returns_rc_1() {
    let e = Env::new();
    e.run(&ask(&[]));
    let (rc, out, _) = e.run(&["resposta", "--ler"]);
    assert_eq!(rc, 1);
    assert!(out.contains("pendente"), "{out}");
}

#[test]
fn several_pending_questions_require_an_id() {
    let e = Env::new();
    let (_, first, _) = e.run(&ask(&[]));
    e.run(&ask(&[]));
    let (rc, _, err) = e.run(&["resposta", "Sim"]);
    assert_eq!(rc, 2);
    assert!(err.contains("--id"), "{err}");
    let id = first
        .lines()
        .find_map(|l| l.strip_prefix("id: "))
        .unwrap()
        .to_string();
    let (rc, _, err) = e.run(&["resposta", "Sim", "--id", &id]);
    assert_eq!(rc, 0, "{err}");
}

#[test]
fn expired_timeout_counts_as_consent_to_the_default() {
    let e = Env::new();
    e.run(&ask(&["--default", "Sim", "--timeout", "1"]));
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let (rc, out, _) = e.run(&["resposta", "--ler"]);
    assert_eq!(rc, 0);
    assert!(out.contains("resposta: Sim (origem: timeout)"), "{out}");
}

#[test]
fn waiting_returns_the_default_when_the_timeout_expires() {
    let e = Env::new();
    let (rc, out, err) = e.run(&ask(&["--default", "Não", "--timeout", "1", "--esperar"]));
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("resposta: Não (origem: timeout)"), "{out}");
}

#[test]
fn zero_ask_timeout_env_disables_expiry() {
    let e = Env::new();
    let mut c = e.command(&ask(&["--default", "Sim", "--timeout", "1"]));
    c.env("ASK_TIMEOUT_S", "0");
    finish(c, "");
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let (rc, _, _) = e.run(&["resposta", "--ler"]);
    assert_eq!(rc, 1);
}

#[test]
fn inside_an_owned_loop_the_default_is_returned_without_blocking() {
    let e = Env::new();
    e.own_loop("session-a");
    let mut c = e.command(&ask(&["--default", "Não", "--esperar"]));
    c.env("CLAUDE_CODE_SESSION_ID", "session-a");
    let (rc, out, err) = finish(c, "");
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("resposta: Não (origem: loop)"), "{out}");
}

#[test]
fn auto_mode_uses_the_recommended_option_as_default() {
    let e = Env::new();
    let (rc, out, _) = e.run(&ask(&["--recomendada", "Sim", "--auto"]));
    assert_eq!(rc, 0);
    assert!(out.contains("resposta: Sim (origem: auto)"), "{out}");
}

#[test]
fn auto_mode_without_default_is_blocked() {
    let e = Env::new();
    let (rc, _, err) = e.run(&ask(&["--auto"]));
    assert_eq!(rc, 3);
    assert!(err.contains("--default"), "{err}");
}

#[test]
fn invalid_requests_are_rejected() {
    let e = Env::new();
    let (rc, _, _) = e.run(&["perguntar", "--pergunta", "Q?", "--opcao", "A"]);
    assert_eq!(rc, 2);
    let (rc, _, _) = e.run(&ask(&["--default", "Talvez"]));
    assert_eq!(rc, 2);
    let (rc, _, _) = e.run(&ask(&["--timeout", "5"]));
    assert_eq!(rc, 2);
    let (rc, _, _) = e.run(&["resposta", "Sim"]);
    assert_eq!(rc, 2);
}

#[test]
fn multiple_choice_never_expires_and_maps_each_number() {
    let e = Env::new();
    let (rc, _, _) = e.run(&ask(&["--multipla", "--default", "Sim", "--timeout", "1"]));
    assert_eq!(rc, 2);
    e.run(&ask(&["--multipla"]));
    let (_, out, _) = e.run(&["resposta", "1,2"]);
    assert!(out.contains("resposta: Sim, Não"), "{out}");
}

#[test]
fn ask_timeout_pre_ignores_events_without_a_pane() {
    let e = Env::new();
    let (rc, out, _) = finish(
        e.command(&["ask-timeout", "pre"]),
        r#"{"tool_use_id":"t1","tool_input":{"questions":[{"question":"Q?","options":[{"label":"A"}]}]}}"#,
    );
    assert_eq!((rc, out.trim()), (0, ""));
}

#[test]
fn ask_timeout_post_writes_the_answered_mark() {
    let e = Env::new();
    let (rc, _, _) = finish(
        e.command(&["ask-timeout", "post"]),
        r#"{"tool_use_id":"t1"}"#,
    );
    assert_eq!(rc, 0);
    let mark: PathBuf = e.root.path().join(".claude/ask-timeout/t1.done");
    assert!(mark.exists());
}

#[test]
fn michi_decision_flow_runs_on_a_null_harness_with_kf_only() {
    let e = Env::new();
    let (rc, block, _) = e.run(&[
        "perguntar",
        "--pergunta",
        "Aprovas o plano?",
        "--opcao",
        "Sim",
        "--opcao",
        "Ajustar",
        "--recomendada",
        "Sim",
    ]);
    assert_eq!(rc, 0);
    assert!(block.contains("1) Sim (recomendada)"), "{block}");
    assert_eq!(e.run(&["resposta", "--ler"]).0, 1);
    assert_eq!(e.run(&["resposta", "1"]).0, 0);
    let (rc, out, _) = e.run(&["resposta", "--ler"]);
    assert_eq!(rc, 0);
    assert!(out.contains("resposta: Sim"), "{out}");
}

#[test]
fn only_adapters_name_the_claude_question_tool_in_core() {
    let core = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let mut stack = vec![core.join("skills"), core.join("commands")];
    let mut offenders = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if !path.to_string_lossy().contains("adapter")
                && std::fs::read_to_string(&path)
                    .unwrap_or_default()
                    .contains("AskUserQuestion")
            {
                offenders.push(path);
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}
