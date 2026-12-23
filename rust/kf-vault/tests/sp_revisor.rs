use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use kf_orq::pane_backend::{Backend, Result as BResult};
use kf_sp::panel_state as pe;
use kf_vault::cmd::handoff_pane::{HandoffError, Io, Res};
use kf_vault::cmd::sp_revisor as sr;

const SCRIPTS: &str = "/v/scripts";

fn fx(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sp_revisor")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

fn golden(name: &str) -> String {
    fx(name).replace("<SCRIPTS>", SCRIPTS)
}

fn stat(_: &str, _: &str) -> std::result::Result<String, String> {
    Ok(" a.py | 2 +-\n 1 file changed".into())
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
    fn sp(&self) -> PathBuf {
        self.dir.path().join("proj-algo-2026-11-11.md")
    }
    fn models(&self) -> PathBuf {
        self.dir.path().join("modelos.json")
    }
    fn root(&self) -> PathBuf {
        self.dir.path().join("estado")
    }
}

#[derive(Default)]
struct Fake {
    opened: RefCell<Vec<(Vec<String>, String)>>,
    titles: RefCell<BTreeMap<String, String>>,
    sent: RefCell<Vec<String>>,
    send_ok: bool,
    named: &'static str,
    state_err: bool,
    alive: bool,
}

impl Backend for Fake {
    fn name(&self) -> &'static str {
        if self.named.is_empty() {
            "fake"
        } else {
            self.named
        }
    }
    fn open(&self, cmd: &[String], cwd: &str, _: Option<&str>) -> BResult<String> {
        self.opened
            .borrow_mut()
            .push((cmd.to_vec(), cwd.to_string()));
        Ok("p1".into())
    }
    fn list(&self) -> BResult<BTreeMap<String, Option<String>>> {
        Ok(BTreeMap::new())
    }
    fn close(&self, _: &str) -> BResult<bool> {
        Ok(true)
    }
    fn screen(&self, _: &str) -> String {
        String::new()
    }
    fn send(&self, _: &str, text: &str) -> BResult<bool> {
        self.sent.borrow_mut().push(text.to_string());
        Ok(self.send_ok)
    }
    fn state(&self, id: &str) -> BResult<&'static str> {
        if self.state_err {
            Err(kf_orq::pane_backend::BackendError(
                "backend instável".into(),
            ))
        } else if self.alive {
            Ok("alive")
        } else {
            Ok(if self.list()?.contains_key(id) {
                "alive"
            } else {
                "dead"
            })
        }
    }
    fn title(&self, id: &str, text: &str) -> BResult<bool> {
        self.titles.borrow_mut().insert(id.into(), text.into());
        Ok(true)
    }
}

struct NoIo;
impl Io for NoIo {
    fn run(&mut self, _: &[String], _: &[(String, String)]) -> Res<String> {
        Ok(String::new())
    }
    fn sleep(&mut self, _: f64) {}
}

struct FlakyIo {
    reads: RefCell<VecDeque<Result<String, String>>>,
}

impl FlakyIo {
    fn new(reads: Vec<Result<String, String>>) -> FlakyIo {
        FlakyIo {
            reads: RefCell::new(reads.into()),
        }
    }
}

impl Io for FlakyIo {
    fn run(&mut self, argv: &[String], _: &[(String, String)]) -> Res<String> {
        if argv.get(2).map(String::as_str) != Some("read") {
            return Ok(String::new());
        }
        match self.reads.borrow_mut().pop_front() {
            Some(Ok(s)) => Ok(s),
            Some(Err(e)) => Err(HandoffError(e)),
            None => Err(HandoffError(
                "herdr inacessível (herdr pane read p1, rc=1): abre a sessão nova à mão".into(),
            )),
        }
    }
    fn sleep(&mut self, _: f64) {}
}

fn review_with(
    e: &Env,
    b: &dyn Backend,
    io: &mut dyn Io,
    root: &Path,
    only: &[String],
) -> (kf_vault::cmd::pane_launch::Launched, Option<String>) {
    let models = e.models();
    let achados = e.dir.path().join("ach.md");
    let sp = e.sp();
    let cwd = e.dir.path().to_string_lossy().into_owned();
    let a = sr::ReviewArgs {
        sp: &sp,
        base: "master",
        achados: &achados,
        cwd: &cwd,
        kind: "codigo",
        only,
        models: &models,
        root: Some(root),
        stat: &stat,
        origin: (None, None),
    };
    sr::launch(&a, b, io).unwrap()
}

