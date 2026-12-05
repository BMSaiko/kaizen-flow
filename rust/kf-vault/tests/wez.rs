use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::VecDeque;

use kf_vault::cmd::wez::{self, RunErr, RunOut, Sys};

struct Fake {
    calls: RefCell<Vec<Vec<String>>>,
    replies: RefCell<VecDeque<Result<RunOut, RunErr>>>,
    env: BTreeMap<String, String>,
    stdin: String,
    lines: RefCell<VecDeque<String>>,
    out: RefCell<String>,
    err: RefCell<String>,
}

impl Fake {
    fn new() -> Fake {
        Fake {
            calls: RefCell::new(vec![]),
            replies: RefCell::new(VecDeque::new()),
            env: BTreeMap::new(),
            stdin: String::new(),
            lines: RefCell::new(VecDeque::new()),
            out: RefCell::new(String::new()),
            err: RefCell::new(String::new()),
        }
    }

    fn reply(self, stdout: &str) -> Fake {
        self.replies.borrow_mut().push_back(Ok(RunOut {
            code: 0,
            stdout: stdout.into(),
            stderr: String::new(),
        }));
        self
    }

    fn reply_full(self, code: i32, stdout: &str, stderr: &str) -> Fake {
        self.replies.borrow_mut().push_back(Ok(RunOut {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }));
        self
    }

    fn fail(self, e: RunErr) -> Fake {
        self.replies.borrow_mut().push_back(Err(e));
        self
    }

    #[allow(dead_code)]
    fn with_env(mut self, k: &str, v: &str) -> Fake {
        self.env.insert(k.into(), v.into());
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|c| c.join(" ")).collect()
    }

    fn out(&self) -> String {
        self.out.borrow().clone()
    }

    fn err(&self) -> String {
        self.err.borrow().clone()
    }
}

impl Sys for Fake {
    fn run(&self, argv: &[String], _timeout_s: u64) -> Result<RunOut, RunErr> {
        self.calls.borrow_mut().push(argv.to_vec());
        self.replies
            .borrow_mut()
            .pop_front()
            .expect("unexpected command")
    }
    fn env(&self, key: &str) -> Option<String> {
        self.env.get(key).cloned()
    }
    fn stdin_all(&self) -> String {
        self.stdin.clone()
    }
    fn stdin_line(&self) -> Option<String> {
        self.lines.borrow_mut().pop_front()
    }
    fn out(&self, s: &str) {
        self.out.borrow_mut().push_str(s);
    }
    fn err(&self, s: &str) {
        self.err.borrow_mut().push_str(s);
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

const PANES: &str = r#"[
 {"pane_id":1,"tab_title":"Dev","title":"nvim","cwd":"file:///home/u/code","is_active":true},
 {"pane_id":2,"tab_title":"Dev","title":"cargo watch","cwd":"file:///C:/Users/u","is_active":false},
 {"pane_id":3,"tab_title":"Notas","title":"🐙 Notas Diarias","cwd":"","is_active":false}
]"#;

fn run(f: &Fake, a: &[&str]) -> i32 {
    wez::run_with(f, &args(a))
}

#[test]
fn norm_strips_icon_and_normalizes() {
    assert_eq!(wez::norm("🐙 Notas  Diarias_X "), "notas-diarias-x");
    assert_eq!(wez::norm("--Abc--"), "abc");
    assert_eq!(wez::norm("   "), "");
    assert_eq!(wez::norm("ÁRVORE Grande"), "árvore-grande");
}

fn panes() -> Vec<serde_json::Value> {
    serde_json::from_str(PANES).unwrap()
}

#[test]
fn resolve_by_id_exact_prefix_contains() {
    let p = panes();
    assert_eq!(wez::resolve_pane("3", &p), Ok(3));
    assert_eq!(wez::resolve_pane("nvim", &p), Ok(1));
    assert_eq!(wez::resolve_pane("notas-d", &p), Ok(3));
    assert_eq!(wez::resolve_pane("watch", &p), Ok(2));
}

#[test]
fn resolve_errors() {
    let p = panes();
    assert_eq!(
        wez::resolve_pane("9", &p),
        Err("painel 9 não encontrado".into())
    );
    assert_eq!(
        wez::resolve_pane("zzz", &p),
        Err("painel 'zzz' não encontrado (ver `wez pane ls`)".into())
    );
    assert_eq!(
        wez::resolve_pane("🐙", &p),
        Err("nome de painel vazio".into())
    );
    let amb = wez::resolve_pane("dev", &p).unwrap_err();
    assert_eq!(amb, "nome 'dev' ambíguo: 1=Dev, 2=Dev");
}

#[test]
fn resolve_exact_beats_prefix_and_title_beats_tab() {
    let p: Vec<serde_json::Value> = serde_json::from_str(
        r#"[{"pane_id":1,"title":"api","tab_title":"x"},{"pane_id":2,"title":"api-gateway","tab_title":"x"},
            {"pane_id":3,"title":"shell","tab_title":"api"}]"#,
    )
    .unwrap();
    assert_eq!(wez::resolve_pane("api", &p), Ok(1));
}

