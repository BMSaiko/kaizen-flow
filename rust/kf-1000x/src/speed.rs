use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Sample {
    pub name: String,
    pub median_ms: f64,
    pub min_ms: f64,
    #[serde(default)]
    pub runs: usize,
}

pub fn parse_hyperfine(name: &str, json: &str) -> Result<Sample, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let result = value
        .get("results")
        .and_then(|r| r.get(0))
        .ok_or_else(|| "no results".to_string())?;
    let stats = result
        .get("summary")
        .and_then(|s| s.get("time_wall_clock"))
        .unwrap_or(result);
    let field = |key: &str| {
        stats
            .get(key)
            .and_then(|v| v.as_f64())
            .map(|s| s * 1000.0)
            .ok_or_else(|| format!("missing {key}"))
    };
    Ok(Sample {
        name: name.to_string(),
        median_ms: field("median")?,
        min_ms: field("min")?,
        runs: 0,
    })
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Regression(f64),
    Gain(f64),
    Same,
}

pub fn classify(base: f64, current: f64, tolerance: f64) -> Change {
    if base <= 0.0 || current <= 0.0 {
        return Change::Same;
    }
    let limit = 1.0 + tolerance / 100.0;
    if current > base * limit {
        Change::Regression(current / base)
    } else if base > current * limit {
        Change::Gain(base / current)
    } else {
        Change::Same
    }
}

pub fn compare(base: &[Sample], current: &[Sample], tolerance: f64) -> (String, bool) {
    let mut out = String::new();
    let mut regressed = false;
    for cur in current {
        let Some(old) = base.iter().find(|s| s.name == cur.name) else {
            out.push_str(&format!("{}: new ({:.2} ms)\n", cur.name, cur.median_ms));
            continue;
        };
        match classify(old.median_ms, cur.median_ms, tolerance) {
            Change::Regression(r) => {
                regressed = true;
                out.push_str(&format!(
                    "{}: regression x{r:.2} ({:.2} -> {:.2} ms)\n",
                    cur.name, old.median_ms, cur.median_ms
                ));
            }
            Change::Gain(g) => out.push_str(&format!(
                "{}: gain x{g:.2} ({:.2} -> {:.2} ms)\n",
                cur.name, old.median_ms, cur.median_ms
            )),
            Change::Same => {
                out.push_str(&format!("{}: same ({:.2} ms)\n", cur.name, cur.median_ms))
            }
        }
    }
    let mut warned: Vec<&str> = Vec::new();
    for s in current.iter().chain(base.iter()) {
        if s.runs == 1 && !warned.contains(&s.name.as_str()) {
            warned.push(&s.name);
            out.push_str(&format!(
                "warning: {}: measured with 1 run; not repeatable (minimum 5 samples, see core/skills/1000x/references/benchmark-checklist.md)\n",
                s.name
            ));
        }
    }
    if let Some(slow) = current
        .iter()
        .max_by(|a, b| a.median_ms.partial_cmp(&b.median_ms).unwrap())
    {
        out.push_str(&format!(
            "bottleneck: {} ({:.2} ms)\n",
            slow.name, slow.median_ms
        ));
    }
    (out, regressed)
}

fn flags(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].clone())
        .collect()
}

fn flag(args: &[String], name: &str) -> Option<String> {
    flags(args, name).into_iter().next()
}

fn load(path: &str) -> Result<Vec<Sample>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