fn review(
    e: &Env,
    b: &Fake,
    root: &Path,
    only: &[String],
) -> (kf_vault::cmd::pane_launch::Launched, Option<String>) {
    review_with(e, b, &mut NoIo, root, only)
}

fn fake_ok() -> Fake {
    Fake {
        send_ok: true,
        ..Fake::default()
    }
}

#[test]
fn launch_herdr_tolerates_transient_read_failures() {
    let e = Env::new();
    let b = Fake {
        named: "herdr",
        send_ok: true,
        alive: true,
        ..Fake::default()
    };
    let mut io = FlakyIo::new(vec![
        Err("herdr inacessível (herdr pane read p1, rc=1)".into()),
        Err("herdr inacessível (herdr pane read p1, rc=1)".into()),
        Ok("❯ ".into()),
        Ok("❯ És o painel revisor de x".into()),
        Ok("❯ ".into()),
    ]);
    let (res, _) = review_with(&e, &b, &mut io, &e.root(), &[]);
    assert_eq!(res.state, "a-correr");
    assert_eq!(b.opened.borrow().len(), 1);
}

#[test]
fn launch_herdr_dead_pane_reports_closed_not_inaccessible() {
    let e = Env::new();
    let b = Fake {
        named: "herdr",
        ..Fake::default()
    };
    let mut io = FlakyIo::new(vec![]);
    let (res, _) = review_with(&e, &b, &mut io, &e.root(), &[]);
    assert_eq!(res.state, "falhou");
    let msg = res.msg.unwrap_or_default();
    assert!(msg.contains("fechou"), "{msg}");
    assert!(!msg.contains("inacessível"), "{msg}");
}

#[test]
fn launch_reclaims_slots_from_dead_panes() {
    let e = Env::new();
    let root = e.root();
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(&root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(
            &q,
            &s,
            Some(&root),
            None,
            &vec![("pane".to_string(), Some(format!("dead{i}")))],
        )
        .unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(&root), None, &vec![]).unwrap());
    }
    let b = fake_ok();
    let (res, _) = review(&e, &b, &root, &[]);
    assert_eq!(res.state, "a-correr");
    assert_eq!(b.opened.borrow().len(), 1);
}

#[test]
fn launch_keeps_slots_when_backend_state_fails() {
    let e = Env::new();
    let root = e.root();
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(&root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(
            &q,
            &s,
            Some(&root),
            None,
            &vec![("pane".to_string(), Some(format!("dead{i}")))],
        )
        .unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(&root), None, &vec![]).unwrap());
    }
    let b = Fake {
        state_err: true,
        send_ok: true,
        ..Fake::default()
    };
    let (res, _) = review(&e, &b, &root, &[]);
    assert_eq!(res.state, "pendente");
    assert!(res.msg.unwrap_or_default().contains("sem vaga"));
    assert!(b.opened.borrow().is_empty());
}

#[test]
fn release_dead_panes_does_not_count_failed_transitions() {
    let e = Env::new();
    let root = e.root();
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(&root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(
            &q,
            &s,
            Some(&root),
            None,
            &vec![("pane".to_string(), Some(format!("dead{i}")))],
        )
        .unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(&root), None, &vec![]).unwrap());
    }
    for i in 0..pe::MAX_PARALLEL {
        let p = root.join(&q).join(format!("s{i}.json"));
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("slug");
        std::fs::write(&p, serde_json::to_string(&v).unwrap()).unwrap();
    }
    let b = Fake::default();
    assert_eq!(
        kf_vault::cmd::pane_launch::release_dead_panes(&b, Some(&root)),
        0
    );
}

