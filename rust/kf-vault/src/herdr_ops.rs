#![allow(dead_code)]
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::spcore::proc;

pub const STATES: [&str; 5] = ["idle", "working", "blocked", "done", "unknown"];

#[derive(Debug, Clone, PartialEq)]
pub struct HerdrError {
    pub code: String,
}

impl HerdrError {
    fn new(code: &str, message: &str) -> HerdrError {
        let code = if message.is_empty() {
            code.to_string()
        } else {
            format!("{code}: {message}")
        };
        HerdrError { code }
    }

    pub fn bare_code(&self) -> &str {
        self.code.split(':').next().unwrap_or("")
    }
}

impl std::fmt::Display for HerdrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.code)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

pub type Exec<'a> = &'a dyn Fn(&[String]) -> Result<Output, String>;

pub fn real_exec(argv: &[String]) -> Result<Output, String> {
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let s = proc::run(&refs, None, Duration::from_secs(30))?;
    Ok(Output {
        rc: s.rc,
        stdout: s.stdout,
        stderr: s.stderr,
    })
}

pub fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    let safe = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

pub fn shell_join(parts: &[String]) -> String {
    parts
        .iter()
        .map(|p| shell_quote(p))
        .collect::<Vec<_>>()
        .join(" ")
}

fn strs(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
}

pub struct HerdrOps<'a> {
    pub exec: Exec<'a>,
}

impl<'a> HerdrOps<'a> {
    pub fn new(exec: Exec<'a>) -> HerdrOps<'a> {
        HerdrOps { exec }
    }

    fn call(&self, argv: &[String]) -> Result<Output, String> {
        let mut full = vec!["herdr".to_string()];
        full.extend(argv.iter().cloned());
        (self.exec)(&full)
    }

    pub fn json(&self, argv: &[String]) -> Value {
        let out = match self.call(argv) {
            Ok(o) => o,
            Err(_) => return Value::Object(Default::default()),
        };
        let text = if out.stdout.is_empty() {
            "{}"
        } else {
            out.stdout.as_str()
        };
        match serde_json::from_str::<Value>(text) {
            Ok(d) => match d.get("result") {
                Some(r) if !r.is_null() && r != &Value::Bool(false) => r.clone(),
                _ => Value::Object(Default::default()),
            },
            Err(_) => Value::Object(Default::default()),
        }
    }

    pub fn json_strict(&self, argv: &[String]) -> Result<Value, HerdrError> {
        let out = self
            .call(argv)
            .map_err(|e| HerdrError::new("sem_herdr", &e))?;
        for text in [out.stdout.as_str(), out.stderr.as_str()] {
            let d: Value = match serde_json::from_str(text) {
                Ok(d) => d,
                Err(_) => continue,
            };
            if let Some(err) = d.get("error").filter(|e| !e.is_null()) {
                let code = err.get("code").and_then(Value::as_str).unwrap_or("erro");
                let msg = err.get("message").and_then(Value::as_str).unwrap_or("");
                return Err(HerdrError::new(code, msg));
            }
            if let Some(r) = d.get("result") {
                return Ok(if r.is_null() {
                    Value::Object(Default::default())
                } else {
                    r.clone()
                });
            }
        }
        Err(HerdrError::new("resposta_vazia", out.stderr.trim()))
    }

    pub fn out(&self, argv: &[String]) -> Result<String, String> {
        let r = self.call(argv)?;
        if r.rc != 0 {
            let head: Vec<&str> = argv.iter().take(2).map(String::as_str).collect();
            return Err(format!(
                "herdr {} rc={}: {}",
                head.join(" "),
                r.rc,
                r.stderr.trim()
            ));
        }
        Ok(r.stdout)
    }

    pub fn panes(&self) -> Vec<Value> {
        self.json(&strs(&["pane", "list"]))
            .get("panes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    pub fn panes_of_tab(&self, origin: &str) -> (Option<usize>, Option<String>) {
        let panes = self.panes();
        let o = match panes
            .iter()
            .find(|p| p.get("pane_id").and_then(Value::as_str) == Some(origin))
        {
            Some(o) => o,
            None => return (None, None),
        };
        let tab = match s(o, "tab_id") {
            Some(t) => t,
            None => return (None, None),
        };
        let n = panes
            .iter()
            .filter(|p| p.get("tab_id").and_then(Value::as_str) == Some(tab.as_str()))
            .count();
        (Some(n), s(o, "workspace_id"))
    }

    pub fn project_repo(project: Option<&str>, code_root: Option<&str>) -> Option<String> {
        let p = project?;
        if p.is_empty() || p.contains('/') || p.starts_with('.') {
            return None;
        }
        let root = match code_root.map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => r.to_string(),
            None => format!(
                "{}/Documents/code",
                std::env::var("HOME").unwrap_or_default()
            ),
        };
        let dir = Path::new(&root).join(p);
        dir.is_dir().then(|| dir.to_string_lossy().into_owned())
    }

    pub fn repo_root(cwd: &str) -> Option<String> {
        let r = proc::run(
            &[
                "git",
                "-C",
                cwd,
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
            ],
            None,
            Duration::from_secs(10),
        )
        .ok()?;
        let common = r.stdout.trim().to_string();
        if r.rc != 0 || common.is_empty() {
            return None;
        }
        let trimmed = common.trim_end_matches('/');
        let path = Path::new(trimmed);
        if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
            path.parent().map(|p| p.to_string_lossy().into_owned())
        } else {
            Some(common)
        }
    }

