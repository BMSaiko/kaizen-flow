use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use serde_json::{json, Value};

use super::handoff_pane::{
    detect_backend, herdr_enter_argv, key_argv, prompt_has_text, read_screen, send_confirmed, Io,
    RealIo, Timing, ENTER_SETTLE, ENTER_TRIES,
};
use kf_orq::herdr::{HerdrErro, HerdrOps, Real};

pub const MAX_SPAWN: usize = 3;
pub const READY_SECS: usize = 40;
pub const ROLE: &str = "michi-exec";

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub slug: String,
    pub ok: bool,
    pub pane: Option<String>,
    pub worktree: Option<String>,
    pub name: Option<String>,
    pub error: Option<String>,
    pub dry_run: bool,
    pub cmd: Option<String>,
}

impl Outcome {
    fn new(slug: &str) -> Outcome {
        Outcome {
            slug: slug.to_string(),
            ok: false,
            pane: None,
            worktree: None,
            name: None,
            error: None,
            dry_run: false,
            cmd: None,
        }
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "slug": self.slug,
            "ok": self.ok,
            "painel": self.pane,
            "worktree": self.worktree,
        });
        if let Some(n) = &self.name {
            v["nome"] = json!(n);
        }
        if let Some(e) = &self.error {
            v["erro"] = json!(e);
        }
        if self.dry_run {
            v["dry_run"] = json!(true);
            v["cmd"] = json!(self.cmd);
        }
        v
    }
}

pub(crate) trait Ports: Io {
    fn ensure_worktree(&mut self, slug: &str) -> Result<String, String>;
    fn claude_cmd(&mut self, slug: &str) -> Vec<String>;
    fn open_pane(&mut self, backend: &str, cmd: &[String], cwd: &str) -> Result<String, String>;
    fn herdr_new_pane(&mut self, cwd: &str) -> Option<String>;
    fn herdr_launch(&mut self, pane: &str, cwd: &str, claude: &[String]) -> Result<(), String>;
    fn herdr_prompt(&mut self, pane: &str, text: &str) -> Result<(), HerdrErro>;
    fn register(&mut self, backend: &str, slug: &str, pane: &str, cwd: &str) -> Option<String>;
    fn copy(&mut self, text: &str);
    fn close_pane(&mut self, backend: &str, pane: &str) -> Result<(), String>;
    fn say(&mut self, line: &str);
}

fn adiado(slug: &str, max: usize) -> Outcome {
    let mut o = Outcome::new(slug);
    o.error = Some(format!("adiado: máximo de {max} painéis em simultâneo"));
    o
}

pub(crate) fn is_ready(screen: &str) -> bool {
    if screen.contains("[Extensions]") || screen.contains("(openrouter)") {
        return true;
    }
    screen.lines().any(|l| l.trim_start().starts_with('❯'))
}

fn wait_prompt<P: Ports>(p: &mut P, backend: &str, pane: &str) -> Result<(), String> {
    wait_prompt_io(p, backend, pane)
}

pub(crate) fn wait_prompt_io(p: &mut dyn Io, backend: &str, pane: &str) -> Result<(), String> {
    wait_prompt_io_dead(p, backend, pane, &|| false)
}

pub fn wait_prompt_io_dead(
    p: &mut dyn Io,
    backend: &str,
    pane: &str,
    dead: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut confirmed = false;
    let mut last_err: Option<String> = None;
    for _ in 0..READY_SECS {
        if dead() {
            return Err(format!(
                "painel {pane}: o painel fechou-se antes de ficar pronto"
            ));
        }
        let screen = match read_screen(p, backend, pane) {
            Ok(screen) => {
                last_err = None;
                screen
            }
            Err(e) => {
                last_err = Some(e.0);
                p.sleep(1.0);
                continue;
            }
        };
        if screen.contains("Trust project folder?") {
            if !confirmed {
                let argv = key_argv(backend, pane).map_err(|e| e.0)?;
                p.run(&argv, &[]).map_err(|e| e.0)?;
                confirmed = true;
            }
        } else if is_ready(&screen) {
            p.sleep(1.0);
            return Ok(());
        }
        p.sleep(1.0);
    }
    match last_err {
        Some(e) => Err(format!(
            "painel {pane}: o agente não ficou pronto em {READY_SECS}s (última leitura: {e})"
        )),
        None => Err(format!(
            "painel {pane}: o agente não ficou pronto em {READY_SECS}s"
        )),
    }
}