fn measure(name: &str, command: &str, runs: &str, bin: &str) -> Result<Sample, String> {
    let tmp = std::env::temp_dir().join(format!("kf-speed-{}-{name}.json", std::process::id()));
    let status = Command::new(bin)
        .args(["-N", "--warmup", "5", "--runs", runs, "--export-json"])
        .arg(&tmp)
        .arg(command)
        .output()
        .map_err(|e| format!("{bin}: {e}"))?;
    if !status.status.success() {
        return Err(format!(
            "{name}: command failed: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        ));
    }
    let json = fs::read_to_string(&tmp).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    parse_hyperfine(name, &json)
}

const RECORD_USAGE: &str =
    "usage: kf 1000x speed record --out F [--runs N] [--hyperfine CMD] --cmd NAME=COMMAND ...\nruns at the vault root (KF_ROOT or the nearest dir with AGENTS.md + .claude)\n";
const COMPARE_USAGE: &str =
    "usage: kf 1000x speed compare --baseline F --current F [--tolerance PCT]\n";

pub fn is_vault_root(dir: &Path) -> bool {
    dir.join("AGENTS.md").is_file() && dir.join(".claude").is_dir()
}

pub fn find_vault_root(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(p) = dir {
        if is_vault_root(p) {
            return Some(p.to_path_buf());
        }
        dir = p.parent();
    }
    None
}

pub fn check_record_cwd(cwd: &Path, kf_root: Option<&Path>) -> Result<PathBuf, String> {
    let root = match kf_root {
        Some(r) if !r.as_os_str().is_empty() => Some(r.to_path_buf()),
        _ => find_vault_root(cwd),
    };
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    match root {
        Some(r) if canon(&r) == canon(cwd) => Ok(r),
        Some(r) => Err(format!(
            "speed record must run at the vault root {} (cwd is {}); the baseline is only valid there",
            r.display(),
            cwd.display()
        )),
        None => Err(format!(
            "speed record must run at the vault root (no AGENTS.md + .claude found from {} upward); the baseline is only valid there",
            cwd.display()
        )),
    }
}

fn record(args: &[String]) -> (String, String, i32) {
    let Some(out_path) = flag(args, "--out") else {
        return (String::new(), RECORD_USAGE.to_string(), 2);
    };
    let runs = flag(args, "--runs").unwrap_or_else(|| "100".to_string());
    let bin = flag(args, "--hyperfine").unwrap_or_else(|| "hyperfine".to_string());
    let cmds = flags(args, "--cmd");
    if cmds.is_empty() {
        return (String::new(), RECORD_USAGE.to_string(), 2);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let kf_root = std::env::var_os("KF_ROOT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    if let Err(e) = check_record_cwd(&cwd, kf_root.as_deref()) {
        return (String::new(), format!("{e}\n"), 1);
    }
    let runs_count = runs.parse::<usize>().unwrap_or(100);
    let mut samples = Vec::new();
    let mut out = String::new();
    for cmd in &cmds {
        let Some((name, command)) = cmd.split_once('=') else {
            return (String::new(), format!("bad --cmd: {cmd}\n"), 2);
        };
        match measure(name, command, &runs, &bin) {
            Ok(mut s) => {
                s.runs = runs_count;
                out.push_str(&format!(
                    "{}: median {:.2} ms, min {:.2} ms\n",
                    s.name, s.median_ms, s.min_ms
                ));
                samples.push(s);
            }
            Err(e) => return (out, format!("{name}: {e}\n"), 1),
        }
    }
    match serde_json::to_string_pretty(&samples)
        .map_err(|e| e.to_string())
        .and_then(|t| fs::write(&out_path, t).map_err(|e| e.to_string()))
    {
        Ok(()) => (out, String::new(), 0),
        Err(e) => (out, format!("{out_path}: {e}\n"), 1),
    }
}

fn compare_cmd(args: &[String]) -> (String, String, i32) {
    let (Some(base), Some(current)) = (flag(args, "--baseline"), flag(args, "--current")) else {
        return (String::new(), COMPARE_USAGE.to_string(), 2);
    };
    let tolerance = flag(args, "--tolerance")
        .and_then(|t| t.parse::<f64>().ok())
        .unwrap_or(20.0);
    match (load(&base), load(&current)) {
        (Ok(b), Ok(c)) => {
            let (out, regressed) = compare(&b, &c, tolerance);
            (out, String::new(), if regressed { 1 } else { 0 })
        }
        (Err(e), _) | (_, Err(e)) => (String::new(), format!("{e}\n"), 1),
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("record") => record(&args[1..]),
        Some("compare") => compare_cmd(&args[1..]),
        _ => (
            String::new(),
            format!("usage: kf 1000x speed <record|compare>\n{RECORD_USAGE}{COMPARE_USAGE}"),
            2,
        ),
    }
}