#[test]
fn launch_does_not_reclaim_when_transition_fails() {
    let e = Env::new();
    let root = e.root();
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(&root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(
            &q,
            &s,
            Some(&root),
            None,
            &vec![("pane".to_string(), Some(format!("dead{i}")))],
        )
        .unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(&root), None, &vec![]).unwrap());
    }
    for i in 0..pe::MAX_PARALLEL {
        let p = root.join(&q).join(format!("s{i}.json"));
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("slug");
        std::fs::write(&p, serde_json::to_string(&v).unwrap()).unwrap();
    }
    let b = fake_ok();
    let (res, _) = review(&e, &b, &root, &[]);
    assert_eq!(res.state, "pendente");
    assert!(b.opened.borrow().is_empty());
}

struct SendRecorder {
    calls: Vec<Vec<String>>,
    reads: VecDeque<Result<String, String>>,
}

impl Io for SendRecorder {
    fn run(&mut self, argv: &[String], _: &[(String, String)]) -> Res<String> {
        self.calls.push(argv.to_vec());
        if argv.iter().any(|a| a == "read") {
            match self.reads.pop_front() {
                Some(Ok(s)) => Ok(s),
                Some(Err(e)) => Err(HandoffError(e)),
                None => Err(HandoffError("read esgotado".into())),
            }
        } else {
            Ok(String::new())
        }
    }
    fn sleep(&mut self, _: f64) {}
}

#[test]
fn send_confirmed_read_failure_does_not_resend_text() {
    let mut io = SendRecorder {
        calls: vec![],
        reads: vec![
            Err("herdr inacessível (herdr pane read p1, rc=1)".into()),
            Ok("❯ ola mundo".into()),
            Ok("❯ ".into()),
        ]
        .into(),
    };
    kf_vault::cmd::handoff_pane::send_confirmed(
        &mut io,
        "herdr",
        "p1",
        "ola mundo",
        &kf_vault::cmd::handoff_pane::Timing::default(),
        false,
    )
    .unwrap();
    let sends = io
        .calls
        .iter()
        .filter(|c| c.get(2).map(String::as_str) == Some("send-text"))
        .count();
    assert_eq!(sends, 1);
}

#[test]
fn send_confirmed_fails_when_read_failure_then_text_never_arrives() {
    let mut io = SendRecorder {
        calls: vec![],
        reads: vec![
            Err("herdr inacessível (herdr pane read p1, rc=1)".into()),
            Ok("carregando".into()),
            Ok("carregando".into()),
        ]
        .into(),
    };
    let e = kf_vault::cmd::handoff_pane::send_confirmed(
        &mut io,
        "herdr",
        "p1",
        "ola mundo",
        &kf_vault::cmd::handoff_pane::Timing::default(),
        false,
    )
    .unwrap_err();
    assert!(e.0.contains("não chegou"));
    let sends = io
        .calls
        .iter()
        .filter(|c| c.get(2).map(String::as_str) == Some("send-text"))
        .count();
    assert_eq!(sends, 2);
}

struct SleepCountingIo {
    sleeps: RefCell<usize>,
}

impl Io for SleepCountingIo {
    fn run(&mut self, argv: &[String], _: &[(String, String)]) -> Res<String> {
        if argv.iter().any(|a| a == "read") {
            Ok("loading".into())
        } else {
            Ok(String::new())
        }
    }
    fn sleep(&mut self, _: f64) {
        *self.sleeps.borrow_mut() += 1;
    }
}

#[test]
fn wait_prompt_io_dead_exits_early_when_pane_dead() {
    let mut io = SleepCountingIo {
        sleeps: RefCell::new(0),
    };
    let e = kf_vault::cmd::handoff_spawn::wait_prompt_io_dead(&mut io, "herdr", "p1", &|| true)
        .unwrap_err();
    assert!(e.contains("fechou"));
    assert!(*io.sleeps.borrow() <= 2);
}

#[test]
fn send_prompt_reports_closed_pane_without_waiting_full_deadline() {
    let b = Fake {
        named: "herdr",
        ..Fake::default()
    };
    let mut io = SleepCountingIo {
        sleeps: RefCell::new(0),
    };
    let e =
        kf_vault::cmd::pane_launch::send_prompt(&b, "p1", "/michi --auto x", &mut io).unwrap_err();
    assert!(e.contains("fechou"));
    assert!(*io.sleeps.borrow() <= 2);
}

struct AlwaysFailIo;

