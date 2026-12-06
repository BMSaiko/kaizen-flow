use crate::herdr::{Exec, HerdrOps, Resp};
use crate::proc;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

pub const NAMES: [&str; 4] = ["wezterm", "tmux", "herdr", "background"];
pub const ENV_VARS: [(&str, &str); 3] = [
    ("herdr", "HERDR_PANE_ID"),
    ("wezterm", "WEZTERM_PANE"),
    ("tmux", "TMUX_PANE"),
];
pub const NO_COLOR_VARS: [&str; 2] = ["NO_COLOR", "FORCE_COLOR"];
pub const MAX_PANES_TAB: usize = 2;
pub const LOG_LINES: usize = 80;

#[derive(Debug, PartialEq)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub type Result<T> = std::result::Result<T, BackendError>;

fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(BackendError(msg.into()))
}

pub struct Output {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

pub trait Runner {
    fn run(&self, argv: &[&str], env_remove: &[&str]) -> std::result::Result<Output, String>;
}

pub struct SystemRunner {
    pub timeout: Duration,
}

impl SystemRunner {
    pub fn new(timeout: Duration) -> Self {
        Self { timeout }
    }
}

impl Runner for SystemRunner {
    fn run(&self, argv: &[&str], env_remove: &[&str]) -> std::result::Result<Output, String> {
        let scrubbed = kf_core::env_scrub::scrubbed_names();
        let mut remove: Vec<&str> = env_remove.to_vec();
        remove.extend(scrubbed.iter().map(String::as_str));
        let s = proc::run_full(argv, None, &[], &remove, None, self.timeout)?;
        Ok(Output {
            rc: s.rc,
            stdout: s.stdout,
            stderr: s.stderr,
        })
    }
}

struct RunnerExec<'a>(&'a dyn Runner);

impl Exec for RunnerExec<'_> {
    fn exec(&self, argv: &[String]) -> std::result::Result<Resp, String> {
        let mut v: Vec<&str> = vec!["herdr"];
        v.extend(argv.iter().map(String::as_str));
        let o = self.0.run(&v, &[])?;
        Ok(Resp {
            rc: o.rc,
            stdout: o.stdout,
            stderr: o.stderr,
        })
    }
}

pub trait Backend {
    fn name(&self) -> &'static str;
    fn interactive(&self) -> bool {
        true
    }
    fn open(&self, cmd: &[String], cwd: &str, project: Option<&str>) -> Result<String>;
    fn list(&self) -> Result<BTreeMap<String, Option<String>>>;
    fn close(&self, id: &str) -> Result<bool>;
    fn screen(&self, id: &str) -> String;
    fn send(&self, _id: &str, _text: &str) -> Result<bool> {
        Ok(false)
    }
    fn state(&self, id: &str) -> Result<&'static str> {
        Ok(if self.list()?.contains_key(id) {
            "alive"
        } else {
            "dead"
        })
    }
    fn title(&self, _id: &str, _text: &str) -> Result<bool> {
        Ok(false)
    }
    fn titles(&self) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
    fn focus(&self, _id: &str) -> Result<bool> {
        Ok(false)
    }
}

fn checked(r: &dyn Runner, argv: &[&str], env_remove: &[&str]) -> Result<Output> {
    let o = r.run(argv, env_remove).map_err(BackendError)?;
    if o.rc != 0 {
        return err(format!(
            "{} rc={}: {}",
            argv.join(" "),
            o.rc,
            o.stderr.trim()
        ));
    }
    Ok(o)
}

