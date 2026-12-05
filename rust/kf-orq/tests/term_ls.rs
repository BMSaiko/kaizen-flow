use kf_orq::pane_backend::{Backend, BackendError, Result as BResult};
use kf_orq::term_ls::{json, rows, run_with, text};
use kf_sp::painel_estado::{create_queue, register, transition};
use kf_sp::pane_names;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct Fake {
    alive: Vec<String>,
    error: Option<String>,
}

impl Fake {
    fn boxed(alive: &[&str]) -> Option<Box<dyn Backend>> {
        Some(Box::new(Fake {
            alive: alive.iter().map(|s| s.to_string()).collect(),
            error: None,
        }))
    }

    fn failing(msg: &str) -> Option<Box<dyn Backend>> {
        Some(Box::new(Fake {
            alive: vec![],
            error: Some(msg.to_string()),
        }))
    }
}

impl Backend for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn interactive(&self) -> bool {
        false
    }
    fn open(&self, _cmd: &[String], _cwd: &str, _project: Option<&str>) -> BResult<String> {
        panic!("ls is read only")
    }
    fn list(&self) -> BResult<BTreeMap<String, Option<String>>> {
        match &self.error {
            Some(e) => Err(BackendError(e.clone())),
            None => Ok(self.alive.iter().map(|a| (a.clone(), None)).collect()),
        }
    }
    fn close(&self, _id: &str) -> BResult<bool> {
        panic!("ls never closes panes")
    }
    fn screen(&self, _id: &str) -> String {
        String::new()
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn fixture(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-term-ls-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let order: Vec<String> = ["s1", "s2", "s3"].iter().map(|s| s.to_string()).collect();
    let q = create_queue(Some("prog"), "paralelo", None, &order, Some(&d), None).unwrap();
    register(
        &q,
        "s1",
        Some(&d),
        None,
        &vec![("pane".into(), Some("12".into()))],
    )
    .unwrap();
    transition("s1", "a-correr", None, None, Some(&d), None, false, &vec![]).unwrap();
    register(
        &q,
        "s2",
        Some(&d),
        None,
        &vec![("pane".into(), Some("13".into()))],
    )
    .unwrap();
    transition("s2", "a-correr", None, None, Some(&d), None, false, &vec![]).unwrap();
    d
}

#[test]
fn without_backend_the_alive_column_is_empty() {
    let d = fixture("none");
    let out = text(&rows(Some(&d), None, None));
    assert!(out.starts_with(
        "PAINEL  NOME  SP  FASE  ESTADO    FILA\n12      -     s1  -     a-correr  prog\n"
    ));
    assert!(!out.contains("morto"));
}

#[test]
fn active_sp_without_live_pane_is_dead() {
    let d = fixture("dead");
    let alive = vec!["12".to_string()];
    let rs = rows(Some(&d), None, Some(&alive));
    let out = text(&rs);
    assert!(out.contains("a-correr (morto)"));
    assert_eq!(out.matches("(morto)").count(), 1);
    let j = json(&rs);
    assert!(j.contains("\"vivo\": \"vivo\""));
    assert!(j.contains("\"vivo\": \"morto\""));
    assert!(j.contains("\"vivo\": null"));
}

#[test]
fn queue_filter_and_empty_output() {
    let d = fixture("filter");
    assert_eq!(rows(Some(&d), Some("prog"), None).len(), 3);
    let none = rows(Some(&d), Some("other"), None);
    assert_eq!(text(&none), "sem SPs registados");
    assert_eq!(json(&none), "[]");
}

#[test]
fn live_backend_marks_alive_and_dead_without_writing() {
    let d = fixture("live");
    let before = snapshot(&d);
    let (out, err, rc) = run_with(&args(&[]), Some(&d), Some(Fake::boxed(&["12"])), None);
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    let a1 = out.lines().find(|l| l.contains(" s1 ")).unwrap();
    assert!(!a1.contains("morto"));
    let a2 = out.lines().find(|l| l.contains(" s2 ")).unwrap();
    assert!(a2.contains("morto") && a2.contains("prog"));
    let (_, _, rc) = run_with(&args(&["--json"]), Some(&d), Some(Fake::boxed(&[])), None);
    assert_eq!(rc, 0);
    assert_eq!(snapshot(&d), before);
}

#[test]
fn missing_backend_warns_and_still_lists() {
    let d = fixture("nobackend");
    let (out, err, rc) = run_with(
        &args(&[]),
        Some(&d),
        Some(None),
        Some("sem backend de teste".to_string()),
    );
    assert_eq!(rc, 0);
    assert!(err.contains("sem backend de teste"));
    assert!(out.contains("s1") && out.contains("s2"));
}

#[test]
fn backend_error_and_timeout_warn_and_still_list() {
    let d = fixture("backend-error");
    let (out, err, rc) = run_with(&args(&[]), Some(&d), Some(Fake::failing("boom")), None);
    assert_eq!(rc, 0);
    assert!(err.contains("boom") && out.contains("s1"));
    let (out, err, rc) = run_with(
        &args(&[]),
        Some(&d),
        Some(Fake::failing("timeout after 5s")),
        None,
    );
    assert_eq!(rc, 0);
    assert!(err.to_lowercase().contains("timeout") && out.contains("s1"));
}

#[test]
fn json_has_stable_field_order_and_queue_filter() {
    let d = fixture("json");
    let (out, _, rc) = run_with(
        &args(&["--json"]),
        Some(&d),
        Some(Fake::boxed(&["12"])),
        None,
    );
    assert_eq!(rc, 0);
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let list = parsed.as_array().unwrap();
    assert_eq!(list.len(), 3);
    for r in list {
        let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["painel", "nome", "slug", "fila", "fase", "estado", "pergunta", "vivo"]
        );
    }
    let (out, _, _) = run_with(
        &args(&["--fila", "prog", "--json"]),
        Some(&d),
        Some(Fake::boxed(&[])),
        None,
    );
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(parsed.as_array().unwrap().len(), 3);
    let (out, _, _) = run_with(
        &args(&["--fila=none", "--json"]),
        Some(&d),
        Some(Fake::boxed(&[])),
        None,
    );
    assert_eq!(out.trim(), "[]");
}