impl Io for AlwaysFailIo {
    fn run(&mut self, argv: &[String], _: &[(String, String)]) -> Res<String> {
        if argv.iter().any(|a| a == "read") {
            Err(HandoffError(
                "herdr inacessível (herdr pane read p1, rc=1)".into(),
            ))
        } else {
            Ok(String::new())
        }
    }
    fn sleep(&mut self, _: f64) {}
}

#[test]
fn wait_prompt_io_dead_reports_last_read_error() {
    let mut io = AlwaysFailIo;
    let e = kf_vault::cmd::handoff_spawn::wait_prompt_io_dead(&mut io, "herdr", "p1", &|| false)
        .unwrap_err();
    assert!(e.contains("não ficou pronto"));
    assert!(e.contains("herdr inacessível"));
}

#[test]
fn send_confirmed_enter_phase_reports_last_read_error() {
    let mut io = SendRecorder {
        calls: vec![],
        reads: vec![Ok("❯ ola mundo".into())].into(),
    };
    let e = kf_vault::cmd::handoff_pane::send_confirmed(
        &mut io,
        "herdr",
        "p1",
        "ola mundo",
        &kf_vault::cmd::handoff_pane::Timing::default(),
        false,
    )
    .unwrap_err();
    assert!(e.0.contains("o Enter não submeteu"));
    assert!(e.0.contains("última leitura"));
}

#[test]
fn golden_seed_codigo() {
    let e = Env::new();
    assert_eq!(
        sr::seed(
            &e.sp(),
            "master",
            " a.py | 2 +-\n 1 file changed",
            "codigo",
            &[]
        )
        .unwrap(),
        fx("semente.txt")
    );
}

#[test]
fn golden_seed_rever() {
    let e = Env::new();
    let got = sr::seed(
        &e.sp(),
        "main",
        " a.py | 2 +-\n 1 file changed",
        "ui",
        &["a.py".into(), "b.py".into()],
    )
    .unwrap();
    assert_eq!(got, fx("semente_rever.txt"));
}

#[test]
fn golden_prompt() {
    let got = sr::prompt(Path::new("proj-algo-2026-11-11.md"), "/g/s.md", "/g/a.md");
    assert_eq!(got, golden("prompt.txt"));
}

#[test]
fn golden_command_and_warning() {
    let e = Env::new();
    let (cmd, warn) = sr::command(
        "claude-sonnet-5-5",
        Path::new("/nonexistent-golden/ach.md"),
        &e.models(),
    )
    .unwrap();
    let want: serde_json::Value = serde_json::from_str(&golden("comando.json")).unwrap();
    assert_eq!(serde_json::json!(cmd), want["cmd"]);
    assert!(warn.is_none());
    let (cmd, warn) = sr::command(
        "claude-fable-5-2",
        Path::new("/nonexistent-golden/ach.md"),
        &e.models(),
    )
    .unwrap();
    let want: serde_json::Value = serde_json::from_str(&golden("comando_igual.json")).unwrap();
    assert_eq!(serde_json::json!(cmd), want["cmd"]);
    assert_eq!(warn.as_deref(), want["aviso"].as_str());
}

#[test]
fn executor_from_front_matter_and_default() {
    let e = Env::new();
    let data = kf_modelos::load(&e.models()).unwrap();
    assert_eq!(sr::executor(&e.sp(), &data).unwrap(), "claude-sonnet-5-5");
    let p = e.dir.path().join("x.md");
    std::fs::write(&p, "---\nslug: x\n---\n# SP\n").unwrap();
    assert_eq!(sr::executor(&p, &data).unwrap(), "claude-sonnet-5-5");
}

#[test]
fn command_exhausted_chain_warns_not_independent() {
    let e = Env::new();
    let p = e.dir.path().join("m.json");
    std::fs::write(
        &p,
        r#"{"papeis":{"revisor":{"model":"claude-fable-5-2","effort":"low"}}}"#,
    )
    .unwrap();
    let (cmd, warn) = sr::command("claude-fable-5-2", Path::new("/x/a.md"), &p).unwrap();
    assert_eq!(cmd[2], "claude-fable-5-2");
    assert!(warn.unwrap().contains("não independente"));
}