    pub fn workspace_for(
        &self,
        cwd: &str,
        project: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        let code_root = std::env::var("SB_CODE_ROOT").ok();
        let root = Self::project_repo(project, code_root.as_deref())
            .or_else(|| Self::repo_root(cwd))
            .unwrap_or_else(|| cwd.to_string());
        let trimmed = root.trim_end_matches('/');
        let name = Path::new(trimmed)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(&root)
            .to_string();
        let list = self.json(&strs(&["workspace", "list"]));
        let found = list
            .get("workspaces")
            .and_then(Value::as_array)
            .and_then(|ws| {
                ws.iter().find(|w| {
                    w.get("label").and_then(Value::as_str) == Some(name.as_str())
                        && s(w, "workspace_id").is_some()
                })
            })
            .and_then(|w| s(w, "workspace_id"));
        if let Some(ws) = found {
            return (Some(ws), None);
        }
        let res = self.json(&strs(&[
            "workspace",
            "create",
            "--cwd",
            &root,
            "--label",
            &name,
            "--no-focus",
        ]));
        let ws = res.get("workspace").and_then(|w| s(w, "workspace_id"));
        let pane = res.get("root_pane").and_then(|p| s(p, "pane_id"));
        (ws, pane)
    }

    pub fn new_pane(
        &self,
        cwd: &str,
        project: Option<&str>,
        max_panes: usize,
        per_project: bool,
        origin: Option<&str>,
    ) -> Option<String> {
        let (n, ws_origin) = match origin {
            Some(o) => self.panes_of_tab(o),
            None => (None, None),
        };
        let (ws, pane) = if per_project {
            self.workspace_for(cwd, project)
        } else {
            (None, None)
        };
        if pane.is_some() {
            return pane;
        }
        if let (Some(n), Some(o)) = (n, origin) {
            if n < max_panes && (ws.is_none() || ws == ws_origin) {
                let res = self.json(&strs(&[
                    "pane",
                    "split",
                    o,
                    "--direction",
                    "right",
                    "--cwd",
                    cwd,
                    "--no-focus",
                ]));
                return res.get("pane").and_then(|p| s(p, "pane_id"));
            }
        }
        let ws = ws.or(ws_origin);
        let mut argv = strs(&["tab", "create"]);
        if let Some(w) = &ws {
            argv.push("--workspace".to_string());
            argv.push(w.clone());
        }
        argv.extend(strs(&["--cwd", cwd, "--no-focus"]));
        let res = self.json(&argv);
        res.get("root_pane").and_then(|p| s(p, "pane_id"))
    }

