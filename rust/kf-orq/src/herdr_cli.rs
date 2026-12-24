use crate::herdr::{Exec, HerdrErro, HerdrOps, Real};
use serde_json::{json, Value};

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn need<'a>(args: &'a Value, key: &str) -> Result<&'a str, HerdrErro> {
    text(args, key).ok_or_else(|| HerdrErro {
        code: "missing_argument".into(),
        msg: key.into(),
    })
}

fn words(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|v| {
            v.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn failure(msg: String) -> HerdrErro {
    HerdrErro {
        code: "failed".into(),
        msg,
    }
}

pub fn call<E: Exec>(ops: &HerdrOps<E>, method: &str, args: &Value) -> Result<Value, HerdrErro> {
    match method {
        "painel_novo" => {
            let max = args.get("max_panes").and_then(Value::as_u64).unwrap_or(2) as usize;
            let per_project = args
                .get("workspace_por_projeto")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let pane = ops.panel_new(
                need(args, "cwd")?,
                text(args, "projeto"),
                max,
                per_project,
                text(args, "origem"),
            );
            Ok(json!({ "pane": pane }))
        }
        "correr" => {
            let cmd = words(args, "cmd");
            ops.correr(need(args, "pane")?, &refs(&cmd))
                .map(|_| json!({}))
                .map_err(failure)
        }
        "lancar_agente" => {
            let cmd = words(args, "cmd");
            ops.launch_agent(need(args, "pane")?, need(args, "cwd")?, &refs(&cmd))
                .map(|_| json!({}))
                .map_err(failure)
        }
        "prompt" => {
            let until = words(args, "ate");
            let wait = args
                .get("esperar")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let timeout = args.get("timeout_ms").and_then(Value::as_u64);
            ops.prompt(
                need(args, "alvo")?,
                need(args, "texto")?,
                wait,
                &refs(&until),
                timeout,
            )
        }
        "esperar" => {
            let until = words(args, "ate");
            let timeout = args.get("timeout_ms").and_then(Value::as_u64);
            ops.esperar(need(args, "alvo")?, &refs(&until), timeout)
        }
        "paineis" => Ok(Value::Array(ops.paineis())),
        "workspace_para" => {
            let (workspace, root) = ops.workspace_for(need(args, "cwd")?, text(args, "projeto"));
            Ok(json!({ "workspace": workspace, "root_pane": root }))
        }
        "repo_do_projeto" => {
            Ok(json!({ "repo": HerdrOps::<E>::project_repo(need(args, "projeto")?) }))
        }
        "raiz_repo" => Ok(json!({ "raiz": HerdrOps::<E>::repo_root(need(args, "cwd")?) })),
        other => Err(HerdrErro {
            code: "unknown_method".into(),
            msg: other.into(),
        }),
    }
}

pub fn run_with<E: Exec>(ops: &HerdrOps<E>, args: &[String]) -> (String, i32) {
    let Some(method) = args.first() else {
        return (
            json!({"ok": false, "code": "usage", "message": "kf herdr <method> [json]"})
                .to_string(),
            2,
        );
    };
    let parsed = match args.get(1) {
        Some(raw) => serde_json::from_str::<Value>(raw),
        None => Ok(json!({})),
    };
    let Ok(parsed) = parsed else {
        return (
            json!({"ok": false, "code": "bad_json", "message": "invalid arguments"}).to_string(),
            2,
        );
    };
    match call(ops, method, &parsed) {
        Ok(result) => (json!({"ok": true, "result": result}).to_string(), 0),
        Err(e) => (
            json!({"ok": false, "code": e.code, "message": e.msg}).to_string(),
            1,
        ),
    }
}

pub fn run(args: &[String]) -> (String, i32) {
    run_with(&HerdrOps::new(Real), args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::herdr::Resp;
    use std::cell::RefCell;

    #[derive(Default)]
    struct State {
        calls: Vec<Vec<String>>,
        workspaces: Vec<(String, String)>,
        panes: Vec<(String, String, String)>,
        agents: Vec<Value>,
        counter: usize,
    }

    struct Fake {
        state: RefCell<State>,
        agent_status: &'static str,
    }

    impl Fake {
        fn new(agent_status: &'static str) -> Self {
            Self {
                state: RefCell::new(State::default()),
                agent_status,
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.state.borrow().calls.clone()
        }

        fn flag(a: &[String], name: &str) -> Option<String> {
            a.iter()
                .position(|x| x == name)
                .and_then(|i| a.get(i + 1).cloned())
        }

        fn new_pane(st: &mut State, ws: &str, tab: &str) -> String {
            st.counter += 1;
            let id = format!("{ws}:p{}", st.counter);
            st.panes.push((id.clone(), ws.into(), tab.into()));
            id
        }

        fn handle(&self, a: &[String]) -> Result<Value, &'static str> {
            let mut st = self.state.borrow_mut();
            let g = a[0].as_str();
            let c = a.get(1).map(String::as_str).unwrap_or("");
            match (g, c) {
                ("workspace", "list") => Ok(json!({"workspaces": st.workspaces.iter()
                    .map(|(i, l)| json!({"workspace_id": i, "label": l})).collect::<Vec<_>>()})),
                ("workspace", "create") => {
                    let ws = format!("w{}", st.workspaces.len() + 1);
                    st.workspaces
                        .push((ws.clone(), Self::flag(a, "--label").unwrap_or_default()));
                    let pane = Self::new_pane(&mut st, &ws, &format!("{ws}:t1"));
                    Ok(json!({"workspace": {"workspace_id": ws}, "root_pane": {"pane_id": pane}}))
                }
                ("tab", "create") => {
                    let ws = Self::flag(a, "--workspace").unwrap_or_else(|| "w1".into());
                    let tab = format!("{ws}:t{}", 100 + st.counter);
                    let pane = Self::new_pane(&mut st, &ws, &tab);
                    Ok(json!({"root_pane": {"pane_id": pane}}))
                }
                ("pane", "split") => {
                    let (ws, tab) = st
                        .panes
                        .iter()
                        .find(|(p, _, _)| p == &a[2])
                        .map(|(_, w, t)| (w.clone(), t.clone()))
                        .ok_or("pane_not_found")?;
                    let pane = Self::new_pane(&mut st, &ws, &tab);
                    Ok(json!({"pane": {"pane_id": pane}}))
                }
                ("pane", "list") => Ok(json!({"panes": st.panes.iter()
                    .map(|(p, w, t)| json!({"pane_id": p, "workspace_id": w, "tab_id": t})).collect::<Vec<_>>()})),
                ("pane", "run") => {
                    if a[3].contains("command claude") {
                        let status = self.agent_status;
                        st.agents.push(json!({"pane_id": a[2], "agent": "claude", "agent_status": status, "completion_seq": 0}));
                    }
                    Ok(json!({"type": "ok"}))
                }
                ("pane", "close") => {
                    st.panes.retain(|(p, _, _)| p != &a[2]);
                    st.agents.retain(|x| x["pane_id"] != a[2]);
                    Ok(json!({"type": "ok"}))
                }
                ("pane", _) | ("tab", "focus") | ("workspace", "report-metadata") => {
                    Ok(json!({"type": "ok"}))
                }
                ("agent", "list") => Ok(json!({"agents": st.agents.clone()})),
                ("agent", "rename") => {
                    if let Some(x) = st.agents.iter_mut().find(|x| x["pane_id"] == a[2]) {
                        x["name"] = json!(a[3]);
                    }
                    Ok(json!({"type": "ok"}))
                }
                ("agent", "prompt") | ("agent", "wait") => {
                    let Some(x) = st.agents.iter_mut().find(|x| x["pane_id"] == a[2]) else {
                        return Err("agent_not_found");
                    };
                    if c == "prompt" {
                        if x["agent_status"] == "blocked" {
                            return Err("agent_blocked");
                        }
                        x["agent_status"] = json!("idle");
                        x["completion_seq"] = json!(x["completion_seq"].as_u64().unwrap_or(0) + 1);
                    }
                    Ok(json!({"agent": x.clone()}))
                }
                _ => Err("unknown_command"),
            }
        }
    }

    impl Exec for Fake {
        fn exec(&self, argv: &[String]) -> Result<Resp, String> {
            self.state.borrow_mut().calls.push(argv.to_vec());
            let (rc, body) = match self.handle(argv) {
                Ok(r) => (0, json!({"id": "cli:fake", "result": r})),
                Err(code) => (
                    1,
                    json!({"id": "cli:fake", "error": {"code": code, "message": "fake"}}),
                ),
            };
            Ok(Resp {
                rc,
                stdout: body.to_string(),
                stderr: String::new(),
            })
        }
    }

    fn ops(status: &'static str) -> HerdrOps<Fake> {
        HerdrOps::new(Fake::new(status))
    }

    fn launch(o: &HerdrOps<Fake>) -> String {
        let pane = o.panel_new("/w", None, 2, false, None).unwrap();
        o.launch_agent(&pane, "/w", &["claude"]).unwrap();
        pane
    }

    #[test]
    fn creates_workspace_then_reuses_it() {
        let o = ops("idle");
        let p1 = o
            .panel_new("/tmp/no-repo-xyz", None, 2, true, None)
            .unwrap();
        let p2 = o
            .panel_new("/tmp/no-repo-xyz", None, 2, true, None)
            .unwrap();
        assert_ne!(p1, p2);
        assert_eq!(o.exec.state.borrow().workspaces.len(), 1);
        assert_eq!(o.exec.calls().last().unwrap()[..2], ["tab", "create"]);
    }

    #[test]
    fn prompt_and_wait_pass_flags() {
        let o = ops("idle");
        let p = launch(&o);
        let a = o.prompt(&p, "/michi x", true, &[], Some(1000)).unwrap();
        assert_eq!(a["completion_seq"], 1);
        assert!(o
            .exec
            .calls()
            .last()
            .unwrap()
            .contains(&"--wait".to_string()));
        let w = o.esperar(&p, &["idle", "done"], Some(5)).unwrap();
        assert_eq!(w["agent_status"], "idle");
        let last = o.exec.calls().last().unwrap().clone();
        assert_eq!(
            last[last.len() - 4..],
            ["--until", "done", "--timeout", "5"]
        );
    }

    #[test]
    fn prompt_error_codes() {
        let o = ops("blocked");
        let p = launch(&o);
        assert_eq!(
            o.prompt(&p, "x", false, &[], None).unwrap_err().code,
            "agent_blocked"
        );
        let o = ops("idle");
        assert_eq!(
            o.prompt("w1:p1", "x", false, &[], None).unwrap_err().code,
            "agent_not_found"
        );
    }

    #[test]
    fn rename_metadata_focus_close() {
        let o = ops("idle");
        let p = launch(&o);
        o.renomear_agente(&p, "sp1");
        assert_eq!(o.agentes()[0].1["name"], "sp1");
        o.metadata(&p, "kf", "SP x");
        o.foco_tab("w1:t1");
        o.fechar(&p);
        assert!(o.agentes().is_empty());
        assert!(o.paineis().is_empty());
    }

    #[test]
    fn workspace_metadata_argv() {
        let o = ops("idle");
        o.workspace_metadata("w1", "sp-fila", "fila 1/3 · 2 vagas");
        let want: Vec<String> = [
            "workspace",
            "report-metadata",
            "--source",
            "sp-fila",
            "--token",
            "fila=fila 1/3 · 2 vagas",
            "w1",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect();
        assert!(o.exec.calls().contains(&want));
    }

    #[test]
    fn cli_protocol_ok_and_error() {
        let o = ops("blocked");
        let p = launch(&o);
        let args = vec![
            "prompt".to_string(),
            json!({"alvo": p, "texto": "x"}).to_string(),
        ];
        let (out, rc) = run_with(&o, &args);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            (rc, v["ok"].clone(), v["code"].clone()),
            (1, json!(false), json!("agent_blocked"))
        );
        let (out, rc) = run_with(&o, &["paineis".to_string()]);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!((rc, v["result"].as_array().unwrap().len()), (0, 1));
    }

    #[test]
    fn cli_protocol_rejects_bad_input() {
        let o = ops("idle");
        assert_eq!(run_with(&o, &[]).1, 2);
        assert_eq!(run_with(&o, &["paineis".into(), "{".into()]).1, 2);
        assert_eq!(run_with(&o, &["nope".into()]).1, 1);
        assert_eq!(run_with(&o, &["prompt".into(), "{}".into()]).1, 1);
    }

    #[test]
    fn cli_painel_novo_returns_pane() {
        let o = ops("idle");
        let (out, rc) = run_with(
            &o,
            &[
                "painel_novo".into(),
                json!({"cwd": "/w", "workspace_por_projeto": false}).to_string(),
            ],
        );
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!((rc, v["result"]["pane"].is_string()), (0, true));
    }

    fn seeded(workspaces: &[(&str, &str)], panes: &[(&str, &str, &str)]) -> HerdrOps<Fake> {
        let f = Fake::new("idle");
        {
            let mut st = f.state.borrow_mut();
            st.workspaces = workspaces
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
            st.panes = panes
                .iter()
                .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
                .collect();
            st.counter = 8;
        }
        HerdrOps::new(f)
    }

    fn git_repo(dir: &std::path::Path) -> String {
        let root = dir.join("projx");
        std::fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| {
            let st = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .output()
                .unwrap();
            assert!(st.status.success());
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "i"]);
        root.to_string_lossy().into_owned()
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = kf_test::scratch(&format!("kf-herdr-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn created(o: &HerdrOps<Fake>, kind: &str) -> usize {
        o.exec
            .calls()
            .iter()
            .filter(|c| c[..2] == [kind, "create"] || c[..2] == [kind, "split"])
            .count()
    }

    #[test]
    fn new_workspace_for_repo_without_one() {
        let dir = scratch("new-ws");
        let root = git_repo(&dir);
        let o = seeded(&[], &[]);
        let pane = o.panel_new(&root, None, 2, true, None).unwrap();
        assert!(pane.starts_with("w1:"));
        let calls = o.exec.calls();
        let create = calls
            .iter()
            .find(|c| c[..2] == ["workspace", "create"])
            .unwrap();
        assert_eq!(
            create[create.len() - 3..],
            ["--label", "projx", "--no-focus"]
        );
    }

    #[test]
    fn existing_workspace_is_reused_with_tab_create() {
        let dir = scratch("reuse");
        let root = git_repo(&dir);
        let o = seeded(&[("w5", "projx")], &[]);
        let pane = o.panel_new(&root, None, 2, true, None).unwrap();
        assert!(pane.starts_with("w5:"));
        assert_eq!(created(&o, "workspace"), 0);
        assert!(o
            .exec
            .calls()
            .iter()
            .any(|c| c.starts_with(&["tab", "create", "--workspace", "w5"].map(String::from))));
    }

    #[test]
    fn worktree_uses_main_repo_workspace() {
        let dir = scratch("wt");
        let root = git_repo(&dir);
        let wt = dir.join("wt-projx");
        let st = std::process::Command::new("git")
            .args(["-C", &root, "worktree", "add", "-q", "-b", "agent/x"])
            .arg(&wt)
            .output()
            .unwrap();
        assert!(st.status.success());
        let o = seeded(&[("w5", "projx")], &[]);
        let pane = o
            .panel_new(&wt.to_string_lossy(), None, 2, true, None)
            .unwrap();
        assert!(pane.starts_with("w5:"));
        assert_eq!(created(&o, "workspace"), 0);
        let calls = o.exec.calls();
        let create = calls.iter().find(|c| c[..2] == ["tab", "create"]).unwrap();
        assert_eq!(
            create[2..],
            [
                "--workspace",
                "w5",
                "--cwd",
                &*wt.to_string_lossy(),
                "--no-focus"
            ]
        );
    }

    #[test]
    fn new_workspace_for_a_worktree_starts_in_the_worktree() {
        let dir = scratch("wt-new-ws");
        let root = git_repo(&dir);
        let wt = dir.join("wt-projx");
        let st = std::process::Command::new("git")
            .args(["-C", &root, "worktree", "add", "-q", "-b", "agent/x"])
            .arg(&wt)
            .output()
            .unwrap();
        assert!(st.status.success());
        let wt = wt.to_string_lossy().into_owned();
        let o = seeded(&[], &[]);
        o.panel_new(&wt, None, 2, true, None).unwrap();
        let calls = o.exec.calls();
        let create = calls
            .iter()
            .find(|c| c[..2] == ["workspace", "create"])
            .unwrap();
        assert_eq!(
            create[2..],
            ["--cwd", &wt, "--label", "projx", "--no-focus"]
        );
    }

    #[test]
    fn origin_in_other_workspace_never_splits() {
        let dir = scratch("other");
        let root = git_repo(&dir);
        let o = seeded(&[("w5", "projx")], &[("w1:p1", "w1", "w1:t1")]);
        o.panel_new(&root, None, 2, true, Some("w1:p1")).unwrap();
        assert_eq!(created(&o, "pane"), 0);
    }

    #[test]
    fn origin_in_project_workspace_splits_until_full() {
        let dir = scratch("split");
        let root = git_repo(&dir);
        let o = seeded(&[("w5", "projx")], &[("w5:p1", "w5", "w5:t1")]);
        let pane = o.panel_new(&root, None, 2, true, Some("w5:p1")).unwrap();
        assert!(pane.starts_with("w5:"));
        assert!(o.exec.calls().iter().any(|c| c[..2] == ["pane", "split"]));
        let full = seeded(
            &[("w5", "projx")],
            &[("w5:p1", "w5", "w5:t1"), ("w5:p2", "w5", "w5:t1")],
        );
        full.panel_new(&root, None, 2, true, Some("w5:p1")).unwrap();
        assert!(!full
            .exec
            .calls()
            .iter()
            .any(|c| c[..2] == ["pane", "split"]));
    }

    #[test]
    fn full_tab_creates_tab_in_origin_workspace() {
        let o = seeded(
            &[],
            &[
                ("w1:p1", "w1", "w1:t1"),
                ("w1:p3", "w1", "w1:t1"),
                ("w1:p2", "w1", "w1:t2"),
            ],
        );
        o.panel_new("/w", None, 2, false, Some("w1:p1")).unwrap();
        let calls = o.exec.calls();
        assert!(calls
            .iter()
            .any(|c| c.starts_with(&["tab", "create", "--workspace", "w1"].map(String::from))));
        assert_eq!(created(&o, "pane"), 0);
    }

    #[test]
    fn max_panes_is_configurable() {
        let o = seeded(&[], &[("w1:p1", "w1", "w1:t1"), ("w1:p3", "w1", "w1:t1")]);
        o.panel_new("/w", None, 3, false, Some("w1:p1")).unwrap();
        assert!(o.exec.calls().iter().any(|c| c[..2] == ["pane", "split"]));
        assert!(!o
            .exec
            .calls()
            .iter()
            .any(|c| c[..2] == ["workspace", "list"]));
    }

    #[test]
    fn empty_pane_list_creates_tab_without_split() {
        let o = seeded(&[], &[]);
        o.panel_new("/w", None, 2, false, Some("w1:p1")).unwrap();
        assert!(o.exec.calls().iter().any(|c| c[..2] == ["tab", "create"]));
        assert_eq!(created(&o, "pane"), 0);
    }

    #[test]
    fn code_repo_of_project_names_the_workspace() {
        let dir = scratch("code-root");
        std::fs::create_dir_all(dir.join("meuproj")).unwrap();
        std::env::set_var("SB_CODE_ROOT", &dir);
        let o = seeded(&[], &[]);
        o.panel_new("/wt/x", Some("meuproj"), 2, true, None)
            .unwrap();
        let calls = o.exec.calls();
        let create = calls
            .iter()
            .find(|c| c[..2] == ["workspace", "create"])
            .unwrap();
        assert_eq!(create[3..6], ["/wt/x", "--label", "meuproj"]);
        assert_eq!(HerdrOps::<Fake>::project_repo("inexistente"), None);
        assert_eq!(HerdrOps::<Fake>::project_repo("../x"), None);
        std::env::remove_var("SB_CODE_ROOT");
    }
}