#[test]
fn command_is_read_only_except_achados() {
    let e = Env::new();
    let (cmd, _) = sr::command("claude-sonnet-5-5", Path::new("/x/ach.md"), &e.models()).unwrap();
    let from = cmd.iter().position(|c| c == "--allowedTools").unwrap();
    let to = cmd.iter().position(|c| c == "--disallowedTools").unwrap();
    let allowed = &cmd[from + 1..to];
    assert_eq!(allowed.iter().filter(|t| t.starts_with("Edit")).count(), 1);
    assert!(!cmd.join(" ").contains("Write("));
    assert!(!allowed.iter().any(|t| t.starts_with("Bash(git commit")
        || t.starts_with("Bash(git add")
        || *t == "Bash"));
}

#[test]
fn seed_has_sections_and_no_others() {
    let e = Env::new();
    let t = sr::seed(&e.sp(), "master", "a.py | 2 +-", "codigo", &[]).unwrap();
    assert!(t.contains("Fazer X.") && t.contains("X funciona.") && t.contains("só lê."));
    assert!(!t.contains("## 1. Role") && !t.contains("## 6. Seams"));
    assert!(t.contains("Só lês") && t.contains("nunca corrijas"));
}

#[test]
fn prompt_is_one_line_and_closes_with_atual() {
    let t = sr::prompt(Path::new("sp/x.md"), "s.md", "a.md");
    assert!(!t.contains('\n') && !t.contains("Agent"));
    assert!(t.contains("--papel revisor --atual") && t.contains("kf sp-estado revisor-x done"));
}

#[test]
fn launch_opens_pane_and_registers() {
    let e = Env::new();
    let b = fake_ok();
    let (res, _) = review(&e, &b, &e.root(), &[]);
    assert_eq!(res.state, "a-correr");
    assert_eq!(b.opened.borrow()[0].0[2], "claude-fable-5-2");
    assert_eq!(b.titles.borrow()["p1"], "revisor proj-algo-2026-11-11");
    let k = "revisor-proj-algo-2026-11-11";
    let q = pe::find_queue(k, Some(&e.root())).unwrap();
    let st = pe::read_sp_of(&q, k, Some(&e.root())).unwrap();
    assert_eq!(st["estado"], "a-correr");
    assert_eq!(st["modelo"], "claude-fable-5-2");
}

#[test]
fn launch_without_slot_stays_pending() {
    let e = Env::new();
    let root = e.root();
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(&root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(&q, &s, Some(&root), None, &vec![]).unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(&root), None, &vec![]).unwrap());
    }
    let b = fake_ok();
    let (res, _) = review(&e, &b, &root, &[]);
    assert_eq!(res.state, "pendente");
    assert!(b.opened.borrow().is_empty());
}

#[test]
fn launch_deletes_old_achados() {
    let e = Env::new();
    let ach = e.dir.path().join("ach.md");
    std::fs::write(&ach, "[bloqueante] velho:1 x | verificar: y\n").unwrap();
    review(&e, &fake_ok(), &e.root(), &[]);
    assert!(!ach.exists());
}

#[test]
fn launch_send_failure_marks_failed() {
    let e = Env::new();
    let b = Fake::default();
    let (res, _) = review(&e, &b, &e.root(), &[]);
    assert_eq!(res.state, "falhou");
    assert!(!e.dir.path().join("ach.semente.md").exists());
}

#[test]
fn second_iteration_reopens() {
    for prev in ["done", "falhou", "bloqueado"] {
        let e = Env::new();
        let root = e.root();
        review(&e, &fake_ok(), &root, &[]);
        let k = "revisor-proj-algo-2026-11-11";
        pe::transition(
            k,
            prev,
            Some("iteração 1"),
            None,
            Some(&root),
            None,
            false,
            &vec![],
        )
        .unwrap();
        let b = fake_ok();
        let (res, _) = review(&e, &b, &root, &[]);
        assert_eq!(res.state, "a-correr", "{prev}");
        assert_eq!(b.opened.borrow().len(), 1);
    }
}

