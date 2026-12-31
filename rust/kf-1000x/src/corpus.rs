use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize, Debug, Clone)]
pub(crate) struct Case {
    pub name: String,
    pub args: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Record {
    pub name: String,
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

const DEFAULT_SPEC: &str = "rust/kf-1000x/corpus/kf-spec.json";
const DEFAULT_BASELINE: &str = "rust/kf-1000x/corpus/kf-baseline.json";

pub fn normalize(text: &str) -> String {
    let stamp = kf_core::rx!(r"\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(\.\d+)?Z?");
    let version = kf_core::rx!(r#""version": "\d+\.\d+\.\d+""#);
    let stamped = stamp.replace_all(text, "<ts>");
    version
        .replace_all(&stamped, r#""version": "<version>""#)
        .into_owned()
}

pub(crate) fn load_spec(path: &str) -> Result<Vec<Case>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

pub(crate) fn execute(bin: &str, cases: &[Case]) -> Result<Vec<Record>, String> {
    let sandbox = std::env::temp_dir().join(format!(
        "kf-corpus-{}-{}",
        std::process::id(),
        SANDBOX_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let sp_root = sandbox.join("sps");
    let cache = sandbox.join("cache");
    fs::create_dir_all(&sp_root).map_err(|e| format!("{}: {e}", sp_root.display()))?;
    fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let result = cases
        .iter()
        .map(|case| {
            let output = Command::new(bin)
                .args(&case.args)
                .env("KF_SP_ROOT", &sp_root)
                .env("XDG_CACHE_HOME", &cache)
                .env("SB_CODE_ROOT", &sandbox)
                .output()
                .map_err(|e| format!("{bin}: {e}"))?;
            Ok(Record {
                name: case.name.clone(),
                rc: output.status.code().unwrap_or(-1),
                stdout: normalize(&String::from_utf8_lossy(&output.stdout)),
                stderr: normalize(&String::from_utf8_lossy(&output.stderr)),
            })
        })
        .collect();
    let _ = fs::remove_dir_all(&sandbox);
    result
}

pub fn compare(baseline: &[Record], current: &[Record]) -> Vec<String> {
    let mut diffs = Vec::new();
    if baseline.len() != current.len() {
        diffs.push(format!("count: {} != {}", baseline.len(), current.len()));
    }
    for (base, now) in baseline.iter().zip(current.iter()) {
        if base.name != now.name {
            diffs.push(format!("{}: name changed to {}", base.name, now.name));
            continue;
        }
        if base.rc != now.rc {
            diffs.push(format!("{}: rc {} != {}", base.name, base.rc, now.rc));
        }
        if base.stdout != now.stdout {
            diffs.push(format!("{}: stdout differs", base.name));
        }
        if base.stderr != now.stderr {
            diffs.push(format!("{}: stderr differs", base.name));
        }
    }
    diffs
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

const USAGE: &str = "usage: kf 1000x corpus <record|diff>";

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return (format!("{USAGE}\n"), String::new(), 0);
    }
    let bin = flag(args, "--bin").unwrap_or_else(|| {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "kf".to_string())
    });
    let spec = flag(args, "--spec").unwrap_or_else(|| DEFAULT_SPEC.to_string());
    let cases = match load_spec(&spec) {
        Ok(cases) => cases,
        Err(e) => return (String::new(), format!("{e}\n"), 1),
    };
    let records = match execute(&bin, &cases) {
        Ok(records) => records,
        Err(e) => return (String::new(), format!("{e}\n"), 1),
    };
    match args.first().map(String::as_str) {
        Some("record") => {
            let out = flag(args, "--out").unwrap_or_else(|| DEFAULT_BASELINE.to_string());
            let text = match serde_json::to_string_pretty(&records) {
                Ok(text) => text,
                Err(e) => return (String::new(), format!("corpus: {e}\n"), 1),
            };
            match fs::write(&out, text) {
                Ok(()) => (
                    format!("recorded {} cases\n", records.len()),
                    String::new(),
                    0,
                ),
                Err(e) => (String::new(), format!("{out}: {e}\n"), 1),
            }
        }
        Some("diff") => {
            let path = flag(args, "--baseline").unwrap_or_else(|| DEFAULT_BASELINE.to_string());
            let baseline: Vec<Record> = match fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            {
                Ok(b) => b,
                Err(e) => return (String::new(), format!("{path}: {e}\n"), 1),
            };
            let diffs = compare(&baseline, &records);
            let mut out = String::new();
            for d in &diffs {
                out.push_str(d);
                out.push('\n');
            }
            out.push_str(&format!("{} differences\n", diffs.len()));
            (out, String::new(), if diffs.is_empty() { 0 } else { 1 })
        }
        _ => (String::new(), format!("{USAGE}\n"), 2),
    }
}