fn quiet(r: &dyn Runner, argv: &[&str]) -> Result<()> {
    r.run(argv, &[]).map(|_| ()).map_err(BackendError)
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub struct Wezterm {
    runner: Rc<dyn Runner>,
}

impl Wezterm {
    pub fn new(runner: Rc<dyn Runner>) -> Self {
        Self { runner }
    }

    fn panes(&self) -> Vec<Value> {
        let Ok(o) = self
            .runner
            .run(&["wezterm", "cli", "list", "--format", "json"], &[])
        else {
            return Vec::new();
        };
        serde_json::from_str::<Value>(&o.stdout)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }
}

impl Backend for Wezterm {
    fn name(&self) -> &'static str {
        "wezterm"
    }

    fn open(&self, cmd: &[String], cwd: &str, _project: Option<&str>) -> Result<String> {
        let mut argv: Vec<&str> = vec!["wezterm", "cli", "spawn", "--cwd", cwd, "--"];
        argv.extend(cmd.iter().map(String::as_str));
        let first = self
            .runner
            .run(&argv, &NO_COLOR_VARS)
            .map_err(BackendError)?;
        let pane = if first.rc == 0 {
            first.stdout.trim().to_string()
        } else if std::env::var_os("WEZTERM_UNIX_SOCKET").is_none() {
            return err(format!(
                "{} rc={}: {}",
                argv.join(" "),
                first.rc,
                first.stderr.trim()
            ));
        } else {
            let mut drop_vars = NO_COLOR_VARS.to_vec();
            drop_vars.push("WEZTERM_UNIX_SOCKET");
            let second = self.runner.run(&argv, &drop_vars).map_err(BackendError)?;
            if second.rc != 0 {
                return err(format!(
                    "{} rc={}: {}{}",
                    argv.join(" "),
                    second.rc,
                    first.stderr,
                    second.stderr
                ));
            }
            second.stdout.trim().to_string()
        };
        if let Ok(origin) = std::env::var("WEZTERM_PANE") {
            if !origin.is_empty() {
                quiet(
                    self.runner.as_ref(),
                    &["wezterm", "cli", "activate-pane", "--pane-id", &origin],
                )?;
            }
        }
        Ok(pane)
    }

    fn list(&self) -> Result<BTreeMap<String, Option<String>>> {
        Ok(self
            .panes()
            .iter()
            .map(|p| {
                (
                    text_of(&p["pane_id"]),
                    p.get("cwd").filter(|c| !c.is_null()).map(text_of),
                )
            })
            .collect())
    }

    fn title(&self, id: &str, text: &str) -> Result<bool> {
        quiet(
            self.runner.as_ref(),
            &["wezterm", "cli", "set-tab-title", "--pane-id", id, text],
        )?;
        Ok(true)
    }

    fn titles(&self) -> BTreeMap<String, String> {
        self.panes()
            .iter()
            .filter(|p| {
                p.get("tab_title")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.is_empty())
            })
            .map(|p| (text_of(&p["pane_id"]), text_of(&p["tab_title"])))
            .collect()
    }

    fn focus(&self, id: &str) -> Result<bool> {
        quiet(
            self.runner.as_ref(),
            &["wezterm", "cli", "activate-pane", "--pane-id", id],
        )?;
        Ok(true)
    }

    fn close(&self, id: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        quiet(
            self.runner.as_ref(),
            &["wezterm", "cli", "kill-pane", "--pane-id", id],
        )?;
        Ok(true)
    }

    fn screen(&self, id: &str) -> String {
        self.runner
            .run(&["wezterm", "cli", "get-text", "--pane-id", id], &[])
            .map(|o| o.stdout)
            .unwrap_or_default()
    }

    fn send(&self, id: &str, text: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        for part in [text, "\r"] {
            quiet(
                self.runner.as_ref(),
                &[
                    "wezterm",
                    "cli",
                    "send-text",
                    "--pane-id",
                    id,
                    "--no-paste",
                    "--",
                    part,
                ],
            )?;
        }
        Ok(true)
    }
}

pub struct Tmux {
    runner: Rc<dyn Runner>,
}

impl Tmux {
    pub fn new(runner: Rc<dyn Runner>) -> Self {
        Self { runner }
    }
}

