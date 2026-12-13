use serde_json::Value;
use std::path::Path;
use std::process::Command;

pub const OVERRIDE_VAR: &str = "KF_ALLOW_MASTER_COMMIT";

pub struct RepoInfo {
    pub toplevel: String,
    pub branch: String,
    pub git_dir: String,
}

pub fn git_out(dir: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn repo_info(dir: &str) -> Option<RepoInfo> {
    let text = git_out(
        dir,
        &[
            "rev-parse",
            "--show-toplevel",
            "--abbrev-ref",
            "HEAD",
            "--absolute-git-dir",
        ],
    )?;
    let mut lines = text.lines();
    Some(RepoInfo {
        toplevel: lines.next()?.to_string(),
        branch: lines.next()?.to_string(),
        git_dir: lines.next()?.to_string(),
    })
}

pub fn base_branch(toplevel: &str) -> String {
    kf_config::ler(Path::new(toplevel))
        .get("desenvolvimento")
        .and_then(|d| d.get("ramo_principal"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("main")
        .to_string()
}

pub fn gate_commands(toplevel: &str) -> Vec<String> {
    kf_config::ler(Path::new(toplevel))
        .get("gate")
        .and_then(|g| g.get("full"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

pub fn seal_path(git_dir: &str) -> String {
    format!("{git_dir}/kf-gate-seal")
}

struct Invocation {
    sub: String,
    dir: Option<String>,
    args: Vec<String>,
    overridden: bool,
}

fn parse(seg: &[String]) -> Option<Invocation> {
    let mut i = 0;
    let mut overridden = false;
    while i < seg.len()
        && seg[i].contains('=')
        && !seg[i].starts_with('-')
        && !seg[i].starts_with('/')
    {
        if seg[i].starts_with(&format!("{OVERRIDE_VAR}=")) && seg[i].len() > OVERRIDE_VAR.len() + 1
        {
            overridden = true;
        }
        i += 1;
    }
    if seg.get(i).map(|s| s.rsplit('/').next().unwrap_or("")) != Some("git") {
        return None;
    }
    i += 1;
    let mut dir = None;
    while i < seg.len() && seg[i].starts_with('-') {
        if seg[i] == "-C" && i + 1 < seg.len() {
            dir = Some(seg[i + 1].clone());
            i += 2;
        } else if seg[i] == "-c" && i + 1 < seg.len() {
            i += 2;
        } else {
            i += 1;
        }
    }
    let sub = seg.get(i)?.clone();
    Some(Invocation {
        sub,
        dir,
        args: seg[i + 1..].to_vec(),
        overridden,
    })
}

fn resolve(cwd: &str, dir: &Option<String>) -> String {
    match dir {
        Some(d) if d.starts_with('/') => d.clone(),
        Some(d) => format!("{cwd}/{d}"),
        None => cwd.to_string(),
    }
}

fn is_cd(seg: &[String]) -> bool {
    seg.first().map(String::as_str) == Some("cd")
}

fn is_vault(toplevel: &str) -> bool {
    Path::new(toplevel).join("knowledge").is_dir()
        && Path::new(toplevel).join("AGENTS.md").is_file()
}

fn check_commit(inv: &Invocation, cwd: &str) -> Option<String> {
    if inv.overridden {
        return None;
    }
    let info = repo_info(&resolve(cwd, &inv.dir))?;
    if !is_vault(&info.toplevel) {
        return None;
    }
    let base = base_branch(&info.toplevel);
    let on_base = info.branch == base || info.branch == "master";
    if !on_base || Path::new(&format!("{}/MERGE_HEAD", info.git_dir)).exists() {
        return None;
    }
    Some(format!(
        "commit em {} do vault fora do merge: usa uma worktree (kf sb-worktree ensure) ou {OVERRIDE_VAR}=<razão> no comando",
        info.branch
    ))
}

fn check_push(inv: &Invocation, cwd: &str) -> Option<String> {
    if inv
        .args
        .iter()
        .any(|a| matches!(a.as_str(), "--delete" | "-d" | "--dry-run" | "-n") || a.starts_with(':'))
    {
        return None;
    }
    let info = repo_info(&resolve(cwd, &inv.dir))?;
    let base = base_branch(&info.toplevel);
    let remote_base = format!("origin/{base}");
    let heads = git_out(
        &info.toplevel,
        &["rev-parse", "HEAD", &format!("refs/remotes/{remote_base}")],
    );
    let head = match &heads {
        Some(h) => h.lines().next().unwrap_or("").to_string(),
        None => git_out(&info.toplevel, &["rev-parse", "HEAD"])?,
    };
    if heads.is_some()
        && Command::new("git")
            .arg("-C")
            .arg(&info.toplevel)
            .args(["merge-base", "--is-ancestor", &remote_base, "HEAD"])
            .status()
            .map(|s| !s.success())
            .unwrap_or(false)
    {
        return Some(format!(
            "{remote_base} não é ancestral de HEAD: integra a base (git merge {remote_base}) e corre `kf gate --full`"
        ));
    }
    if gate_commands(&info.toplevel).is_empty() {
        return None;
    }
    let sealed = std::fs::read_to_string(seal_path(&info.git_dir)).unwrap_or_default();
    if sealed.trim() != head {
        return Some(
            "sem selo de gate completo verde para o HEAD atual: corre `kf gate --full`".into(),
        );
    }
    None
}

pub fn evaluate(command: &str, cwd: &str) -> Option<String> {
    if !command.contains("git") {
        return None;
    }
    let mut seen_cd = false;
    for seg in super::segmentos(command) {
        if is_cd(&seg) {
            seen_cd = true;
            continue;
        }
        let Some(inv) = parse(&seg) else { continue };
        if !matches!(inv.sub.as_str(), "commit" | "push") {
            continue;
        }
        if seen_cd {
            return Some(format!(
                "`cd <dir> && git {}` encadeado: se o cd falhar, o git corre no sítio errado; use git -C <dir>",
                inv.sub
            ));
        }
        let reason = match inv.sub.as_str() {
            "commit" => check_commit(&inv, cwd),
            _ => check_push(&inv, cwd),
        };
        if reason.is_some() {
            return reason;
        }
    }
    None
}

pub fn run(stdin: &[u8]) -> (String, String, i32) {
    let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(stdin) else {
        return (String::new(), String::new(), 0);
    };
    if data.get("tool_name").and_then(Value::as_str) != Some("Bash") {
        return (String::new(), String::new(), 0);
    }
    let command = data
        .get("tool_input")
        .and_then(|i| i.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let cwd = data
        .get("cwd")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| {
            std::env::var("CLAUDE_PROJECT_DIR")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|d| d.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    match evaluate(command, &cwd) {
        Some(reason) => (String::new(), format!("push-guard: {reason}\n"), 2),
        None => (String::new(), String::new(), 0),
    }
}