fn confirm_submission<P: Ports>(p: &mut P, pane: &str, cmd: &str) -> Result<(), String> {
    for _ in 0..ENTER_TRIES {
        p.sleep(ENTER_SETTLE);
        let screen = read_screen(p, "herdr", pane).map_err(|e| e.0)?;
        if !prompt_has_text(&screen) {
            return Ok(());
        }
        p.run(&herdr_enter_argv(pane), &[]).map_err(|e| e.0)?;
    }
    p.sleep(ENTER_SETTLE);
    let screen = read_screen(p, "herdr", pane).map_err(|e| e.0)?;
    if prompt_has_text(&screen) {
        return Err(format!("painel {pane}: o Enter não submeteu {cmd:?}"));
    }
    Ok(())
}

fn spawn_herdr<P: Ports>(
    p: &mut P,
    wt: &str,
    claude: &[String],
    cmd: &str,
    res: &mut Outcome,
) -> Result<(), String> {
    let Some(pane) = p.herdr_new_pane(wt) else {
        return Err(
            "herdr não devolveu o id do painel novo (o servidor está a correr? `herdr status`)"
                .to_string(),
        );
    };
    res.pane = Some(pane.clone());
    p.herdr_launch(&pane, wt, claude)?;
    for i in 0..READY_SECS {
        match p.herdr_prompt(&pane, cmd) {
            Ok(()) => return confirm_submission(p, &pane, cmd),
            Err(e) => {
                if e.code != "agent_not_found" || i == READY_SECS - 1 {
                    return Err(format!("painel {pane}: {e}"));
                }
            }
        }
        p.sleep(1.0);
    }
    Ok(())
}

fn spawn_one<P: Ports>(
    p: &mut P,
    slug: &str,
    backend: &str,
    cmd: &str,
    res: &mut Outcome,
) -> Result<(), String> {
    let wt = p.ensure_worktree(slug)?;
    res.worktree = Some(wt.clone());
    let cmd = cmd.to_string();
    let claude = p.claude_cmd(slug);
    match backend {
        "clipboard" => p.say(&format!(
            "{slug}: cd {wt} && {}  →  {cmd}",
            claude.join(" ")
        )),
        "background" => {
            let mut argv = claude.clone();
            argv.push("-p".to_string());
            argv.push(cmd.clone());
            res.pane = Some(p.open_pane(backend, &argv, &wt)?);
        }
        "herdr" => spawn_herdr(p, &wt, &claude, &cmd, res)?,
        _ => {
            let pane = p.open_pane(backend, &claude, &wt)?;
            res.pane = Some(pane.clone());
            wait_prompt(p, backend, &pane)?;
            let timing = Timing {
                settle: ENTER_SETTLE,
                tries: ENTER_TRIES,
                ..Timing::default()
            };
            send_confirmed(p, backend, &pane, &cmd, &timing, false).map_err(|e| e.0)?;
        }
    }
    res.ok = true;
    Ok(())
}

pub(crate) fn spawn_command<P: Ports>(
    p: &mut P,
    slug: &str,
    backend: &str,
    cmd: &str,
) -> Result<Outcome, String> {
    let mut res = Outcome::new(slug);
    spawn_one(p, slug, backend, cmd, &mut res)?;
    Ok(res)
}