fn state(e: &Env, st: &str) {
    let root = e.root();
    let q = pe::create_queue(Some("revisor"), "sequencial", None, &[], Some(&root), None).unwrap();
    pe::register(&q, "revisor-x", Some(&root), None, &vec![]).unwrap();
    assert!(pe::claim_slot("revisor-x", Some(&q), Some(&root), None, &vec![]).unwrap());
    if st != "a-correr" {
        pe::transition(
            "revisor-x",
            st,
            None,
            Some(&q),
            Some(&root),
            None,
            false,
            &vec![],
        )
        .unwrap();
    }
}

fn wait(
    e: &Env,
    timeout: f64,
    grace: f64,
    heartbeat: f64,
    log: &mut Vec<String>,
) -> (i32, Option<String>) {
    let root = e.root();
    let w = sr::Wait {
        timeout,
        interval: 5.0,
        root: Some(&root),
        grace,
        heartbeat,
    };
    let mut t = -10.0;
    let mut now = || {
        t += 10.0;
        t
    };
    sr::wait_state("x", &w, &mut |_| {}, &mut now, &mut |m| log.push(m.into()))
}

#[test]
fn wait_done_blocked_timeout() {
    for (st, rc) in [("done", 0), ("bloqueado", 1), ("a-correr", sr::RC_TIMEOUT)] {
        let e = Env::new();
        state(&e, st);
        let (got, last) = wait(&e, 30.0, 60.0, 60.0, &mut vec![]);
        assert_eq!(got, rc, "{st}");
        assert_eq!(last.as_deref(), Some(st));
    }
}

#[test]
fn wait_timeout_without_record_and_grace() {
    let e = Env::new();
    assert_eq!(
        wait(&e, 30.0, 60.0, 60.0, &mut vec![]),
        (sr::RC_TIMEOUT, None)
    );
    assert_eq!(wait(&e, 900.0, 60.0, 60.0, &mut vec![]), (1, None));
}

#[test]
fn wait_heartbeat_logs_progress() {
    let e = Env::new();
    state(&e, "a-correr");
    let mut log = vec![];
    wait(&e, 130.0, 60.0, 50.0, &mut log);
    assert!(log.len() >= 2 && log[0].contains("a-correr"));
}

fn run_cli(e: &Env, args: &[&str]) -> (i32, String, String) {
    let models = e.models();
    let ctx = sr::Ctx {
        models: models.clone(),
        stat: &stat,
        root: Some(e.root()),
        backend: None,
    };
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut o, mut er) = (String::new(), String::new());
    let rc = sr::execute(&argv, &ctx, &mut o, &mut er);
    (rc, o, er)
}

#[test]
fn cli_inline_and_simples() {
    let e = Env::new();
    let sp = e.sp();
    let ach = e.dir.path().join("a.md");
    let (rc, out, _) = run_cli(
        &e,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--achados",
            ach.to_str().unwrap(),
            "--inline",
            "--cwd",
            "/c",
        ],
    );
    assert_eq!(rc, 0);
    assert!(out.contains("review não independente") && out.contains("Fazer X."));
    let s = e.dir.path().join("s.md");
    std::fs::write(
        &s,
        fx("sp.md").replace("michi_modelo: default", "michi_modelo: simples"),
    )
    .unwrap();
    assert!(sr::should_inline(&s).unwrap());
    assert!(!sr::should_inline(&sp).unwrap());
}

#[test]
fn cli_dry_run_golden() {
    let e = Env::new();
    let sp = e.sp();
    let (rc, out, _) = run_cli(
        &e,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--base",
            "master",
            "--achados",
            "/nonexistent-golden/a.md",
            "--dry-run",
            "--cwd",
            "/work/dir",
        ],
    );
    assert_eq!(rc, 0);
    assert_eq!(out, golden("dry_run.txt"));
}

#[test]
fn cli_requires_achados_or_wait_and_rejects_bad_flags() {
    let e = Env::new();
    let sp = e.sp();
    assert_eq!(run_cli(&e, &["--sp", sp.to_str().unwrap()]).0, 2);
    assert_eq!(run_cli(&e, &["--sp", "x", "--checklist", "zz"]).0, 2);
    assert_eq!(run_cli(&e, &[]).0, 2);
}

