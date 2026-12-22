use kf_orq::pane_backend::*;
use kf_orq::pane_background::Background;
use proptest::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

struct Fake {
    calls: RefCell<Vec<(Vec<String>, Vec<String>)>>,
    replies: RefCell<Vec<(String, i32, String, String)>>,
}

impl Fake {
    fn new(replies: &[(&str, i32, &str, &str)]) -> Rc<Self> {
        Rc::new(Self {
            calls: RefCell::new(Vec::new()),
            replies: RefCell::new(
                replies
                    .iter()
                    .map(|(p, rc, o, e)| (p.to_string(), *rc, o.to_string(), e.to_string()))
                    .collect(),
            ),
        })
    }

    fn argvs(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|(a, _)| a.join(" "))
            .collect()
    }
}

impl Runner for Fake {
    fn run(&self, argv: &[&str], env_remove: &[&str]) -> std::result::Result<Output, String> {
        let joined = argv.join(" ");
        self.calls.borrow_mut().push((
            argv.iter().map(|s| s.to_string()).collect(),
            env_remove.iter().map(|s| s.to_string()).collect(),
        ));
        let replies = self.replies.borrow();
        let pos = replies
            .iter()
            .position(|(p, ..)| joined.starts_with(p.as_str()));
        match pos {
            Some(i) => {
                let (_, rc, o, e) = replies[i].clone();
                Ok(Output {
                    rc,
                    stdout: o,
                    stderr: e,
                })
            }
            None => Ok(Output {
                rc: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        }
    }
}

fn dummy() -> Rc<dyn Runner> {
    Fake::new(&[])
}

const HERDR_PANES: &str = r#"{"result": {"panes": [{"pane_id": "p1", "cwd": "/r", "label": "L", "tab_id": "t1"}, {"pane_id": "p2"}]}}"#;

#[test]
fn walking_skeleton_env_to_herdr_backend_to_list() {
    let env_h = |k: &str| (k == "HERDR_PANE_ID").then(|| "h1".to_string());
    let all = |_: &str| true;
    let b = choose("auto", &env_h, &all, dummy(), None, HerdrOptions::default())
        .expect("herdr escolhido a partir do env");
    assert_eq!(b.name(), "herdr");
    let f = Fake::new(&[("herdr pane list", 0, HERDR_PANES, "")]);
    let hb = Herdr::new(f, 2, true);
    let l = hb.list().unwrap();
    assert_eq!(l.get("p1"), Some(&Some("/r".to_string())));
    assert_eq!(l.get("p2"), Some(&None));
}

#[test]
fn selection_rejects_legacy_backends() {
    let legacy_we = ["w", "ezterm"].concat();
    for name in [legacy_we.as_str(), "tmux"] {
        let e = by_name(name, dummy(), None, HerdrOptions::default())
            .err()
            .unwrap();
        assert!(e.0.contains("unknown backend"), "{name}: {}", e.0);
        assert!(e.0.contains("herdr"), "{name}: {}", e.0);
        assert!(e.0.contains("background"), "{name}: {}", e.0);
    }
    assert_eq!(NAMES.as_slice(), ["herdr", "background"]);
}

#[test]
fn current_pane_herdr_only() {
    let env_h = |k: &str| (k == "HERDR_PANE_ID").then(|| "h1".to_string());
    assert_eq!(current_pane(&env_h), Some(("herdr", "h1".to_string())));
    let we_var = ["WE", "ZTERM_PANE"].concat();
    let legacy = |k: &str| {
        if k == we_var {
            Some("4".to_string())
        } else if k == "TMUX_PANE" {
            Some("%1".to_string())
        } else {
            None
        }
    };
    assert_eq!(current_pane(&legacy), None);
    assert_eq!(current_pane(&|_| None), None);
}

#[test]
fn env_vars_expose_only_herdr() {
    assert_eq!(ENV_VARS.as_slice(), [("herdr", "HERDR_PANE_ID")]);
}

#[test]
fn herdr_list_titles_focus_close() {
    let f = Fake::new(&[("herdr pane list", 0, HERDR_PANES, "")]);
    let b = Herdr::new(f.clone(), 2, true);
    let l = b.list().unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(
        b.titles(),
        BTreeMap::from([("p1".to_string(), "L".to_string())])
    );
    assert!(b.focus("p1").unwrap());
    assert!(!b.focus("p2").unwrap());
    assert!(f.argvs().contains(&"herdr tab focus t1".to_string()));
    assert!(b.close("p1").unwrap());
    assert!(f.argvs().contains(&"herdr pane close p1".to_string()));
    assert!(!b.close("zz").unwrap());
    assert_eq!(b.state("p1").unwrap(), "alive");
    assert_eq!(b.state("zz").unwrap(), "dead");
}

#[test]
fn herdr_screen_reads_visible_and_title_renames() {
    let f = Fake::new(&[
        ("herdr pane read", 0, "screen text", ""),
        ("herdr pane list", 0, HERDR_PANES, ""),
    ]);
    let b = Herdr::new(f.clone(), 2, true);
    assert_eq!(b.screen("p1"), "screen text");
    assert!(f
        .argvs()
        .contains(&"herdr pane read p1 --source visible".to_string()));
    assert!(b.title("p1", "novo").unwrap());
    assert!(f.argvs().contains(&"herdr pane rename p1 novo".to_string()));
}

#[test]
fn herdr_send_types_text_then_enter() {
    let f = Fake::new(&[("herdr pane list", 0, HERDR_PANES, "")]);
    let b = Herdr::new(f.clone(), 2, true);
    assert!(b.send("p1", "hi").unwrap());
    assert_eq!(
        f.argvs()[1..],
        [
            "herdr pane send-text p1 hi".to_string(),
            "herdr pane send-keys p1 Enter".to_string()
        ]
    );
    assert!(!b.send("zz", "hi").unwrap());
    assert_eq!(f.argvs().len(), 4);
}

#[test]
fn herdr_open_creates_workspace_and_runs() {
    let f = Fake::new(&[
        (
            "herdr workspace list",
            0,
            r#"{"result":{"workspaces":[]}}"#,
            "",
        ),
        (
            "herdr workspace create",
            0,
            r#"{"result":{"workspace":{"workspace_id":"w1"},"root_pane":{"pane_id":"w1:p1"}}}"#,
            "",
        ),
        ("herdr pane run", 0, "{}", ""),
    ]);
    let b = Herdr::new(f.clone(), 2, true);
    let id = b
        .open(&["claude".into(), "-p".into()], "/tmp/nao-repo-xyz", None)
        .unwrap();
    assert_eq!(id, "w1:p1");
    let a = f.argvs();
    assert!(a
        .iter()
        .any(|x| x
            == "herdr workspace create --cwd /tmp/nao-repo-xyz --label nao-repo-xyz --no-focus"));
    assert!(a.contains(&"herdr pane run w1:p1 exec claude -p".to_string()));
}

#[test]
fn herdr_open_without_workspace_uses_tab_create() {
    let f = Fake::new(&[
        (
            "herdr tab create",
            0,
            r#"{"result":{"root_pane":{"pane_id":"t1:p1"}}}"#,
            "",
        ),
        ("herdr pane run", 0, "{}", ""),
    ]);
    let b = Herdr::new(f.clone(), 2, false);
    assert_eq!(
        b.open(&["x".into()], "/tmp/nao-repo-xyz", None).unwrap(),
        "t1:p1"
    );
    assert!(f
        .argvs()
        .contains(&"herdr tab create --cwd /tmp/nao-repo-xyz --no-focus".to_string()));
}

#[test]
fn herdr_open_without_id_errors() {
    let b = Herdr::new(dummy(), 2, false);
    let e = b
        .open(&["x".into()], "/tmp/nao-repo-xyz", None)
        .err()
        .unwrap();
    assert!(e.0.contains("herdr did not return the new pane id"));
}

#[test]
fn choose_auto_fixed_and_missing() {
    let env_h = |k: &str| (k == "HERDR_PANE_ID").then(|| "h1".to_string());
    let all = |_: &str| true;
    let none = |_: &str| false;
    let b = choose("auto", &env_h, &all, dummy(), None, HerdrOptions::default()).unwrap();
    assert_eq!(b.name(), "herdr");
    assert!(choose(
        "auto",
        &env_h,
        &none,
        dummy(),
        None,
        HerdrOptions::default()
    )
    .is_none());
    assert!(choose(
        "auto",
        &|_| None,
        &all,
        dummy(),
        None,
        HerdrOptions::default()
    )
    .is_none());
    let h = choose(
        "herdr",
        &|_| None,
        &all,
        dummy(),
        None,
        HerdrOptions::default(),
    )
    .unwrap();
    assert_eq!(h.name(), "herdr");
    assert!(choose(
        "herdr",
        &|_| None,
        &none,
        dummy(),
        None,
        HerdrOptions::default()
    )
    .is_none());
    let bg = choose(
        "background",
        &|_| None,
        &none,
        dummy(),
        None,
        HerdrOptions::default(),
    )
    .unwrap();
    assert!(!bg.interactive());
    assert!(missing("herdr").contains("not on PATH"));
    assert!(missing("auto").contains("no pane backend"));
    assert!(missing("auto").contains("herdr"));
}

#[test]
fn by_name_unknown() {
    assert!(by_name("zz", dummy(), None, HerdrOptions::default())
        .err()
        .unwrap()
        .0
        .contains("unknown backend"));
}

#[test]
fn herdr_options_defaults() {
    let o = HerdrOptions::default();
    assert_eq!(o.max_panes, 2);
    assert!(o.workspace_per_project);
}

struct ErrRunner;

impl Runner for ErrRunner {
    fn run(&self, _: &[&str], _: &[&str]) -> std::result::Result<Output, String> {
        Err("sem binário".into())
    }
}

#[test]
fn runner_error_gives_empty_list_and_dead_state() {
    let r: Rc<dyn Runner> = Rc::new(ErrRunner);
    let h = Herdr::new(r, 2, true);
    assert!(h.list().unwrap().is_empty());
    assert!(h.titles().is_empty());
    assert_eq!(h.state("p1").unwrap(), "dead");
}

struct Minimal;

impl Backend for Minimal {
    fn name(&self) -> &'static str {
        "minimal"
    }
    fn open(&self, _: &[String], _: &str, _: Option<&str>) -> Result<String> {
        Ok("x".into())
    }
    fn list(&self) -> Result<BTreeMap<String, Option<String>>> {
        Ok(BTreeMap::new())
    }
    fn close(&self, _: &str) -> Result<bool> {
        Ok(false)
    }
    fn screen(&self, _: &str) -> String {
        String::new()
    }
}

#[test]
fn trait_defaults_are_falsey() {
    let m = Minimal;
    assert!(!m.send("x", "y").unwrap());
    assert!(!m.title("x", "y").unwrap());
    assert!(!m.focus("x").unwrap());
    assert!(m.titles().is_empty());
    assert!(m.interactive());
}

#[test]
fn background_open_list_screen_close() {
    let dir = kf_test::scratch(&format!("kf-bg-{}", std::process::id()));
    let work = kf_test::scratch("pane-backend");
    let b = Background::new(Some(dir.clone()));
    let id = b
        .open(
            &["sh".into(), "-c".into(), "echo hello; sleep 30".into()],
            work.to_str().unwrap(),
            None,
        )
        .unwrap();
    assert_eq!(b.state(&id).unwrap(), "alive");
    assert!(b.list().unwrap().contains_key(&id));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(b.screen(&id), "hello");
    assert!(b.close(&id).unwrap());
    assert_eq!(b.state(&id).unwrap(), "dead");
    assert!(!b.close(&id).unwrap());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn background_rejects_missing_cwd_and_program() {
    let dir = kf_test::scratch(&format!("kf-bg2-{}", std::process::id()));
    let b = Background::new(Some(dir.clone()));
    assert!(b
        .open(&["true".into()], "/nonexistent-kf", None)
        .err()
        .unwrap()
        .0
        .contains("cwd does not exist"));
    let w = kf_test::scratch("pane-backend");
    assert!(b
        .open(&["kf-no-such-bin".into()], w.to_str().unwrap(), None)
        .err()
        .unwrap()
        .0
        .contains("could not launch"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn background_dead_after_boot_record() {
    let dir = kf_test::scratch(&format!("kf-bg3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    std::fs::write(
        dir.join(format!("{pid}.json")),
        format!(r#"{{"pid": {pid}, "cwd": "/", "log": "/x", "inicio": 1.0}}"#,),
    )
    .unwrap();
    let b = Background::new(Some(dir.clone())).with_boot(Some(2.0));
    assert_eq!(b.state(&pid.to_string()).unwrap(), "dead");
    let b2 = Background::new(Some(dir.clone())).with_boot(None);
    assert_eq!(b2.state(&pid.to_string()).unwrap(), "alive");
    let _ = std::fs::remove_dir_all(dir);
}

proptest! {
    #[test]
    fn herdr_send_passes_any_text_as_one_argument(
        text in any::<String>(),
        id in prop_oneof![Just("p1"), Just("p2"), Just("zz")],
    ) {
        let f = Fake::new(&[("herdr pane list", 0, HERDR_PANES, "")]);
        let b = Herdr::new(f.clone(), 2, true);
        let known = id != "zz";
        prop_assert_eq!(b.send(id, &text).unwrap(), known);
        let calls: Vec<Vec<String>> = f.calls.borrow().iter().map(|(a, _)| a.clone()).collect();
        if known {
            prop_assert_eq!(&calls[1], &vec!["herdr", "pane", "send-text", id, text.as_str()]);
            prop_assert_eq!(&calls[2], &vec!["herdr", "pane", "send-keys", id, "Enter"]);
            prop_assert_eq!(calls.len(), 3);
        } else {
            prop_assert_eq!(calls.len(), 1);
        }
    }
}