impl Backend for Tmux {
    fn name(&self) -> &'static str {
        "tmux"
    }

    fn open(&self, cmd: &[String], cwd: &str, _project: Option<&str>) -> Result<String> {
        let origin = std::env::var("TMUX_PANE").ok().filter(|v| !v.is_empty());
        let mut argv: Vec<&str> = vec!["tmux", "split-window", "-d", "-P", "-F", "#{pane_id}"];
        if let Some(o) = origin.as_deref() {
            argv.extend(["-t", o]);
        }
        argv.extend(["-c", cwd]);
        argv.extend(cmd.iter().map(String::as_str));
        Ok(checked(self.runner.as_ref(), &argv, &[])?
            .stdout
            .trim()
            .to_string())
    }

    fn list(&self) -> Result<BTreeMap<String, Option<String>>> {
        let Ok(o) = self.runner.run(
            &[
                "tmux",
                "list-panes",
                "-a",
                "-F",
                "#{pane_id}\t#{pane_current_path}",
            ],
            &[],
        ) else {
            return Ok(BTreeMap::new());
        };
        let mut out = BTreeMap::new();
        for line in o.stdout.lines() {
            let (id, cwd) = line.split_once('\t').unwrap_or((line, ""));
            if !id.is_empty() {
                out.insert(
                    id.to_string(),
                    if cwd.is_empty() {
                        None
                    } else {
                        Some(cwd.to_string())
                    },
                );
            }
        }
        Ok(out)
    }

    fn focus(&self, id: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        quiet(self.runner.as_ref(), &["tmux", "select-pane", "-t", id])?;
        Ok(true)
    }

    fn close(&self, id: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        quiet(self.runner.as_ref(), &["tmux", "kill-pane", "-t", id])?;
        Ok(true)
    }

    fn send(&self, id: &str, text: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        quiet(
            self.runner.as_ref(),
            &["tmux", "send-keys", "-t", id, "-l", "--", text],
        )?;
        quiet(
            self.runner.as_ref(),
            &["tmux", "send-keys", "-t", id, "Enter"],
        )?;
        Ok(true)
    }

    fn screen(&self, id: &str) -> String {
        self.runner
            .run(&["tmux", "capture-pane", "-p", "-t", id], &[])
            .map(|o| o.stdout)
            .unwrap_or_default()
    }
}

pub struct Herdr {
    runner: Rc<dyn Runner>,
    pub max_panes: usize,
    pub workspace_per_project: bool,
}

impl Herdr {
    pub fn new(runner: Rc<dyn Runner>, max_panes: usize, workspace_per_project: bool) -> Self {
        Self {
            runner,
            max_panes,
            workspace_per_project,
        }
    }

    fn panes(&self) -> Vec<Value> {
        HerdrOps::new(RunnerExec(self.runner.as_ref())).paineis()
    }
}

impl Backend for Herdr {
    fn name(&self) -> &'static str {
        "herdr"
    }

    fn open(&self, cmd: &[String], cwd: &str, project: Option<&str>) -> Result<String> {
        let ops = HerdrOps::new(RunnerExec(self.runner.as_ref()));
        let origin = std::env::var("HERDR_PANE_ID")
            .ok()
            .filter(|v| !v.is_empty());
        let Some(pane) = ops.painel_novo(
            cwd,
            project,
            self.max_panes,
            self.workspace_per_project,
            origin.as_deref(),
        ) else {
            return err(
                "herdr did not return the new pane id (is the server running? `herdr status`)",
            );
        };
        let argv: Vec<&str> = cmd.iter().map(String::as_str).collect();
        ops.correr(&pane, &argv).map_err(BackendError)?;
        Ok(pane)
    }

    fn list(&self) -> Result<BTreeMap<String, Option<String>>> {
        Ok(self
            .panes()
            .iter()
            .filter_map(|p| {
                let id = p
                    .get("pane_id")
                    .and_then(Value::as_str)
                    .filter(|i| !i.is_empty())?;
                Some((
                    id.to_string(),
                    p.get("cwd").filter(|c| !c.is_null()).map(text_of),
                ))
            })
            .collect())
    }

    fn title(&self, id: &str, text: &str) -> Result<bool> {
        quiet(self.runner.as_ref(), &["herdr", "pane", "rename", id, text])?;
        Ok(true)
    }

    fn titles(&self) -> BTreeMap<String, String> {
        self.panes()
            .iter()
            .filter_map(|p| {
                let id = p.get("pane_id").and_then(Value::as_str)?;
                let label = p
                    .get("label")
                    .and_then(Value::as_str)
                    .filter(|l| !l.is_empty())?;
                Some((id.to_string(), label.to_string()))
            })
            .collect()
    }

    fn focus(&self, id: &str) -> Result<bool> {
        let tab = self
            .panes()
            .iter()
            .find(|p| p.get("pane_id").and_then(Value::as_str) == Some(id))
            .and_then(|p| {
                p.get("tab_id")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                    .map(String::from)
            });
        let Some(tab) = tab else { return Ok(false) };
        quiet(self.runner.as_ref(), &["herdr", "tab", "focus", &tab])?;
        Ok(true)
    }

    fn close(&self, id: &str) -> Result<bool> {
        if !self.list()?.contains_key(id) {
            return Ok(false);
        }
        quiet(self.runner.as_ref(), &["herdr", "pane", "close", id])?;
        Ok(true)
    }

    fn screen(&self, id: &str) -> String {
        self.runner
            .run(&["herdr", "pane", "read", id, "--source", "visible"], &[])
            .map(|o| o.stdout)
            .unwrap_or_default()
    }
}

