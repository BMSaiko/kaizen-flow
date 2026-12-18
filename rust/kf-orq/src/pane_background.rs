use crate::pane_backend::{Backend, BackendError, Result, LOG_LINES};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_AGE_DAYS: u64 = 2;

pub(crate) fn default_state_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".claude").join("sp-fila-paineis")
}

pub(crate) fn system_boot() -> Option<f64> {
    let up = fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = up.split_whitespace().next()?.parse().ok()?;
    Some(kf_disco::agora() - secs)
}

fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(BackendError(msg.into()))
}

pub struct Background {
    dir: PathBuf,
    children: RefCell<HashMap<String, Child>>,
    boot: Option<f64>,
}

impl Background {
    pub fn new(state_dir: Option<PathBuf>) -> Self {
        Self {
            dir: state_dir.unwrap_or_else(default_state_dir),
            children: RefCell::new(HashMap::new()),
            boot: system_boot(),
        }
    }

    pub fn with_boot(mut self, boot: Option<f64>) -> Self {
        self.boot = boot;
        self
    }

    fn record(&self, id: &str) -> Option<Value> {
        let n: i64 = id.parse().ok()?;
        kf_disco::read_json(&self.dir.join(format!("{n}.json")))
    }

    fn cleanup(&self) {
        let limit = SystemTime::now() - Duration::from_secs(MAX_AGE_DAYS * 86400);
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
                continue;
            };
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .map(|m| m < limit)
                .unwrap_or(false);
            if old && !self.alive(&stem) {
                let log = self
                    .record(&stem)
                    .and_then(|r| r.get("log").and_then(Value::as_str).map(PathBuf::from))
                    .unwrap_or_else(|| path.with_extension("log"));
                let _ = fs::remove_file(log);
                let _ = fs::remove_file(&path);
            }
        }
    }

    fn alive(&self, id: &str) -> bool {
        if let Some(child) = self.children.borrow_mut().get_mut(id) {
            return matches!(child.try_wait(), Ok(None));
        }
        let started = self
            .record(id)
            .and_then(|r| r.get("inicio").and_then(Value::as_f64))
            .unwrap_or(0.0);
        if let Some(boot) = self.boot {
            if self.record(id).is_some() && started < boot {
                return false;
            }
        }
        id.parse::<i64>().map(kf_disco::pid_vivo).unwrap_or(false)
    }
}

impl Backend for Background {
    fn name(&self) -> &'static str {
        "background"
    }

    fn interactive(&self) -> bool {
        false
    }

    fn open(&self, cmd: &[String], cwd: &str, _project: Option<&str>) -> Result<String> {
        if !Path::new(cwd).is_dir() {
            return err(format!("cwd does not exist: {cwd}"));
        }
        fs::create_dir_all(&self.dir).map_err(|e| BackendError(e.to_string()))?;
        self.cleanup();
        let (prog, rest) = cmd
            .split_first()
            .ok_or_else(|| BackendError("empty command".into()))?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp = self
            .dir
            .join(format!("new-{}-{nanos}.log", std::process::id()));
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&temp)
            .map_err(|e| BackendError(e.to_string()))?;
        let log_err = log.try_clone().map_err(|e| BackendError(e.to_string()))?;
        let spawned = Command::new(prog)
            .args(rest)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err))
            .process_group(0)
            .spawn();
        let child = match spawned {
            Ok(c) => c,
            Err(e) => {
                let _ = fs::remove_file(&temp);
                return err(format!("could not launch {prog:?}: {e}"));
            }
        };
        let id = child.id().to_string();
        let final_log = self.dir.join(format!("{id}.log"));
        let log_path = if fs::rename(&temp, &final_log).is_ok() {
            final_log
        } else {
            temp
        };
        let record = json!({"pid": child.id(), "cwd": cwd, "log": log_path.to_string_lossy(), "inicio": kf_disco::agora()});
        fs::write(self.dir.join(format!("{id}.json")), record.to_string())
            .map_err(|e| BackendError(e.to_string()))?;
        self.children.borrow_mut().insert(id.clone(), child);
        Ok(id)
    }

    fn list(&self) -> Result<BTreeMap<String, Option<String>>> {
        let mut out = BTreeMap::new();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(out);
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(rec) = self.record(stem) else {
                continue;
            };
            let Some(pid) = rec.get("pid").and_then(Value::as_i64) else {
                continue;
            };
            if self.alive(&pid.to_string()) {
                out.insert(
                    pid.to_string(),
                    rec.get("cwd").and_then(Value::as_str).map(String::from),
                );
            }
        }
        Ok(out)
    }

    fn state(&self, id: &str) -> Result<&'static str> {
        Ok(if self.record(id).is_some() && self.alive(id) {
            "alive"
        } else {
            "dead"
        })
    }

    fn close(&self, id: &str) -> Result<bool> {
        if self.state(id)? != "alive" {
            return Ok(false);
        }
        let pid: i64 = id
            .parse()
            .map_err(|_| BackendError(format!("invalid id: {id}")))?;
        let group = format!("-{pid}");
        let ok = Command::new("kill")
            .args(["-TERM", "--", &group])
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .stderr(Stdio::null())
                .status();
        }
        if let Some(child) = self.children.borrow_mut().get_mut(id) {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while matches!(child.try_wait(), Ok(None)) && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(true)
    }

    fn screen(&self, id: &str) -> String {
        let Some(rec) = self.record(id) else {
            return String::new();
        };
        let Some(log) = rec.get("log").and_then(Value::as_str) else {
            return String::new();
        };
        let Ok(bytes) = fs::read(log) else {
            return String::new();
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
    }
}