pub(crate) fn spawn<P: Ports>(
    p: &mut P,
    slugs: &[String],
    backend: &str,
    max: usize,
    dry_run: bool,
    register: bool,
) -> Vec<Outcome> {
    if dry_run {
        let mut out = Vec::new();
        for (n, s) in slugs.iter().enumerate() {
            if n < max {
                let mut o = Outcome::new(s);
                o.ok = true;
                o.dry_run = true;
                o.cmd = Some(p.claude_cmd(s).join(" "));
                out.push(o);
            } else {
                out.push(adiado(s, max));
            }
        }
        return out;
    }
    let mut results = Vec::new();
    for (n, slug) in slugs.iter().enumerate() {
        if n >= max {
            results.push(adiado(slug, max));
            continue;
        }
        let mut res = Outcome::new(slug);
        match spawn_one(p, slug, backend, &format!("/michi --auto {slug}"), &mut res) {
            Ok(()) => {
                if register && backend != "clipboard" {
                    if let Some(pane) = res.pane.clone() {
                        let wt = res.worktree.clone().unwrap_or_default();
                        res.name = p.register(backend, slug, &pane, &wt);
                    }
                }
            }
            Err(e) => {
                let e = e.trim().to_string();
                res.error = Some(if e.is_empty() { "error".to_string() } else { e });
            }
        }
        results.push(res);
    }
    if backend == "clipboard" {
        if let Some(last) = results.iter().rev().find(|r| r.ok) {
            let text = format!("/michi --auto {}", last.slug);
            p.copy(&text);
        }
    }
    results
}

pub fn report(results: &[Outcome], json_out: bool) -> (String, u8) {
    let rc = u8::from(results.iter().any(|r| !r.ok));
    if json_out {
        let list: Vec<Value> = results.iter().map(Outcome::to_json).collect();
        return (serde_json::to_string_pretty(&list).unwrap_or_default(), rc);
    }
    let lines: Vec<String> = results
        .iter()
        .map(|r| {
            if r.dry_run {
                format!(
                    "{}: dry-run (sem worktree nem painel) · {}  →  /michi --auto {}",
                    r.slug,
                    r.cmd.clone().unwrap_or_default(),
                    r.slug
                )
            } else if r.ok {
                format!(
                    "{}: painel {} em {}",
                    r.slug,
                    r.pane.clone().unwrap_or_else(|| "-".to_string()),
                    r.worktree.clone().unwrap_or_default()
                )
            } else {
                format!(
                    "{}: FALHOU ({})",
                    r.slug,
                    r.error.clone().unwrap_or_default()
                )
            }
        })
        .collect();
    (lines.join("\n"), rc)
}

