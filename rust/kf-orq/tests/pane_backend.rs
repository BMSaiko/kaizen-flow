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
fn current_pane_prefers_herdr_and_skips_empty() {
    let full = |k: &str| match k {
        "HERDR_PANE_ID" => Some("h1".to_string()),
        "WEZTERM_PANE" => Some("4".to_string()),
        "TMUX_PANE" => Some("%1".to_string()),
        _ => None,
    };
    assert_eq!(current_pane(&full), Some(("herdr", "h1".to_string())));
    let empty = |k: &str| match k {
        "HERDR_PANE_ID" => Some(String::new()),
        "WEZTERM_PANE" => Some(String::new()),
        "TMUX_PANE" => Some("%1".to_string()),
        _ => None,
    };
    assert_eq!(current_pane(&empty), Some(("tmux", "%1".to_string())));
}

#[test]
fn herdr_options_defaults() {
    let o = HerdrOptions::default();
    assert_eq!(o.max_panes, 2);
    assert!(o.workspace_per_project);
}

#[test]
fn choose_auto_detects_herdr() {
    let env_h = |k: &str| (k == "HERDR_PANE_ID").then(|| "h1".to_string());
    let all = |_: &str| true;
    let b = choose("auto", &env_h, &all, dummy(), None, HerdrOptions::default()).unwrap();
    assert_eq!(b.name(), "herdr");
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
    let w = Wezterm::new(r.clone());
    assert!(w.list().unwrap().is_empty());
    assert!(w.titles().is_empty());
    assert_eq!(w.state("3").unwrap(), "dead");
    let t = Tmux::new(r.clone());
    assert!(t.list().unwrap().is_empty());
    let h = Herdr::new(r, 2, true);
    assert!(h.list().unwrap().is_empty());
}

#[test]
fn tmux_focus_only_on_existing_pane() {
    let f = Fake::new(&[("tmux list-panes", 0, "%1\t/x\n", "")]);
    let b = Tmux::new(f.clone());
    assert!(b.focus("%1").unwrap());
    assert!(!b.focus("%9").unwrap());
    assert!(!f.argvs().iter().any(|a| a.contains("select-pane -t %9")));
    assert!(f.argvs().contains(&"tmux select-pane -t %1".to_string()));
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

struct SeqRunner {
    calls: RefCell<usize>,
    replies: RefCell<Vec<(i32, String, String)>>,
}

impl SeqRunner {
    fn new(replies: Vec<(i32, String, String)>) -> Rc<Self> {
        Rc::new(Self {
            calls: RefCell::new(0),
            replies: RefCell::new(replies),
        })
    }
}

impl Runner for SeqRunner {
    fn run(&self, _: &[&str], _: &[&str]) -> std::result::Result<Output, String> {
        let i = {
            let mut c = self.calls.borrow_mut();
            let i = *c;
            *c += 1;
            i
        };
        match self.replies.borrow().get(i) {
            Some((rc, o, e)) => Ok(Output {
                rc: *rc,
                stdout: o.clone(),
                stderr: e.clone(),
            }),
            None => Ok(Output {
                rc: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        }
    }
}

/// Único teste que toca o env do processo: corre serialmente dentro do teste
/// (set → assert → remove/repor no fim). Os restantes testes que chamam open
/// não afirmam a ausência destas vars.
#[test]
fn open_env_dependent_behaviour() {
    // wezterm devolve o foco ao painel de origem (WEZTERM_PANE)
    std::env::set_var("WEZTERM_PANE", "4");
    let f = Fake::new(&[("wezterm cli spawn", 0, "12\n", "")]);
    let b = Wezterm::new(f.clone());
    assert_eq!(b.open(&["x".into()], "/w", None).unwrap(), "12");
    assert!(f
        .argvs()
        .contains(&"wezterm cli activate-pane --pane-id 4".to_string()));

    // sem WEZTERM_UNIX_SOCKET herdado: erro imediato no primeiro rc≠0
    std::env::remove_var("WEZTERM_UNIX_SOCKET");
    let f = Fake::new(&[("wezterm cli spawn", 1, "", "e1")]);
    let e = Wezterm::new(f)
        .open(&["x".into()], "/w", None)
        .err()
        .unwrap();
    assert!(e.0.contains("e1"));

    // com socket herdado: repete sem WEZTERM_UNIX_SOCKET e devolve o id do segundo
    std::env::set_var("WEZTERM_UNIX_SOCKET", "/sock");
    let seq = SeqRunner::new(vec![
        (1, String::new(), "e1".into()),
        (0, "13\n".into(), String::new()),
    ]);
    assert_eq!(
        Wezterm::new(seq).open(&["x".into()], "/w", None).unwrap(),
        "13"
    );

    // ambos falham: o erro final junta os stderrs
    let seq = SeqRunner::new(vec![
        (1, String::new(), "e1".into()),
        (1, String::new(), "e2".into()),
    ]);
    let e = Wezterm::new(seq)
        .open(&["x".into()], "/w", None)
        .err()
        .unwrap();
    assert!(e.0.contains("e1") && e.0.contains("e2"));
    std::env::remove_var("WEZTERM_UNIX_SOCKET");

    // tmux: -t só quando TMUX_PANE está definido
    std::env::remove_var("TMUX_PANE");
    let f = Fake::new(&[("tmux split-window", 0, "%5\n", "")]);
    assert_eq!(
        Tmux::new(f.clone())
            .open(&["x".into()], "/w", None)
            .unwrap(),
        "%5"
    );
    assert_eq!(
        f.argvs()[0],
        "tmux split-window -d -P -F #{pane_id} -c /w x"
    );
    std::env::set_var("TMUX_PANE", "%9");
    let f = Fake::new(&[("tmux split-window", 0, "%5\n", "")]);
    assert_eq!(
        Tmux::new(f.clone())
            .open(&["x".into()], "/w", None)
            .unwrap(),
        "%5"
    );
    assert_eq!(
        f.argvs()[0],
        "tmux split-window -d -P -F #{pane_id} -t %9 -c /w x"
    );

    // repõe o env
    std::env::remove_var("TMUX_PANE");
    std::env::remove_var("WEZTERM_PANE");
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
        format!(r#"{{"pid": {pid}, "cwd": "/", "log": "/x", "inicio": 1.0}}"#),
    )
    .unwrap();
    let b = Background::new(Some(dir.clone())).with_boot(Some(2.0));
    assert_eq!(b.state(&pid.to_string()).unwrap(), "dead");
    let b2 = Background::new(Some(dir.clone())).with_boot(None);
    assert_eq!(b2.state(&pid.to_string()).unwrap(), "alive");
    let _ = std::fs::remove_dir_all(dir);
}
