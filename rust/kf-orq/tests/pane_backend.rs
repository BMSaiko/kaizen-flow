use kf_orq::pane_backend::*;
use kf_orq::pane_background::Background;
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

fn list_json() -> &'static str {
    r#"[{"pane_id": 3, "cwd": "/a", "tab_title": "x"}, {"pane_id": 7, "cwd": null, "tab_title": ""}]"#
}

#[test]
fn wezterm_list_titles_and_close() {
    let f = Fake::new(&[("wezterm cli list", 0, list_json(), "")]);
    let b = Wezterm::new(f.clone());
    let l = b.list().unwrap();
    assert_eq!(l.get("3"), Some(&Some("/a".to_string())));
    assert_eq!(l.get("7"), Some(&None));
    assert_eq!(
        b.titles(),
        BTreeMap::from([("3".to_string(), "x".to_string())])
    );
    assert!(!b.close("9").unwrap());
    assert!(b.close("3").unwrap());
    assert!(f
        .argvs()
        .contains(&"wezterm cli kill-pane --pane-id 3".to_string()));
    assert_eq!(b.state("3").unwrap(), "alive");
    assert_eq!(b.state("9").unwrap(), "dead");
}

#[test]
fn wezterm_open_strips_color_vars() {
    let f = Fake::new(&[("wezterm cli spawn", 0, "12\n", "")]);
    let b = Wezterm::new(f.clone());
    let id = b.open(&["claude".into(), "-p".into()], "/w", None).unwrap();
    assert_eq!(id, "12");
    let calls = f.calls.borrow();
    assert_eq!(
        calls[0].0.join(" "),
        "wezterm cli spawn --cwd /w -- claude -p"
    );
    assert_eq!(
        calls[0].1,
        vec!["NO_COLOR".to_string(), "FORCE_COLOR".to_string()]
    );
}

#[test]
fn wezterm_open_failure_reports_stderr() {
    let f = Fake::new(&[("wezterm cli spawn", 1, "", "boom")]);
    let e = Wezterm::new(f)
        .open(&["x".into()], "/w", None)
        .err()
        .unwrap();
    assert!(e.0.contains("boom"));
}

#[test]
fn wezterm_send_text_then_enter() {
    let f = Fake::new(&[("wezterm cli list", 0, list_json(), "")]);
    let b = Wezterm::new(f.clone());
    assert!(!b.send("9", "hi").unwrap());
    assert!(b.send("3", "hi").unwrap());
    let a = f.argvs();
    assert!(a.contains(&"wezterm cli send-text --pane-id 3 --no-paste -- hi".to_string()));
    assert!(a.contains(&"wezterm cli send-text --pane-id 3 --no-paste -- \r".to_string()));
}

#[test]
fn tmux_list_and_send() {
    let f = Fake::new(&[("tmux list-panes", 0, "%1\t/x\n%2\t\n", "")]);
    let b = Tmux::new(f.clone());
    let l = b.list().unwrap();
    assert_eq!(l.get("%1"), Some(&Some("/x".to_string())));
    assert_eq!(l.get("%2"), Some(&None));
    assert!(b.send("%1", "t").unwrap());
    let a = f.argvs();
    assert!(a.contains(&"tmux send-keys -t %1 -l -- t".to_string()));
    assert!(a.contains(&"tmux send-keys -t %1 Enter".to_string()));
    assert!(!b.close("%9").unwrap());
}

#[test]
fn herdr_list_titles_focus() {
    let panes = r#"{"result": {"panes": [{"pane_id": "p1", "cwd": "/r", "label": "L", "tab_id": "t1"}, {"pane_id": "p2"}]}}"#;
    let f = Fake::new(&[("herdr pane list", 0, panes, "")]);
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
    assert!(!b.close("zz").unwrap());
}

#[test]
fn current_pane_order() {
    let env = |k: &str| match k {
        "TMUX_PANE" => Some("%1".to_string()),
        "WEZTERM_PANE" => Some("4".to_string()),
        _ => None,
    };
    assert_eq!(current_pane(&env), Some(("wezterm", "4".to_string())));
    assert_eq!(current_pane(&|_| None), None);
}

fn dummy() -> Rc<dyn Runner> {
    Fake::new(&[])
}

#[test]
fn choose_auto_fixed_and_missing() {
    let env_tmux = |k: &str| (k == "TMUX_PANE").then(|| "%1".to_string());
    let all = |_: &str| true;
    let none = |_: &str| false;
    let b = choose(
        "auto",
        &env_tmux,
        &all,
        dummy(),
        None,
        HerdrOptions::default(),
    )
    .unwrap();
    assert_eq!(b.name(), "tmux");
    assert!(choose(
        "auto",
        &env_tmux,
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
    let w = choose(
        "wezterm",
        &|_| None,
        &all,
        dummy(),
        None,
        HerdrOptions::default(),
    )
    .unwrap();
    assert_eq!(w.name(), "wezterm");
    assert!(choose(
        "wezterm",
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
    assert!(missing("tmux").contains("not on PATH"));
    assert!(missing("auto").contains("no pane backend"));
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
fn background_open_list_screen_close() {
    let dir = std::env::temp_dir().join(format!("kf-bg-{}", std::process::id()));
    let work = std::env::temp_dir();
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
    let dir = std::env::temp_dir().join(format!("kf-bg2-{}", std::process::id()));
    let b = Background::new(Some(dir.clone()));
    assert!(b
        .open(&["true".into()], "/nonexistent-kf", None)
        .err()
        .unwrap()
        .0
        .contains("cwd does not exist"));
    let w = std::env::temp_dir();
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
    let dir = std::env::temp_dir().join(format!("kf-bg3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    std::fs::write(
        dir.join(format!("{pid}.json")),
        format!(r#"{{"pid": {pid}, "cwd": "/", "log": "/x", "inicio": 1.0}}"#),
    )
    .unwrap();
    let b = Background::new(Some(dir.clone())).with_boot(Some(2.0));
    assert_eq!(b.state(&pid.to_string()).unwrap(), "dead");
    let b2 = Background::new(Some(dir.clone())).with_boot(None);
    assert_eq!(b2.state(&pid.to_string()).unwrap(), "alive");
    let _ = std::fs::remove_dir_all(dir);
}