pub(crate) fn sp_level(root: &Path, slug: &str) -> Option<String> {
    for folder in ["Doing", "TODO"] {
        let pattern = root.join("knowledge/projects");
        let Ok(projects) = std::fs::read_dir(&pattern) else {
            continue;
        };
        let mut dirs: Vec<_> = projects.flatten().collect();
        dirs.sort_by_key(|e| e.file_name());
        for proj in dirs {
            let Ok(subs) = std::fs::read_dir(proj.path()) else {
                continue;
            };
            let mut subs: Vec<_> = subs.flatten().collect();
            subs.sort_by_key(|e| e.file_name());
            for sub in subs {
                let f = sub
                    .path()
                    .join("sp")
                    .join(folder)
                    .join(format!("{slug}.md"));
                let Ok(text) = std::fs::read_to_string(&f) else {
                    continue;
                };
                let mut lines = text.lines();
                if lines.next().map(str::trim) != Some("---") {
                    continue;
                }
                for l in lines {
                    if l.trim() == "---" {
                        break;
                    }
                    if let Some(v) = l.strip_prefix("michi_modelo:") {
                        let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
                        if !v.is_empty() {
                            return Some(v.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

pub(crate) struct RealPorts {
    pub root: std::path::PathBuf,
    pub io: RealIo,
    pub max_panes: usize,
    pub per_project: bool,
    pub endpoint: Option<String>,
    pub names_root: Option<std::path::PathBuf>,
}

impl Io for RealPorts {
    fn run(
        &mut self,
        argv: &[String],
        env: &[(String, String)],
    ) -> super::handoff_pane::Res<String> {
        self.io.run(argv, env)
    }
    fn sleep(&mut self, secs: f64) {
        self.io.sleep(secs)
    }
}

impl RealPorts {
    pub fn new(root: &Path) -> RealPorts {
        let cfg = kf_config::ler(root);
        let h = kf_config::herdr(&cfg);
        RealPorts {
            root: root.to_path_buf(),
            io: RealIo,
            max_panes: h["maxPanesPorTab"].as_u64().unwrap_or(2) as usize,
            per_project: h["workspacePorProjeto"].as_bool().unwrap_or(true),
            endpoint: std::env::var("KF_ENDPOINT").ok().filter(|n| !n.is_empty()),
            names_root: None,
        }
    }

    fn base_cmd(&self, slug: &str) -> Vec<String> {
        let path = self.root.join(".claude").join("modelos.json");
        let data = match kf_modelos::load(&path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("aviso: sem modelo para '{ROLE}' ({e}); a lançar claude sem --model");
                return vec!["claude".to_string()];
            }
        };
        match sp_level(&self.root, slug) {
            None => match kf_modelos::cli_args(&data, ROLE) {
                Ok(a) => std::iter::once("claude".to_string()).chain(a).collect(),
                Err(e) => {
                    eprintln!("aviso: sem modelo para '{ROLE}' ({e}); a lançar claude sem --model");
                    vec!["claude".to_string()]
                }
            },
            Some(level) => match kf_modelos::michi(&data, &level) {
                Ok((m, warn)) => {
                    if let Some(w) = warn {
                        eprintln!("{w}");
                    }
                    vec![
                        "claude".to_string(),
                        "--model".to_string(),
                        m["model"].as_str().unwrap_or_default().to_string(),
                        "--effort".to_string(),
                        m["effort"].as_str().unwrap_or_default().to_string(),
                    ]
                }
                Err(e) => {
                    eprintln!("aviso: sem modelo para '{ROLE}' ({e}); a lançar claude sem --model");
                    vec!["claude".to_string()]
                }
            },
        }
    }
}

impl Ports for RealPorts {
    fn ensure_worktree(&mut self, slug: &str) -> Result<String, String> {
        let out = std::process::Command::new("kf")
            .args(["sb-worktree", "ensure", slug])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .ok_or_else(|| "sb-worktree ensure sem saída".to_string())
    }

    fn claude_cmd(&mut self, slug: &str) -> Vec<String> {
        let cmd = self.base_cmd(slug);
        let Some(name) = self.endpoint.clone() else {
            return cmd;
        };
        let path = self.root.join(".claude").join("modelos.json");
        let model = cmd
            .iter()
            .position(|a| a == "--model")
            .and_then(|i| cmd.get(i + 1))
            .cloned();
        let env = kf_modelos::load(&path)
            .and_then(|d| kf_modelos::endpoint_env(&d, Some(&name), model.as_deref()));
        match env {
            Ok(env) if !env.is_empty() => {
                let mut out = vec!["env".to_string()];
                for (k, v) in env {
                    out.push(format!("{k}={}", v.as_str().unwrap_or_default()));
                }
                out.extend(cmd);
                out
            }
            Ok(_) => cmd,
            Err(e) => {
                eprintln!("aviso: endpoint '{name}' ignorado ({e})");
                cmd
            }
        }
    }

    fn open_pane(&mut self, backend: &str, cmd: &[String], cwd: &str) -> Result<String, String> {
        let runner = Rc::new(kf_orq::pane_backend::SystemRunner::new(
            Duration::from_secs(10),
        ));
        let opts = kf_orq::pane_backend::HerdrOptions {
            max_panes: self.max_panes,
            workspace_per_project: self.per_project,
        };
        let b = kf_orq::pane_backend::by_name(backend, runner, None, opts).map_err(|e| e.0)?;
        b.open(cmd, cwd, None).map_err(|e| e.0)
    }

    fn herdr_new_pane(&mut self, cwd: &str) -> Option<String> {
        let origin = std::env::var("HERDR_PANE_ID").ok();
        HerdrOps::new(Real).panel_new(
            cwd,
            None,
            self.max_panes,
            self.per_project,
            origin.as_deref(),
        )
    }

    fn herdr_launch(&mut self, pane: &str, cwd: &str, claude: &[String]) -> Result<(), String> {
        let cmd: Vec<&str> = claude.iter().map(String::as_str).collect();
        HerdrOps::new(Real).launch_agent(pane, cwd, &cmd)
    }

    fn herdr_prompt(&mut self, pane: &str, text: &str) -> Result<(), HerdrErro> {
        HerdrOps::new(Real)
            .prompt(pane, text, false, &[], None)
            .map(|_| ())
    }

    fn register(&mut self, backend: &str, slug: &str, pane: &str, cwd: &str) -> Option<String> {
        let runner = Rc::new(kf_orq::pane_backend::SystemRunner::new(
            Duration::from_secs(10),
        ));
        let opts = kf_orq::pane_backend::HerdrOptions {
            max_panes: self.max_panes,
            workspace_per_project: self.per_project,
        };
        let b = kf_orq::pane_backend::by_name(backend, runner, None, opts).ok();
        let alive: Option<Vec<String>> = b
            .as_ref()
            .and_then(|b| b.list().ok())
            .map(|m| m.keys().cloned().collect())
            .filter(|v: &Vec<String>| !v.is_empty());
        let existing: Vec<String> =
            kf_sp::pane_names::list(alive.as_deref(), self.names_root.as_deref())
                .ok()?
                .iter()
                .filter_map(|e| e["nome"].as_str().map(str::to_string))
                .collect();
        let name = kf_sp::pane_names::pane_name("handoff", slug, &existing).ok()?;
        kf_sp::pane_names::register(&kf_sp::pane_names::Register {
            name: &name,
            backend,
            pane,
            cwd,
            role: "handoff",
            slug,
            root: self.names_root.as_deref(),
            sb_root: None,
        })
        .ok()?;
        if let Some(b) = b {
            let _ = b.title(pane, &name);
        }
        Some(name)
    }

    fn copy(&mut self, text: &str) {
        let _ = super::handoff_pane::copy_text(text);
    }

    fn close_pane(&mut self, backend: &str, pane: &str) -> Result<(), String> {
        let runner = Rc::new(kf_orq::pane_backend::SystemRunner::new(
            Duration::from_secs(10),
        ));
        let opts = kf_orq::pane_backend::HerdrOptions {
            max_panes: self.max_panes,
            workspace_per_project: self.per_project,
        };
        let b = kf_orq::pane_backend::by_name(backend, runner, None, opts).map_err(|e| e.0)?;
        b.close(pane).map(|_| ()).map_err(|e| e.0)
    }

    fn say(&mut self, line: &str) {
        println!("{line}");
    }
}

pub(crate) struct SpawnArgs {
    pub slugs: Vec<String>,
    pub backend: Option<String>,
    pub max: usize,
    pub dry_run: bool,
    pub register: bool,
    pub json: bool,
}

pub(crate) fn run(a: &SpawnArgs, root: &Path) -> u8 {
    let cfg = kf_config::ler(root);
    let env: HashMap<String, String> = std::env::vars().collect();
    let backend = a.backend.clone().unwrap_or_else(|| {
        let configured = kf_config::painel_backend(&cfg);
        if configured != "auto" {
            configured
        } else {
            detect_backend(&env).0
        }
    });
    let mut ports = RealPorts::new(root);
    let results = spawn(&mut ports, &a.slugs, &backend, a.max, a.dry_run, a.register);
    let (text, rc) = report(&results, a.json);
    println!("{text}");
    rc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff_pane::Res;

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        screens: Vec<String>,
        fail_wt: Vec<String>,
        said: Vec<String>,
        copied: Vec<String>,
        prompt_errs: Vec<String>,
    }

    impl Io for Fake {
        fn run(&mut self, argv: &[String], _e: &[(String, String)]) -> Res<String> {
            self.calls.push(argv.join(" "));
            if argv
                .iter()
                .any(|a| a == "get-text" || a == "capture-pane" || a == "read")
            {
                if self.screens.len() > 1 {
                    return Ok(self.screens.remove(0));
                }
                return Ok(self.screens.first().cloned().unwrap_or_default());
            }
            Ok(String::new())
        }
        fn sleep(&mut self, _s: f64) {}
    }

    impl Ports for Fake {
        fn ensure_worktree(&mut self, slug: &str) -> Result<String, String> {
            if self.fail_wt.iter().any(|s| s == slug) {
                return Err("boom".to_string());
            }
            Ok(format!("/wt/{slug}"))
        }
        fn claude_cmd(&mut self, _slug: &str) -> Vec<String> {
            vec!["claude".to_string()]
        }
        fn open_pane(
            &mut self,
            backend: &str,
            cmd: &[String],
            cwd: &str,
        ) -> Result<String, String> {
            self.calls
                .push(format!("open {backend} {} @ {cwd}", cmd.join(" ")));
            Ok("p1".to_string())
        }
        fn herdr_new_pane(&mut self, _c: &str) -> Option<String> {
            Some("h1".to_string())
        }
        fn herdr_launch(&mut self, p: &str, _c: &str, _cl: &[String]) -> Result<(), String> {
            self.calls.push(format!("launch {p}"));
            Ok(())
        }
        fn herdr_prompt(&mut self, p: &str, t: &str) -> Result<(), HerdrErro> {
            self.calls.push(format!("prompt {p} {t}"));
            if !self.prompt_errs.is_empty() {
                let raw = self.prompt_errs.remove(0);
                let mut partes = raw.splitn(2, ':');
                let code = partes.next().unwrap_or("").to_string();
                let msg = partes.next().unwrap_or("").trim().to_string();
                return Err(HerdrErro { code, msg });
            }
            Ok(())
        }
        fn register(&mut self, _b: &str, slug: &str, _p: &str, _c: &str) -> Option<String> {
            Some(format!("handoff-{slug}"))
        }
        fn copy(&mut self, t: &str) {
            self.copied.push(t.to_string());
        }
        fn close_pane(&mut self, b: &str, p: &str) -> Result<(), String> {
            self.calls.push(format!("close {b} {p}"));
            Ok(())
        }
        fn say(&mut self, l: &str) {
            self.said.push(l.to_string());
        }
    }

    fn slugs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn max_defers_the_rest() {
        let mut f = Fake::default();
        let r = spawn(
            &mut f,
            &slugs(&["a", "b", "c", "d"]),
            "herdr",
            3,
            false,
            true,
        );
        assert_eq!(r.iter().filter(|x| x.ok).count(), 3);
        assert_eq!(
            r[3].error.as_deref(),
            Some("adiado: máximo de 3 painéis em simultâneo")
        );
    }

    #[test]
    fn dry_run_has_no_effects() {
        let mut f = Fake::default();
        let r = spawn(&mut f, &slugs(&["a"]), "herdr", 3, true, true);
        assert!(r[0].ok && r[0].dry_run && f.calls.is_empty());
        let (text, rc) = report(&r, false);
        assert!(text.contains("dry-run (sem worktree nem painel)"));
        assert_eq!(rc, 0);
    }

    #[test]
    fn one_failure_does_not_stop_others_and_rc_is_one() {
        let mut f = Fake {
            fail_wt: vec!["a".to_string()],
            ..Fake::default()
        };
        let r = spawn(&mut f, &slugs(&["a", "b"]), "herdr", 3, false, true);
        assert!(!r[0].ok && r[0].error.as_deref() == Some("boom") && r[1].ok);
        assert_eq!(report(&r, true).1, 1);
        assert_eq!(r[1].name.as_deref(), Some("handoff-b"));
    }

    #[test]
    fn herdr_sends_michi_prompt() {
        let mut f = Fake {
            screens: vec!["❯ ".to_string()],
            ..Fake::default()
        };
        spawn(&mut f, &slugs(&["a"]), "herdr", 3, false, false);
        assert!(f.calls.contains(&"prompt h1 /michi --auto a".to_string()));
    }

    #[test]
    fn background_runs_claude_dash_p() {
        let mut f = Fake::default();
        spawn(&mut f, &slugs(&["a"]), "background", 3, false, false);
        assert!(f
            .calls
            .contains(&"open background claude -p /michi --auto a @ /wt/a".to_string()));
    }

    #[test]
    fn clipboard_prints_and_copies_last() {
        let mut f = Fake::default();
        let r = spawn(&mut f, &slugs(&["a", "b"]), "clipboard", 3, false, true);
        assert!(r
            .iter()
            .all(|x| x.ok && x.pane.is_none() && x.name.is_none()));
        assert_eq!(f.said[0], "a: cd /wt/a && claude  →  /michi --auto a");
        assert_eq!(f.copied, vec!["/michi --auto b".to_string()]);
    }

    #[test]
    fn ready_detection() {
        assert!(is_ready("  ❯ "));
        assert!(is_ready("[Extensions]"));
        assert!(!is_ready("loading"));
    }

    #[test]
    fn herdr_retries_until_agent_is_detected() {
        let mut f = Fake {
            screens: vec!["❯ ".to_string()],
            prompt_errs: vec![
                "agent_not_found".to_string(),
                "agent_not_found: x".to_string(),
            ],
            ..Fake::default()
        };
        let r = spawn(&mut f, &slugs(&["a"]), "herdr", 3, false, false);
        assert!(r[0].ok);
        assert_eq!(
            f.calls.iter().filter(|c| c.starts_with("prompt")).count(),
            3
        );
    }

    #[test]
    fn herdr_other_error_fails_without_retry() {
        let mut f = Fake {
            prompt_errs: vec!["boom: bad".to_string()],
            ..Fake::default()
        };
        let r = spawn(&mut f, &slugs(&["a"]), "herdr", 3, false, true);
        assert!(!r[0].ok);
        assert!(r[0].error.as_deref().unwrap().contains("boom: bad"));
        assert!(r[0].name.is_none());
        assert_eq!(
            f.calls.iter().filter(|c| c.starts_with("prompt")).count(),
            1
        );
    }

    #[test]
    fn herdr_repeats_enter_while_prompt_has_text() {
        let mut f = Fake {
            screens: vec![
                "❯ /michi --auto a".to_string(),
                "❯ /michi --auto a".to_string(),
                "❯ ".to_string(),
            ],
            ..Fake::default()
        };
        let r = spawn(&mut f, &slugs(&["a"]), "herdr", 3, false, false);
        assert!(r[0].ok);
        assert!(f
            .calls
            .iter()
            .any(|c| c.contains("send-keys") || c.contains("Enter")));
    }

    #[test]
    fn herdr_fails_when_enter_never_submits() {
        let mut f = Fake {
            screens: vec!["❯ /michi --auto a".to_string()],
            ..Fake::default()
        };
        let r = spawn(&mut f, &slugs(&["a"]), "herdr", 3, false, true);
        assert!(!r[0].ok);
        assert!(r[0]
            .error
            .as_deref()
            .unwrap()
            .contains("o Enter não submeteu"));
        assert!(r[0].name.is_none());
    }

    #[test]
    fn wait_prompt_gives_up_without_prompt() {
        let mut f = Fake {
            screens: vec!["loading".to_string()],
            ..Fake::default()
        };
        let e = wait_prompt(&mut f, "tmux", "%1").unwrap_err();
        assert!(e.contains("não ficou pronto"));
    }

    #[test]
    fn wait_prompt_confirms_trust_folder_once() {
        let mut f = Fake {
            screens: vec![
                "Trust project folder?".to_string(),
                "Trust project folder?".to_string(),
                "❯ ".to_string(),
            ],
            ..Fake::default()
        };
        wait_prompt(&mut f, "tmux", "%1").unwrap();
        let keys = f.calls.iter().filter(|c| c.contains("send-keys")).count();
        assert_eq!(keys, 1);
    }

    #[test]
    fn wait_prompt_accepts_pi_footer() {
        let mut f = Fake {
            screens: vec!["x [Extensions] y".to_string()],
            ..Fake::default()
        };
        assert!(wait_prompt(&mut f, "tmux", "%1").is_ok());
    }

    const CFG: &str = r#"{"papeis":{"michi-exec":{"model":"claude-haiku-5-5","effort":"low"},"michi-complexo":{"model":"claude-opus-5-5","effort":"medium"}},"michi_modelo":{"default":"michi-exec","complexo":"michi-complexo"},"endpoints":{"local":{"base_url":"http://127.0.0.1:9000","models":{"claude-haiku-5-5":"modelo-local"}},"mau":{"base_url":"http://0.0.0.0:9000"}}}"#;
    const FLAGS: [&str; 5] = ["claude", "--model", "claude-haiku-5-5", "--effort", "low"];

    fn ports(cfg: Option<&str>, endpoint: Option<&str>) -> (RealPorts, std::path::PathBuf) {
        let root = kf_test::scratch(&format!(
            "kf-spawn-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        if let Some(c) = cfg {
            std::fs::write(root.join(".claude/modelos.json"), c).unwrap();
        }
        let p = RealPorts {
            root: root.clone(),
            io: RealIo,
            max_panes: 2,
            per_project: true,
            endpoint: endpoint.map(str::to_string),
            names_root: None,
        };
        (p, root)
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn claude_cmd_uses_role_model_and_effort() {
        let (mut p, root) = ports(Some(CFG), None);
        assert_eq!(p.claude_cmd("x"), strs(&FLAGS));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn claude_cmd_sem_config_lanca_sem_model() {
        let root = std::env::temp_dir().join(format!("kf-spawn-sem-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut p = RealPorts::new(&root);
        assert_eq!(p.claude_cmd("x"), strs(&["claude"]));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn claude_cmd_with_endpoint_prefixes_env() {
        let (mut p, root) = ports(Some(CFG), Some("local"));
        let mut want = strs(&[
            "env",
            "ANTHROPIC_BASE_URL=http://127.0.0.1:9000",
            "ANTHROPIC_MODEL=modelo-local",
        ]);
        want.extend(strs(&FLAGS));
        assert_eq!(p.claude_cmd("x"), want);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn claude_cmd_invalid_endpoint_is_ignored() {
        for name in ["mau", "inexistente"] {
            let (mut p, root) = ports(Some(CFG), Some(name));
            assert_eq!(p.claude_cmd("x"), strs(&FLAGS));
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn claude_cmd_without_valid_config_is_plain_claude() {
        for cfg in [None, Some("{nao json"), Some(r#"{"papeis":{}}"#)] {
            let (mut p, root) = ports(cfg, None);
            assert_eq!(p.claude_cmd("x"), strs(&["claude"]));
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn claude_cmd_uses_sp_level() {
        let (mut p, root) = ports(Some(CFG), None);
        let d = root.join("knowledge/projects/p/x/sp/Doing");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("sp-c.md"),
            "---\nstatus: Doing\nmichi_modelo: complexo\n---\n# x\n",
        )
        .unwrap();
        assert_eq!(
            p.claude_cmd("sp-c"),
            strs(&["claude", "--model", "claude-opus-5-5", "--effort", "medium"])
        );
        assert_eq!(p.claude_cmd("sem-sp"), strs(&FLAGS));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn register_gives_distinct_names_without_collision() {
        let dir = kf_test::scratch(&format!("kf-spawn-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = RealPorts::new(&dir);
        p.names_root = Some(dir.join("state"));
        let a = p.register("none", "alpha", "p1", "/tmp").unwrap();
        let b = p.register("none", "alpha", "p2", "/tmp").unwrap();
        assert_ne!(a, b);
        assert!(a.contains("alpha"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