#[test]
fn pane_ls_table() {
    let f = Fake::new().reply(PANES);
    assert_eq!(run(&f, &["pane", "ls"]), 0);
    assert_eq!(f.calls(), vec!["wezterm cli list --format json"]);
    let out = f.out();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "{:>4}  {:1}  {:22}  {:36}  cwd",
            "id", "*", "separador", "título"
        )
    );
    assert_eq!(
        lines[1],
        format!(
            "{:>4}  {}  {:22}  {:36}  {}",
            1, "*", "Dev", "nvim", "/home/u/code"
        )
    );
    assert_eq!(
        lines[2],
        format!(
            "{:>4}  {}  {:22}  {:36}  {}",
            2, " ", "Dev", "cargo watch", "C:/Users/u"
        )
    );
}

#[test]
fn pane_ls_json() {
    let f = Fake::new().reply(PANES);
    assert_eq!(run(&f, &["pane", "ls", "--json"]), 0);
    let v: serde_json::Value = serde_json::from_str(&f.out()).unwrap();
    assert_eq!(v[0]["id"], 1);
    assert_eq!(v[0]["ativo"], true);
    assert_eq!(v[1]["cwd"], "C:/Users/u");
    assert!(f.out().contains("\n  {\n    \"id\": 1,"));
}

#[test]
fn no_args_prints_help_rc_0() {
    let f = Fake::new();
    assert_eq!(run(&f, &[]), 0);
    assert!(f.out().contains("pane"));
    assert!(f.out().contains("layout"));
    assert!(f.calls().is_empty());
}

#[test]
fn wezterm_errors_become_rc_1() {
    let f = Fake::new().fail(RunErr::NotFound);
    assert_eq!(run(&f, &["pane", "ls"]), 1);
    assert_eq!(f.err(), "wez pane: wezterm não encontrado no PATH\n");

    let f = Fake::new().fail(RunErr::Timeout);
    assert_eq!(run(&f, &["pane", "ls"]), 1);
    assert_eq!(
        f.err(),
        "wez pane: wezterm cli list --format json: sem resposta (tempo > 10s)\n"
    );

    let f = Fake::new().reply_full(3, "", "boom\n");
    assert_eq!(run(&f, &["pane", "ls"]), 1);
    assert_eq!(
        f.err(),
        "wez pane: wezterm cli list --format json (rc 3): boom\n"
    );

    let f = Fake::new().reply("not json");
    assert_eq!(run(&f, &["pane", "ls"]), 1);
    assert!(f
        .err()
        .starts_with("wez pane: output de list não é JSON válido: "));

    let f = Fake::new().reply("{}");
    assert_eq!(run(&f, &["pane", "ls"]), 1);
    assert_eq!(f.err(), "wez pane: output de list não é uma lista JSON\n");
}

#[test]
fn usage_errors_rc_2() {
    let f = Fake::new();
    assert_eq!(run(&f, &["bogus"]), 2);
    assert_eq!(run(&f, &["pane"]), 2);
    assert_eq!(run(&f, &["pane", "ls", "--nope"]), 2);
}
