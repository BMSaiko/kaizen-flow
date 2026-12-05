use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

use kf_vault::cmd::wez::{self, RunErr, RunOut, Sys};
use serde_json::Value;

struct Replay {
    calls: RefCell<Vec<Vec<String>>>,
    replies: RefCell<VecDeque<Value>>,
    env: BTreeMap<String, String>,
    stdin: String,
    lines: RefCell<VecDeque<String>>,
    out: RefCell<String>,
    err: RefCell<String>,
}

impl Sys for Replay {
    fn run(&self, argv: &[String], _timeout_s: u64) -> Result<RunOut, RunErr> {
        self.calls.borrow_mut().push(argv.to_vec());
        let r = self
            .replies
            .borrow_mut()
            .pop_front()
            .expect("unexpected command");
        match r.get("raise").and_then(Value::as_str) {
            Some("notfound") => Err(RunErr::NotFound),
            Some("timeout") => Err(RunErr::Timeout),
            _ => Ok(RunOut {
                code: r["rc"].as_i64().unwrap_or(0) as i32,
                stdout: r["out"].as_str().unwrap_or("").to_string(),
                stderr: r["err"].as_str().unwrap_or("").to_string(),
            }),
        }
    }
    fn env(&self, key: &str) -> Option<String> {
        match self.env.get(key) {
            Some(v) => Some(v.clone()),
            None if key == "HOME" => Some("/home/bms".to_string()),
            None => None,
        }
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

const DIRS: [&str; 3] = ["cfg", "repo", "layouts"];

fn subst(s: &str, dirs: &BTreeMap<String, String>) -> String {
    let mut o = s.to_string();
    for (k, v) in dirs {
        o = o.replace(&format!("{{{k}}}"), v);
    }
    o
}

fn unsubst(s: &str, dirs: &BTreeMap<String, String>) -> String {
    let mut o = s.to_string();
    let mut items: Vec<_> = dirs.iter().collect();
    items.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (k, v) in items {
        o = o.replace(v.as_str(), &format!("{{{k}}}"));
    }
    o
}

fn write_files(root: &Path, files: &Value) {
    if let Some(m) = files.as_object() {
        for (d, entries) in m {
            let base = root.join(d);
            std::fs::create_dir_all(&base).unwrap();
            for (rel, content) in entries.as_object().unwrap() {
                let f = base.join(rel);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, content.as_str().unwrap().as_bytes()).unwrap();
            }
        }
    }
}

fn cut_json(s: &str) -> String {
    let marker = "JSON inválido:";
    s.split_inclusive('\n')
        .map(|l| match l.find(marker) {
            Some(i) => format!("{}\n", &l[..i + marker.len()]),
            None => l.to_string(),
        })
        .collect()
}

fn run_case(c: &Value) -> Result<(), String> {
    let name = c["name"].as_str().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let mut dirs = BTreeMap::new();
    for d in DIRS {
        dirs.insert(d.to_string(), root.join(d).to_string_lossy().into_owned());
    }
    write_files(&root, &c["files"]);
    let strs = |k: &str| -> Vec<String> {
        c[k].as_array()
            .unwrap()
            .iter()
            .map(|v| subst(v.as_str().unwrap(), &dirs))
            .collect()
    };
    let env: BTreeMap<String, String> = c["env"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), subst(v.as_str().unwrap(), &dirs)))
        .collect();
    let rp = Replay {
        calls: RefCell::new(vec![]),
        replies: RefCell::new(c["replies"].as_array().unwrap().iter().cloned().collect()),
        env,
        stdin: c["stdin"].as_str().unwrap().to_string(),
        lines: RefCell::new(strs("lines").into()),
        out: RefCell::new(String::new()),
        err: RefCell::new(String::new()),
    };
    let rc = wez::run_with(&rp, &strs("args"));
    let want_rc = c["rc"].as_i64().unwrap() as i32;
    if rc != want_rc {
        return Err(format!(
            "{name}: rc {rc} != {want_rc}; stderr={}",
            rp.err.borrow()
        ));
    }
    if want_rc == 2 {
        return Ok(());
    }
    let out = unsubst(&rp.out.borrow(), &dirs);
    let err = unsubst(&rp.err.borrow(), &dirs);
    if name.starts_with("help_") {
        return Ok(());
    }
    let want_out = c["stdout"].as_str().unwrap();
    if cut_json(&out) != cut_json(want_out) {
        return Err(format!("{name}: stdout {out:?} != {:?}", c["stdout"]));
    }
    let want_err = c["stderr"].as_str().unwrap();
    let json_prefix = "não é JSON válido:";
    let err_ok = if name == "pane_ls_bad_json" {
        err.split(json_prefix).next() == want_err.split(json_prefix).next()
            && err.contains(json_prefix)
    } else {
        cut_json(&err) == cut_json(want_err)
    };
    if !err_ok {
        return Err(format!("{name}: stderr {err:?} != {:?}", c["stderr"]));
    }
    let got: Vec<Vec<String>> = rp
        .calls
        .borrow()
        .iter()
        .map(|a| {
            let mut a: Vec<String> = a.iter().map(|x| unsubst(x, &dirs)).collect();
            a[0] = a[0].rsplit('/').next().unwrap().to_string();
            a
        })
        .collect();
    let want: Vec<Vec<String>> = c["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            a.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    if got != want {
        return Err(format!("{name}: calls {got:?} != {want:?}"));
    }
    if name != "layout_open_dev" && !rp.replies.borrow().is_empty() {
        return Err(format!("{name}: unused replies"));
    }
    Ok(())
}

fn golden(prefixes: &[&str]) {
    let raw = include_str!("fixtures/wez/golden.json");
    let cases: Vec<Value> = serde_json::from_str(raw).unwrap();
    let mut failures = vec![];
    let mut n = 0;
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        if !prefixes.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        n += 1;
        if let Err(e) = run_case(c) {
            failures.push(e);
        }
    }
    assert!(n > 0, "no cases for {prefixes:?}");
    assert!(
        failures.is_empty(),
        "{} of {n} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn golden_meta() {
    golden(&["help_", "unknown_", "pane_no_action", "cfg_no_action"]);
}

#[test]
fn golden_pane() {
    golden(&["pane_"]);
}

#[test]
fn golden_send_read() {
    golden(&["send_", "read_"]);
}

#[test]
fn golden_cfg() {
    golden(&["cfg_"]);
}

#[test]
fn golden_layout() {
    golden(&["layout_"]);
}