pub fn current_pane(env: &dyn Fn(&str) -> Option<String>) -> Option<(&'static str, String)> {
    ENV_VARS
        .iter()
        .find_map(|(name, var)| env(var).filter(|v| !v.is_empty()).map(|v| (*name, v)))
}

pub fn which_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

fn available(
    name: &str,
    env: &dyn Fn(&str) -> Option<String>,
    which: &dyn Fn(&str) -> bool,
    fixed: bool,
) -> bool {
    if name == "background" {
        return true;
    }
    let var = ENV_VARS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| *v)
        .unwrap_or("");
    which(name) && (fixed || env(var).is_some_and(|v| !v.is_empty()))
}

#[derive(Clone, Copy)]
pub struct HerdrOptions {
    pub max_panes: usize,
    pub workspace_per_project: bool,
}

impl Default for HerdrOptions {
    fn default() -> Self {
        Self {
            max_panes: MAX_PANES_TAB,
            workspace_per_project: true,
        }
    }
}

pub fn by_name(
    name: &str,
    runner: Rc<dyn Runner>,
    state_dir: Option<PathBuf>,
    herdr: HerdrOptions,
) -> Result<Box<dyn Backend>> {
    match name {
        "wezterm" => Ok(Box::new(Wezterm::new(runner))),
        "tmux" => Ok(Box::new(Tmux::new(runner))),
        "herdr" => Ok(Box::new(Herdr::new(
            runner,
            herdr.max_panes,
            herdr.workspace_per_project,
        ))),
        "background" => Ok(Box::new(crate::pane_background::Background::new(state_dir))),
        other => err(format!(
            "unknown backend: {other:?} (valid: {})",
            NAMES.join(", ")
        )),
    }
}

pub fn choose(
    config: &str,
    env: &dyn Fn(&str) -> Option<String>,
    which: &dyn Fn(&str) -> bool,
    runner: Rc<dyn Runner>,
    state_dir: Option<PathBuf>,
    herdr: HerdrOptions,
) -> Option<Box<dyn Backend>> {
    if NAMES.contains(&config) {
        return if available(config, env, which, true) {
            by_name(config, runner, state_dir, herdr).ok()
        } else {
            None
        };
    }
    ENV_VARS
        .iter()
        .map(|(n, _)| *n)
        .find(|n| available(n, env, which, false))
        .and_then(|n| by_name(n, runner, state_dir, herdr).ok())
}

pub fn missing(config: &str) -> String {
    if ENV_VARS.iter().any(|(n, _)| *n == config) {
        return format!("painelBackend={config} but the `{config}` executable is not on PATH");
    }
    "no pane backend: run inside herdr, WezTerm or a tmux session, or set `\"painelBackend\": \"background\"` in kaizen.config.json (processes without a graphical terminal)".to_string()
}