#[test]
fn launch_falls_back_to_next_model_when_the_pane_dies() {
    let e = Env::new();
    let b = Fake {
        named: "herdr",
        ..Fake::default()
    };
    let mut io = FlakyIo::new(vec![]);
    let (res, warn) = review_with(&e, &b, &mut io, &e.root(), &[]);
    let models: Vec<String> = b.opened.borrow().iter().map(|o| o.0[2].clone()).collect();
    assert_eq!(models, ["claude-fable-5-2", "claude-opus-5-5"]);
    assert_eq!(res.state, "falhou");
    assert!(warn.unwrap_or_default().contains("claude-opus-5-5"));
}

#[test]
fn seed_reviews_a_root_commit_against_the_empty_tree() {
    let e = Env::new();
    let base = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let text = sr::seed(&e.sp(), base, "x", "codigo", &[]).unwrap();
    assert!(
        text.contains(&format!("git diff {base} HEAD --stat")),
        "{text}"
    );
}

#[test]
fn cli_findings_with_wait_launches_before_waiting() {
    let e = Env::new();
    let sp = e.sp();
    let sp = sp.to_str().unwrap();
    let ach = e.dir.path().join("a.md");
    let ach = ach.to_str().unwrap();
    let (_, out, err) = run_cli(
        &e,
        &[
            "--sp",
            sp,
            "--achados",
            ach,
            "--esperar",
            "--inline",
            "--cwd",
            "/c",
        ],
    );
    assert!(out.contains("review não independente"), "{out}{err}");
    assert!(!err.contains("revisor sem registo"), "{err}");
}

#[test]
fn cli_errors_name_the_full_command() {
    let e = Env::new();
    let sp = e.sp();
    let sp = sp.to_str().unwrap();
    let full = format!("kf sp-revisor --sp {sp} --achados <ficheiro> --esperar");
    let (rc, _, err) = run_cli(&e, &["--sp", sp]);
    assert_eq!(rc, 2);
    assert!(err.contains(&full), "{err}");
    let (rc, _, err) = run_cli(&e, &["--achados", "a.md"]);
    assert_eq!(rc, 2);
    assert!(
        err.contains("kf sp-revisor --achados a.md --sp <SP.md> --esperar"),
        "{err}"
    );
}

#[test]
fn cli_launches_the_pane_and_returns_only_when_it_is_done() {
    let e = Env::new();
    let sp = e.sp();
    let ach = e.dir.path().join("a.md");
    let b = fake_ok();
    let ctx = sr::Ctx {
        models: e.models(),
        stat: &stat,
        root: Some(e.root()),
        backend: Some(&b),
    };
    let argv: Vec<String> = [
        "--sp",
        sp.to_str().unwrap(),
        "--achados",
        ach.to_str().unwrap(),
        "--esperar",
        "--timeout",
        "60",
        "--cwd",
        e.dir.path().to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let root = e.root();
    let key = "revisor-proj-algo-2026-11-11";
    let done = std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let Ok(q) = pe::find_queue(key, Some(&root)) else {
            continue;
        };
        let running = pe::read_sp_of(&q, key, Some(&root))
            .is_ok_and(|m| m.get("estado").and_then(|v| v.as_str()) == Some("a-correr"));
        if running {
            std::thread::sleep(std::time::Duration::from_secs(1));
            pe::transition(
                key,
                "done",
                None,
                Some(&q),
                Some(&root),
                None,
                false,
                &vec![],
            )
            .unwrap();
            return;
        }
    });
    let (mut o, mut er) = (String::new(), String::new());
    let rc = sr::execute(&argv, &ctx, &mut o, &mut er);
    assert_eq!(rc, 0, "{o}{er}");
    done.join().unwrap();
    assert_eq!(b.opened.borrow().len(), 1);
    assert!(o.contains("a-correr") && o.contains("revisor done"), "{o}");
}

#[test]
fn suggested_command_keeps_the_original_options() {
    let e = Env::new();
    let sp = e.sp();
    let sp = sp.to_str().unwrap();
    let (rc, _, err) = run_cli(&e, &["--sp", sp, "--base", "origin/main", "--cwd", "/a b"]);
    assert_eq!(rc, 2);
    let want = format!(
        "kf sp-revisor --sp {sp} --base origin/main --cwd '/a b' --achados <ficheiro> --esperar"
    );
    assert!(err.contains(&want), "{err}");
}

