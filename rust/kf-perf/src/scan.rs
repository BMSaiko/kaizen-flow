use crate::cases::{self, Case};
use crate::stats::{self, Sample};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Deserialize, Debug)]
pub struct Report {
    pub commit: String,
    pub host: String,
    pub cpus: usize,
    pub load_start: f64,
    pub load_end: f64,
    pub warmup: usize,
    pub sp: String,
    pub cases: Vec<Sample>,
}

impl Report {
    pub fn read(path: &Path) -> Result<Report, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn same_machine(&self, other: &Report) -> bool {
        self.host == other.host && self.cpus == other.cpus
    }
}

pub fn load_average() -> f64 {
    std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|t| t.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0)
}

pub fn cpus() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

pub fn host() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|t| t.trim().to_string())
        .unwrap_or_default()
}

pub fn head_commit(repo: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub fn wall_clock_seconds(data: &serde_json::Value) -> Vec<f64> {
    let result = &data["results"][0];
    if let Some(times) = result["times"].as_array() {
        return times.iter().filter_map(serde_json::Value::as_f64).collect();
    }
    result["measurements"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|m| m["time_wall_clock"]["value"].as_f64())
                .collect()
        })
        .unwrap_or_default()
}

fn measure(
    bin: &Path,
    case: &Case,
    runs: usize,
    warmup: usize,
    work: &Path,
) -> Result<Sample, String> {
    let probe = cases::execute(bin, case)?;
    if !case.accepts(probe.rc) {
        return Err(format!(
            "{}: expected rc {}, got {}: {}",
            case.name,
            case.rc,
            probe.rc,
            String::from_utf8_lossy(&probe.stderr).trim()
        ));
    }
    let input = work.join("stdin");
    let export = work.join("export.json");
    std::fs::write(&input, case.stdin.clone().unwrap_or_default()).map_err(|e| e.to_string())?;
    let mut line = quote(&bin.to_string_lossy());
    for arg in &case.args {
        line.push(' ');
        line.push_str(&quote(arg));
    }
    let mut hyperfine = Command::new("hyperfine");
    hyperfine
        .args(["--shell=none", "--style=none", "--runs"])
        .arg(runs.to_string())
        .arg("--warmup")
        .arg(warmup.to_string())
        .arg("--input")
        .arg(&input)
        .arg("--export-json")
        .arg(&export)
        .env("KF_BIN", bin)
        .current_dir(&case.cwd);
    if probe.rc != 0 {
        hyperfine.arg("--ignore-failure");
    }
    let out = hyperfine
        .arg(line)
        .output()
        .map_err(|e| format!("hyperfine is required (cargo install hyperfine): {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{}: hyperfine: {}",
            case.name,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&export).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let times = wall_clock_seconds(&data);
    if times.len() != runs {
        return Err(format!("{}: {} of {runs} samples", case.name, times.len()));
    }
    Ok(stats::summarize(&case.name, &case.usage, probe.rc, &times))
}

pub struct Options {
    pub bin: PathBuf,
    pub runs: usize,
    pub warmup: usize,
}

pub fn run(
    cases: &[Case],
    options: &Options,
    repo: &Path,
    sp: &str,
) -> Result<(Report, Vec<String>), String> {
    let work = std::env::temp_dir().join(format!("kf-perf-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let load_start = load_average();
    let mut measured = Vec::new();
    let mut failures = Vec::new();
    for case in cases {
        match measure(&options.bin, case, options.runs, options.warmup, &work) {
            Ok(s) => {
                eprintln!("{:<22} {:>9.1} ms", s.name, s.median_ms);
                measured.push(s);
            }
            Err(message) => failures.push(message),
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let report = Report {
        commit: head_commit(repo),
        host: host(),
        cpus: cpus(),
        load_start,
        load_end: load_average(),
        warmup: options.warmup,
        sp: sp.to_string(),
        cases: measured,
    };
    Ok((report, failures))
}
