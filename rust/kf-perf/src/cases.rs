use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Deserialize, Clone, Debug)]
pub struct Case {
    pub name: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub usage: String,
    #[serde(default)]
    pub rc: i32,
    #[serde(default)]
    pub other_rc: Option<i32>,
    #[serde(default)]
    pub stdin: Option<String>,
    #[serde(default = "guarded")]
    pub guard: bool,
}

fn guarded() -> bool {
    true
}

impl Case {
    pub fn accepts(&self, rc: i32) -> bool {
        rc == self.rc || Some(rc) == self.other_rc
    }
}

pub struct Context {
    pub repo: PathBuf,
    pub vault: PathBuf,
    pub sp: String,
    pub sp_file: String,
}

impl Context {
    pub fn expand(&self, text: &str) -> String {
        text.replace("{repo}", &self.repo.to_string_lossy())
            .replace("{vault}", &self.vault.to_string_lossy())
            .replace("{sp_file}", &self.sp_file)
            .replace("{sp}", &self.sp)
    }

    pub fn resolve(&self, case: &Case) -> Case {
        Case {
            name: case.name.clone(),
            args: case.args.iter().map(|a| self.expand(a)).collect(),
            cwd: self.expand(&case.cwd),
            usage: case.usage.clone(),
            rc: case.rc,
            other_rc: case.other_rc,
            guard: case.guard,
            stdin: case.stdin.as_deref().map(|s| self.expand(s)),
        }
    }
}

pub fn load(path: &Path, only: &[String]) -> Result<Vec<Case>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut cases: Vec<Case> =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(unknown) = only.iter().find(|n| !cases.iter().any(|c| &c.name == *n)) {
        return Err(format!("unknown case: {unknown}"));
    }
    if !only.is_empty() {
        cases.retain(|c| only.contains(&c.name));
    }
    Ok(cases)
}

#[derive(PartialEq, Eq, Debug)]
pub struct Output {
    pub rc: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub fn execute(bin: &Path, case: &Case) -> Result<Output, String> {
    let mut child = Command::new(bin)
        .args(&case.args)
        .env("KF_BIN", bin)
        .current_dir(&case.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {}: {e}", case.name, bin.display()))?;
    if let Some(mut pipe) = child.stdin.take() {
        let input = case.stdin.clone().unwrap_or_default();
        let _ = std::io::Write::write_all(&mut pipe, input.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{}: {e}", case.name))?;
    Ok(Output {
        rc: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: out.stderr,
    })
}