fn suggested(err: &str) -> Vec<String> {
    let line = err
        .lines()
        .find_map(|l| l.split_once("correr: kf sp-revisor "))
        .unwrap_or_else(|| panic!("no suggestion in {err}"))
        .1;
    line.split_whitespace().map(String::from).collect()
}

#[test]
fn suggestions_drop_whatever_was_invalid() {
    let e = Env::new();
    let sp = e.sp();
    let sp = sp.to_str().unwrap();
    for bad in [
        &["--checklist", "foo"][..],
        &["--timeout", "abc"],
        &["X"],
        &["--cwd"],
    ] {
        let mut args = vec!["--sp", sp];
        args.extend_from_slice(bad);
        let (rc, _, err) = run_cli(&e, &args);
        assert_eq!(rc, 2, "{err}");
        assert!(sr::parse(&suggested(&err)).is_ok(), "{err}");
    }
    let (rc, _, err) = run_cli(&e, &["--sp", "nope.md", "--achados", "a.md"]);
    assert_eq!(rc, 1);
    assert!(err.contains("--sp <SP.md>"), "{err}");
}

#[test]
fn timeout_suggestion_quotes_the_sp_path() {
    let e = Env::new();
    std::fs::create_dir_all(e.dir.path().join("a b")).unwrap();
    let sp = e.dir.path().join("a b/proj-algo-2026-11-11.md");
    std::fs::copy(e.sp(), &sp).unwrap();
    let root = e.root();
    let b = fake_ok();
    let ctx = sr::Ctx {
        models: e.models(),
        stat: &stat,
        root: Some(root),
        backend: Some(&b),
    };
    let ach = e.dir.path().join("a.md");
    let argv: Vec<String> = [
        "--sp",
        sp.to_str().unwrap(),
        "--achados",
        ach.to_str().unwrap(),
        "--esperar",
        "--timeout",
        "1",
        "--cwd",
        e.dir.path().to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (mut o, mut er) = (String::new(), String::new());
    assert_eq!(
        sr::execute(&argv, &ctx, &mut o, &mut er),
        sr::RC_TIMEOUT,
        "{o}{er}"
    );
    assert!(
        er.contains(&format!("--sp '{}' --esperar", sp.display())),
        "{er}"
    );
}

#[test]
fn failed_launch_names_the_command_to_repeat() {
    let e = Env::new();
    let sp = e.sp();
    let b = Fake::default();
    let ctx = sr::Ctx {
        models: e.models(),
        stat: &stat,
        root: Some(e.root()),
        backend: Some(&b),
    };
    let ach = e.dir.path().join("a.md");
    let argv: Vec<String> = [
        "--sp",
        sp.to_str().unwrap(),
        "--achados",
        ach.to_str().unwrap(),
        "--cwd",
        e.dir.path().to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (mut o, mut er) = (String::new(), String::new());
    assert_eq!(sr::execute(&argv, &ctx, &mut o, &mut er), 1, "{o}{er}");
    assert!(
        er.contains("não arrancou; correr: kf sp-revisor --sp "),
        "{er}"
    );
}

#[test]
fn suggestion_replaces_a_missing_directory_and_quotes_empty_values() {
    let e = Env::new();
    let sp = e.sp();
    let sp = sp.to_str().unwrap();
    let (_, _, err) = run_cli(&e, &["--sp", sp, "--cwd", "/nope/x", "--base", ""]);
    assert!(err.contains("--base '' --achados"), "{err}");
    let mut o = String::new();
    let mut er = String::new();
    let ctx = sr::Ctx {
        models: e.models(),
        stat: &sr_failing_stat,
        root: Some(e.root()),
        backend: None,
    };
    let argv: Vec<String> = [
        "--sp",
        sp,
        "--achados",
        "a.md",
        "--cwd",
        "/nope/x",
        "--base",
        "HEAD",
        "--inline",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    sr::execute(&argv, &ctx, &mut o, &mut er);
    assert!(er.contains("--cwd <dir> --base HEAD"), "{er}");
}

fn sr_failing_stat(_: &str, _: &str) -> std::result::Result<String, String> {
    Err("git diff HEAD...HEAD falhou".into())
}
