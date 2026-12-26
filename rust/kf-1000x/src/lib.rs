pub mod corpus;
pub mod prop;
pub mod prove;
pub mod prune;
pub mod speed;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const MODES: [&str; 4] = ["speed", "prune", "prop", "prove"];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct State {
    pub mode: String,
    pub iterations: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            mode: "idle".to_string(),
            iterations: 0,
        }
    }
}

fn state_path(dir: &Path) -> PathBuf {
    dir.join("1000x-state.json")
}

pub fn load(dir: &Path) -> State {
    fs::read_to_string(state_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, state: &State) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(state_path(dir), text).map_err(|e| e.to_string())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn state_dir(args: &[String]) -> PathBuf {
    flag(args, "--state-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".kaizen/estado"))
}

pub const USAGE: &str =
    "usage: kf 1000x <status|step <speed|prune|prop|prove>> [--json] [--state-dir DIR]\n       kf 1000x speed record --out F [--runs N] [--hyperfine CMD] --cmd NAME=COMMAND ...\n       kf 1000x speed compare --baseline F --current F [--tolerance PCT]\n       kf 1000x prune plan --crate C --bin B --spec S --baseline F\n       kf 1000x prune gate --step NAME=COMMAND ... --before-lines N --after-lines N [--dir DIR]\n       kf 1000x prop <check --registry FILE --root DIR|guard --root DIR --rev REV>\n       kf 1000x prove check --registry FILE --root DIR [--run-kani] [--cargo CMD]\n       kf 1000x corpus <record|diff> [--bin B] [--spec S] [--out F] [--baseline F]\n";

pub fn run(args: &[String]) -> (String, String, i32) {
    let dir = state_dir(args);
    match args.first().map(String::as_str) {
        Some("status") => {
            let state = load(&dir);
            let out = if args.iter().any(|a| a == "--json") {
                format!("{}\n", serde_json::to_string(&state).unwrap())
            } else {
                format!("mode={} iterations={}\n", state.mode, state.iterations)
            };
            (out, String::new(), 0)
        }
        Some("prop") => prop::run(&args[1..]),
        Some("prune") => prune::run(&args[1..]),
        Some("prove") => prove::run(&args[1..]),
        Some("speed") => speed::run(&args[1..]),
        Some("corpus") => corpus::run(&args[1..]),
        Some("step") => match args.get(1).map(String::as_str) {
            Some(mode) if MODES.contains(&mode) => {
                let mut state = load(&dir);
                state.mode = mode.to_string();
                state.iterations += 1;
                match save(&dir, &state) {
                    Ok(()) => (
                        format!("{mode} iteration {}\n", state.iterations),
                        String::new(),
                        0,
                    ),
                    Err(e) => (String::new(), format!("{e}\n"), 1),
                }
            }
            other => (
                String::new(),
                format!("unknown mode: {}\n{USAGE}", other.unwrap_or("")),
                2,
            ),
        },
        _ => (String::new(), USAGE.to_string(), 2),
    }
}