    pub fn run_in(&self, pane: &str, cmd: &[String]) -> Result<(), String> {
        self.out(&strs(&[
            "pane",
            "run",
            pane,
            &format!("exec {}", shell_join(cmd)),
        ]))
        .map(|_| ())
    }

    pub fn launch_agent(&self, pane: &str, cwd: &str, cmd: &[String]) -> Result<(), String> {
        let line = format!("cd {} && command {}", shell_quote(cwd), shell_join(cmd));
        self.out(&strs(&["pane", "run", pane, &line])).map(|_| ())
    }

    pub fn rename(&self, pane: &str, text: &str) {
        let _ = self.call(&strs(&["pane", "rename", pane, text]));
    }

    pub fn rename_agent(&self, pane: &str, name: &str) {
        let _ = self.call(&strs(&["agent", "rename", pane, name]));
    }

    pub fn metadata(&self, pane: &str, source: &str, title: &str) {
        let _ = self.call(&strs(&[
            "pane",
            "report-metadata",
            "--source",
            source,
            "--title",
            title,
            pane,
        ]));
    }

    pub fn workspace_of_pane(&self, pane: &str) -> Option<String> {
        self.panes()
            .iter()
            .find(|p| p.get("pane_id").and_then(Value::as_str) == Some(pane))
            .and_then(|p| s(p, "workspace_id"))
    }

    pub fn workspace_metadata(&self, workspace: &str, source: &str, text: &str) {
        let token = format!("fila={text}");
        let _ = self.call(&strs(&[
            "workspace",
            "report-metadata",
            "--source",
            source,
            "--token",
            &token,
            workspace,
        ]));
    }

    pub fn focus_tab(&self, tab: &str) {
        let _ = self.call(&strs(&["tab", "focus", tab]));
    }

    pub fn close(&self, pane: &str) {
        let _ = self.call(&strs(&["pane", "close", pane]));
    }

    pub fn screen(&self, pane: &str) -> String {
        self.call(&strs(&["pane", "read", pane, "--source", "visible"]))
            .map(|o| o.stdout)
            .unwrap_or_default()
    }

    pub fn agents(&self) -> Vec<(String, Value)> {
        self.json(&strs(&["agent", "list"]))
            .get("agents")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| s(x, "pane_id").map(|id| (id, x.clone())))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn status(&self, pane: &str) -> String {
        self.agents()
            .into_iter()
            .find(|(id, _)| id == pane)
            .and_then(|(_, a)| s(&a, "agent_status"))
            .unwrap_or_else(|| "unknown".to_string())
    }

    pub fn wait(
        &self,
        target: &str,
        until: &[&str],
        timeout_ms: Option<u64>,
    ) -> Result<Value, HerdrError> {
        let mut argv = strs(&["agent", "wait", target]);
        for u in until {
            argv.push("--until".to_string());
            argv.push(u.to_string());
        }
        if let Some(t) = timeout_ms.filter(|t| *t > 0) {
            argv.push("--timeout".to_string());
            argv.push(t.to_string());
        }
        Ok(self
            .json_strict(&argv)?
            .get("agent")
            .cloned()
            .filter(|a| !a.is_null())
            .unwrap_or_else(|| Value::Object(Default::default())))
    }

