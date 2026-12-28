use crate::pane_backend::{self, Backend, HerdrOptions, Runner, SystemRunner};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const USAGE: &str = "usage: kf pane [--repo PATH] <current|backend|missing|open|list|titles|close|send|title|screen|state|focus> [args]\n  open --cwd DIR [--project NAME] -- CMD...\n  close|screen|state|focus ID\n  send|title ID TEXT\n";

struct Parsed {
    repo: PathBuf,
    sub: String,
    rest: Vec<String>,
}

fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut repo = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut i = 0;
    while i < args.len() && args[i] == "--repo" {
        let v = args.get(i + 1).ok_or("--repo needs a value")?;
        repo = PathBuf::from(v);
        i += 2;
    }
    let sub = args.get(i).ok_or("missing subcommand")?.clone();
    Ok(Parsed {
        repo,
        sub,
        rest: args[i + 1..].to_vec(),
    })
}

fn fail(msg: &str) -> (String, String, i32) {
    (String::new(), format!("{msg}\n"), 2)
}

fn flag(rest: &[String], name: &str) -> Option<String> {
    let end = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
    rest[..end]
        .iter()
        .position(|a| a == name)
        .and_then(|i| rest.get(i + 1).cloned())
}

fn need_backend(repo: &std::path::Path) -> Result<Box<dyn Backend>, (String, String, i32)> {
    match pick_backend(repo) {
        (Some(b), _) => Ok(b),
        (None, msg) => Err((String::new(), format!("{}\n", msg.unwrap_or_default()), 1)),
    }
}

fn bool_rc(r: Result<bool, pane_backend::BackendError>) -> (String, String, i32) {
    match r {
        Ok(true) => (String::new(), String::new(), 0),
        Ok(false) => (String::new(), String::new(), 1),
        Err(e) => (String::new(), format!("{}\n", e.0), 1),
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        return (USAGE.to_string(), String::new(), 0);
    }
    let p = match parse(args) {
        Ok(p) => p,
        Err(e) => return fail(&format!("{e}\n{USAGE}")),
    };
    let env = |k: &str| std::env::var(k).ok();
    match p.sub.as_str() {
        "current" => match pane_backend::current_pane(&env) {
            Some((name, id)) => (format!("{name}\t{id}\n"), String::new(), 0),
            None => (String::new(), String::new(), 1),
        },
        "missing" => {
            let config = config_backend(&p.repo);
            (
                format!("{}\n", pane_backend::missing(&config)),
                String::new(),
                0,
            )
        }
        "backend" => match need_backend(&p.repo) {
            Ok(b) => (format!("{}\n", b.name()), String::new(), 0),
            Err(e) => e,
        },
        sub => {
            let b = match need_backend(&p.repo) {
                Ok(b) => b,
                Err(e) => return e,
            };
            dispatch(b.as_ref(), sub, &p.rest)
        }
    }
}

fn dispatch(b: &dyn Backend, sub: &str, rest: &[String]) -> (String, String, i32) {
    let id = rest.first().map(String::as_str).unwrap_or("");
    match sub {
        "open" => {
            let Some(cwd) = flag(rest, "--cwd") else {
                return fail("open needs --cwd");
            };
            let Some(sep) = rest.iter().position(|a| a == "--") else {
                return fail("open needs -- CMD...");
            };
            let cmd = &rest[sep + 1..];
            if cmd.is_empty() {
                return fail("open needs a command after --");
            }
            let project = flag(rest, "--project");
            match b.open(cmd, &cwd, project.as_deref()) {
                Ok(id) => (format!("{id}\n"), String::new(), 0),
                Err(e) => (String::new(), format!("{}\n", e.0), 1),
            }
        }
        "list" => match b.list() {
            Ok(m) => {
                let obj: Map<String, Value> = m
                    .into_iter()
                    .map(|(k, v)| (k, v.map(Value::String).unwrap_or(Value::Null)))
                    .collect();
                (format!("{}\n", json!(obj)), String::new(), 0)
            }
            Err(e) => (String::new(), format!("{}\n", e.0), 1),
        },
        "titles" => {
            let obj: Map<String, Value> = b
                .titles()
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect();
            (format!("{}\n", json!(obj)), String::new(), 0)
        }
        "close" if !id.is_empty() => bool_rc(b.close(id)),
        "focus" if !id.is_empty() => bool_rc(b.focus(id)),
        "screen" if !id.is_empty() => (b.screen(id), String::new(), 0),
        "state" if !id.is_empty() => match b.state(id) {
            Ok(s) => (format!("{s}\n"), String::new(), 0),
            Err(e) => (String::new(), format!("{}\n", e.0), 1),
        },
        "send" if rest.len() == 2 => bool_rc(b.send(id, &rest[1])),
        "title" if rest.len() == 2 => bool_rc(b.title(id, &rest[1])),
        _ => fail(USAGE),
    }
}

const TIMEOUT_S: u64 = 5;

fn config_backend(repo: &Path) -> String {
    kf_config::painel_backend(&kf_config::ler(repo))
}

fn pick_backend(repo: &Path) -> (Option<Box<dyn Backend>>, Option<String>) {
    let config = config_backend(repo);
    let runner: Rc<dyn Runner> = Rc::new(SystemRunner::new(Duration::from_secs(TIMEOUT_S)));
    let env = |k: &str| std::env::var(k).ok();
    let b = pane_backend::choose(
        &config,
        &env,
        &pane_backend::which_path,
        runner,
        None,
        HerdrOptions::default(),
    );
    match b {
        Some(b) => (Some(b), None),
        None => (None, Some(pane_backend::missing(&config))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn help_prints_usage() {
        let (out, _, rc) = run(&a(&["--help"]));
        assert_eq!(rc, 0);
        assert!(out.contains("usage: kf pane"));
    }

    #[test]
    fn missing_subcommand_is_rc2() {
        let (_, err, rc) = run(&a(&[]));
        assert_eq!(rc, 2);
        assert!(err.contains("missing subcommand"));
    }

    #[test]
    fn flag_stops_at_separator() {
        let rest = a(&["--cwd", "/x", "--", "--cwd", "/y"]);
        assert_eq!(flag(&rest, "--cwd").as_deref(), Some("/x"));
        let rest = a(&["--", "--cwd", "/y"]);
        assert_eq!(flag(&rest, "--cwd"), None);
    }

    #[test]
    fn open_requires_cwd_and_command() {
        let repo = kf_test::scratch("pane-cli");
        let dir = repo.to_string_lossy().to_string();
        let args = a(&["--repo", &dir, "open", "--cwd", "/x"]);
        let (_, _, rc) = run(&args);
        assert!(rc == 1 || rc == 2);
    }
}