#[test]
fn empty_state_lists_nothing_with_rc_zero() {
    let d = std::env::temp_dir().join(format!("kf-term-ls-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (out, _, rc) = run_with(&args(&[]), Some(&d), Some(Fake::boxed(&[])), None);
    assert_eq!(rc, 0);
    assert!(out.contains("sem SPs"));
    let (out, _, rc) = run_with(&args(&["--json"]), Some(&d), Some(Fake::boxed(&[])), None);
    assert_eq!(rc, 0);
    assert_eq!(out.trim(), "[]");
}

#[test]
fn invalid_argument_exits_two() {
    let d = fixture("badarg");
    let (_, err, rc) = run_with(&args(&["--nope"]), Some(&d), Some(Fake::boxed(&[])), None);
    assert_eq!(rc, 2);
    assert!(err.contains("unrecognized arguments"));
}

#[test]
fn name_column_and_main_pane_without_sp() {
    let d = fixture("names");
    let sb = d.to_string_lossy().to_string();
    for (name, pane, role, slug, cwd) in [
        ("sp-s1", "12", "sp", "s1", "/wt"),
        ("kaizen", "5", "livre", "kaizen", sb.as_str()),
    ] {
        pane_names::register(&pane_names::Register {
            name,
            backend: "fake",
            pane,
            cwd,
            role,
            slug,
            root: Some(&d),
            sb_root: Some(&sb),
        })
        .unwrap();
    }
    let alive = vec!["5".to_string(), "12".to_string(), "13".to_string()];
    let rs = rows(Some(&d), None, Some(&alive));
    let s1 = rs.iter().find(|r| r[2].as_deref() == Some("s1")).unwrap();
    assert_eq!(s1[1].as_deref(), Some("sp-s1"));
    let s2 = rs.iter().find(|r| r[2].as_deref() == Some("s2")).unwrap();
    assert!(s2[1].is_none());
    let main: Vec<_> = rs
        .iter()
        .filter(|r| r[1].as_deref() == Some("kaizen"))
        .collect();
    assert_eq!(main.len(), 1);
    assert_eq!(main[0][0].as_deref(), Some("5"));
    assert!(main[0][2].is_none());
    assert_eq!(main[0][7].as_deref(), Some("vivo"));
    assert!(text(&rs)
        .lines()
        .next()
        .unwrap()
        .starts_with("PAINEL  NOME"));
    let dead = rows(Some(&d), None, Some(&["12".to_string(), "13".to_string()]));
    assert!(dead.iter().all(|r| r[1].as_deref() != Some("kaizen")));
}