    pub fn prompt(
        &self,
        target: &str,
        text: &str,
        wait: bool,
        until: &[&str],
        timeout_ms: Option<u64>,
    ) -> Result<Value, HerdrError> {
        let mut argv = strs(&["agent", "prompt", target, text]);
        if wait {
            argv.push("--wait".to_string());
        }
        for u in until {
            argv.push("--until".to_string());
            argv.push(u.to_string());
        }
        if let Some(t) = timeout_ms.filter(|t| *t > 0) {
            argv.push("--timeout".to_string());
            argv.push(t.to_string());
        }
        Ok(self
            .json_strict(&argv)?
            .get("agent")
            .cloned()
            .filter(|a| !a.is_null())
            .unwrap_or_else(|| Value::Object(Default::default())))
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct State {
        pub calls: Vec<Vec<String>>,
        pub workspaces: Vec<(String, String)>,
        pub panes: Vec<Value>,
        pub agents: Vec<Value>,
        pub agent_state: String,
        ws: usize,
        tab: usize,
        pane: usize,
    }

    pub struct FakeHerdr {
        pub st: RefCell<State>,
    }

    impl FakeHerdr {
        pub fn new(agent_state: &str) -> FakeHerdr {
            FakeHerdr {
                st: RefCell::new(State {
                    agent_state: agent_state.to_string(),
                    ..Default::default()
                }),
            }
        }

        pub fn exec(&self, argv: &[String]) -> Result<Output, String> {
            self.st.borrow_mut().calls.push(argv.to_vec());
            let a: Vec<String> = argv[1..].to_vec();
            let body = match self.handle(&a) {
                Ok(r) => json!({"id": "cli:fake", "result": r}),
                Err(code) => json!({"id": "cli:fake", "error": {"code": code, "message": "fake"}}),
            };
            let rc = if body.get("error").is_some() { 1 } else { 0 };
            Ok(Output {
                rc,
                stdout: body.to_string(),
                stderr: String::new(),
            })
        }

        fn new_pane(&self, ws: &str, tab: &str, cwd: &str) -> String {
            let mut st = self.st.borrow_mut();
            st.pane += 1;
            let id = format!("{ws}:p{}", st.pane);
            st.panes
                .push(json!({"pane_id": id, "workspace_id": ws, "tab_id": tab, "cwd": cwd}));
            id
        }

        fn handle(&self, a: &[String]) -> Result<Value, String> {
            let g = a[0].as_str();
            let c = a.get(1).map(String::as_str).unwrap_or("");
            let flag = |n: &str| {
                a.iter()
                    .position(|x| x == n)
                    .and_then(|i| a.get(i + 1))
                    .cloned()
            };
            match (g, c) {
                ("workspace", "list") => {
                    let st = self.st.borrow();
                    Ok(
                        json!({"workspaces": st.workspaces.iter().map(|(i, l)| json!({"workspace_id": i, "label": l})).collect::<Vec<_>>()}),
                    )
                }
                ("workspace", "create") => {
                    let (ws, tab) = {
                        let mut st = self.st.borrow_mut();
                        st.ws += 1;
                        let ws = format!("w{}", st.ws);
                        st.workspaces
                            .push((ws.clone(), flag("--label").unwrap_or_default()));
                        let tab = format!("{ws}:t1");
                        (ws, tab)
                    };
                    let p = self.new_pane(&ws, &tab, &flag("--cwd").unwrap_or_default());
                    Ok(json!({"workspace": {"workspace_id": ws}, "root_pane": {"pane_id": p}}))
                }
                ("tab", "create") => {
                    let ws = flag("--workspace")
                        .or_else(|| self.st.borrow().workspaces.first().map(|w| w.0.clone()))
                        .unwrap_or_else(|| "w1".into());
                    let n = {
                        let mut st = self.st.borrow_mut();
                        st.tab += 1;
                        100 + st.tab
                    };
                    let p = self.new_pane(
                        &ws,
                        &format!("{ws}:t{n}"),
                        &flag("--cwd").unwrap_or_default(),
                    );
                    Ok(json!({"root_pane": {"pane_id": p}}))
                }
                ("pane", "split") => {
                    let o = self
                        .st
                        .borrow()
                        .panes
                        .iter()
                        .find(|p| p["pane_id"] == a[2])
                        .cloned()
                        .ok_or("pane_not_found")?;
                    let p = self.new_pane(
                        o["workspace_id"].as_str().unwrap(),
                        o["tab_id"].as_str().unwrap(),
                        &flag("--cwd").unwrap_or_default(),
                    );
                    Ok(json!({"pane": {"pane_id": p}}))
                }
                ("pane", "list") => Ok(json!({"panes": self.st.borrow().panes.clone()})),
                ("pane", "run") => {
                    if a[3].contains("command claude") {
                        let mut st = self.st.borrow_mut();
                        let state = st.agent_state.clone();
                        st.agents.push(json!({"pane_id": a[2], "agent": "claude", "agent_status": state, "completion_seq": 0}));
                    }
                    Ok(json!({"type": "ok"}))
                }
                ("pane", "rename")
                | ("pane", "report-metadata")
                | ("workspace", "report-metadata")
                | ("tab", "focus")
                | ("pane", "read") => Ok(json!({"type": "ok"})),
                ("pane", "close") => {
                    let mut st = self.st.borrow_mut();
                    st.panes.retain(|p| p["pane_id"] != a[2]);
                    st.agents.retain(|p| p["pane_id"] != a[2]);
                    Ok(json!({"type": "ok"}))
                }
                ("agent", "list") => Ok(json!({"agents": self.st.borrow().agents.clone()})),
                ("agent", "rename") => {
                    let mut st = self.st.borrow_mut();
                    let ag = st
                        .agents
                        .iter_mut()
                        .find(|p| p["pane_id"] == a[2])
                        .ok_or("agent_not_found")?;
                    ag["name"] = json!(a[3]);
                    Ok(json!({"type": "ok"}))
                }
                ("agent", "prompt") | ("agent", "wait") => {
                    let mut st = self.st.borrow_mut();
                    let ag = st
                        .agents
                        .iter_mut()
                        .find(|p| p["pane_id"] == a[2])
                        .ok_or("agent_not_found")?;
                    if c == "prompt" {
                        if ag["agent_status"] == "blocked" {
                            return Err("agent_blocked".into());
                        }
                        ag["agent_status"] = json!("idle");
                        let n = ag["completion_seq"].as_i64().unwrap_or(0) + 1;
                        ag["completion_seq"] = json!(n);
                    }
                    Ok(json!({"agent": ag.clone()}))
                }
                _ => Err("comando_desconhecido".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeHerdr;
    use super::*;

    fn tmpdir(name: &str) -> String {
        let d = std::env::temp_dir().join(format!("kf-herdr-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().into_owned()
    }

    fn last(f: &FakeHerdr) -> Vec<String> {
        f.st.borrow().calls.last().cloned().unwrap()
    }

    #[test]
    fn new_pane_creates_workspace_and_reuses() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        let dir = tmpdir("a");
        let p1 = o.new_pane(&dir, None, 2, true, None).unwrap();
        assert_eq!(f.st.borrow().workspaces.len(), 1);
        let p2 = o.new_pane(&dir, None, 2, true, None).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(f.st.borrow().workspaces.len(), 1);
        assert_eq!(&last(&f)[1..3], ["tab", "create"]);
    }

    #[test]
    fn new_pane_without_id_is_none() {
        let ex = |_: &[String]| {
            Ok(Output {
                rc: 0,
                stdout: "{}".into(),
                stderr: String::new(),
            })
        };
        let o = HerdrOps::new(&ex);
        assert_eq!(o.new_pane("/x", None, 2, false, None), None);
    }

    #[test]
    fn launch_agent_uses_cd_and_command() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        let p = o.new_pane(&tmpdir("b"), None, 2, true, None).unwrap();
        o.launch_agent(&p, "/work/wt", &strs(&["claude", "--model", "haiku"]))
            .unwrap();
        assert_eq!(
            last(&f).last().unwrap(),
            "cd /work/wt && command claude --model haiku"
        );
        assert_eq!(o.status(&p), "idle");
    }

    #[test]
    fn status_unknown_without_agent() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        assert_eq!(HerdrOps::new(&ex).status("w9:p9"), "unknown");
    }

    #[test]
    fn prompt_and_wait() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        let p = o.new_pane("/w", None, 2, false, None).unwrap();
        o.launch_agent(&p, "/w", &strs(&["claude"])).unwrap();
        let a = o.prompt(&p, "/michi x", true, &[], Some(1000)).unwrap();
        assert_eq!(a["completion_seq"], 1);
        assert!(last(&f).contains(&"--wait".to_string()));
        let w = o.wait(&p, &["idle", "done"], Some(5)).unwrap();
        assert_eq!(w["agent_status"], "idle");
        let l = last(&f);
        assert_eq!(&l[l.len() - 4..], ["--until", "done", "--timeout", "5"]);
    }

    #[test]
    fn prompt_blocked_raises_code() {
        let f = FakeHerdr::new("blocked");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        let p = o.new_pane("/w", None, 2, false, None).unwrap();
        o.launch_agent(&p, "/w", &strs(&["claude"])).unwrap();
        let e = o.prompt(&p, "x", false, &[], None).unwrap_err();
        assert_eq!(e.bare_code(), "agent_blocked");
    }

    #[test]
    fn prompt_missing_agent() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let e = HerdrOps::new(&ex)
            .prompt("w1:p1", "x", false, &[], None)
            .unwrap_err();
        assert_eq!(e.bare_code(), "agent_not_found");
    }

    #[test]
    fn rename_metadata_close() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        let p = o.new_pane("/w", None, 2, false, None).unwrap();
        o.launch_agent(&p, "/w", &strs(&["claude"])).unwrap();
        o.rename_agent(&p, "sp1");
        let ag = o.agents();
        assert_eq!(ag.iter().find(|(id, _)| id == &p).unwrap().1["name"], "sp1");
        o.metadata(&p, "kf", "SP x");
        o.close(&p);
        assert!(o.agents().iter().all(|(id, _)| id != &p));
        assert!(o.panes().iter().all(|x| x["pane_id"] != p.as_str()));
    }

    #[test]
    fn workspace_metadata_and_workspace_of_pane() {
        let f = FakeHerdr::new("idle");
        let ex = |a: &[String]| f.exec(a);
        let o = HerdrOps::new(&ex);
        o.workspace_metadata("w1", "sp-fila", "fila 1/3 · 2 vagas");
        let want = strs(&[
            "herdr",
            "workspace",
            "report-metadata",
            "--source",
            "sp-fila",
            "--token",
            "fila=fila 1/3 · 2 vagas",
            "w1",
        ]);
        assert!(f.st.borrow().calls.contains(&want));
        assert_eq!(o.workspace_of_pane("nao-existe"), None);
    }

    #[test]
    fn quoting_matches_shlex() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\"'\"'s'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(
            shell_join(&strs(&["claude", "--model", "x y"])),
            "claude --model 'x y'"
        );
    }

    #[test]
    fn json_strict_empty_response() {
        let ex = |_: &[String]| {
            Ok(Output {
                rc: 0,
                stdout: String::new(),
                stderr: " boom ".into(),
            })
        };
        let e = HerdrOps::new(&ex)
            .json_strict(&strs(&["agent", "list"]))
            .unwrap_err();
        assert_eq!(e.code, "resposta_vazia: boom");
    }

    #[test]
    fn out_fails_on_nonzero_rc() {
        let ex = |_: &[String]| {
            Ok(Output {
                rc: 2,
                stdout: String::new(),
                stderr: "nope\n".into(),
            })
        };
        let e = HerdrOps::new(&ex)
            .out(&strs(&["pane", "run", "p"]))
            .unwrap_err();
        assert_eq!(e, "herdr pane run rc=2: nope");
    }
}
