#![cfg(test)]
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use kf_orq::pane_backend::{Backend, Result as BResult};
use kf_sp::panel_state as pe;
use kf_vault::cmd::handoff_pane::{HandoffError, Io, Res};
use kf_vault::cmd::pane_launch::{self as pl, Launched, Request};

const LABEL: &str = "revisor";
const SLUG: &str = "proj-algo-2026-11-11";
const MODEL: &str = "claude-opus-5-6";

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        Env {
            dir: tempfile::tempdir().unwrap(),
        }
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

fn open_with(e: &Env, b: &dyn Backend, io: &mut dyn Io, root: &Path) -> Launched {
    let cmd: Vec<String> = ["claude", "--model", MODEL].map(String::from).to_vec();
    let cwd = e.dir.path().to_string_lossy().into_owned();
    let req = Request {
        slug: SLUG,
        label: LABEL,
        cmd: &cmd,
        cwd: &cwd,
        prompt: "És o painel revisor de x",
        root: Some(root),
        origin: (None, None),
    };
    pl::launch(&req, b, io).unwrap()
}

fn open(e: &Env, b: &Fake, root: &Path) -> Launched {
    open_with(e, b, &mut NoIo, root)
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
    let res = open_with(&e, &b, &mut io, &e.root());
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
    let res = open_with(&e, &b, &mut io, &e.root());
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
    let res = open(&e, &b, &root);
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
    let res = open(&e, &b, &root);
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
    let res = open(&e, &b, &root);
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
fn launch_opens_pane_and_registers() {
    let e = Env::new();
    let b = fake_ok();
    let res = open(&e, &b, &e.root());
    assert_eq!(res.state, "a-correr");
    assert_eq!(b.opened.borrow()[0].0[2], MODEL);
    assert_eq!(b.titles.borrow()["p1"], "revisor proj-algo-2026-11-11");
    let k = "revisor-proj-algo-2026-11-11";
    let q = pe::find_queue(k, Some(&e.root())).unwrap();
    let st = pe::read_sp_of(&q, k, Some(&e.root())).unwrap();
    assert_eq!(st["estado"], "a-correr");
    assert_eq!(st["modelo"], MODEL);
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
    let res = open(&e, &b, &root);
    assert_eq!(res.state, "pendente");
    assert!(b.opened.borrow().is_empty());
}

#[test]
fn launch_send_failure_marks_failed() {
    let e = Env::new();
    let b = Fake::default();
    let res = open(&e, &b, &e.root());
    assert_eq!(res.state, "falhou");
}
