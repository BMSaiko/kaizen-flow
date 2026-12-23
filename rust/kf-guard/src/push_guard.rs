use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const OVERRIDE_VAR: &str = "KF_ALLOW_MASTER_COMMIT";

pub(crate) struct RepoInfo {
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

pub(crate) fn repo_info(dir: &str) -> Option<RepoInfo> {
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

pub(crate) fn base_branch(toplevel: &str) -> String {
    kf_config::ler(Path::new(toplevel))
        .get("desenvolvimento")
        .and_then(|d| d.get("ramo_principal"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("main")
        .to_string()
}

pub(crate) fn gate_commands(toplevel: &str) -> Vec<String> {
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

pub fn kf_bin() -> String {
    std::env::var("KF_BIN")
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "kf".into())
}

pub(crate) fn docs_check_cmd(toplevel: &str) -> Option<String> {
    let c = kf_config::ler(Path::new(toplevel));
    kf_config::gate_docs(&c).then(|| format!("{} docs-check", kf_bin()))
}

pub(crate) fn seal_path(git_dir: &str) -> String {
    format!("{git_dir}/kf-gate-seal")
}

const INLINE_LIMIT: usize = 400;

struct Refusal {
    reason: String,
    next: String,
}

impl Refusal {
    fn new(reason: impl Into<String>, next: impl Into<String>) -> Self {
        Refusal {
            reason: reason.into(),
            next: next.into(),
        }
    }

    fn render(self) -> String {
        format!("{}\n  Próximo: {}", self.reason, self.next)
    }
}

fn pending_slug(toplevel: &str) -> String {
    git_out(toplevel, &["status", "--porcelain", "-z"])
        .and_then(|s| {
            let first = s.split('\0').next()?;
            let path = first.split_once(' ')?.1.trim_start();
            Some(crate::repo_guard::slug_of(path))
        })
        .unwrap_or_else(|| "<slug>".into())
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

pub(crate) fn is_cd(seg: &[String]) -> bool {
    seg.first().map(String::as_str) == Some("cd")
}

fn is_vault(toplevel: &str) -> bool {
    Path::new(toplevel).join("knowledge").is_dir()
        && Path::new(toplevel).join("AGENTS.md").is_file()
}

fn check_commit(inv: &Invocation, cwd: &str) -> Option<Refusal> {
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
    Some(Refusal::new(
        format!(
            "commit em {} do vault fora do merge: commita numa worktree, ou usa {OVERRIDE_VAR}=<razão> no comando",
            info.branch
        ),
        format!(
            "kf sb-worktree ensure {} --repo \"{}\"",
            pending_slug(&info.toplevel),
            info.toplevel
        ),
    ))
}

const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

fn sync_base(toplevel: &str, base: &str) -> Result<(), String> {
    if git_out(toplevel, &["remote", "get-url", "origin"]).is_none() {
        return Ok(());
    }
    let mut child = Command::new("git")
        .arg("-C")
        .arg(toplevel)
        .args(["fetch", "--quiet", "origin", base])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("git fetch origin {base}: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!("git fetch origin {base} falhou ({status})"));
            }
            Ok(None) if start.elapsed() >= FETCH_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "git fetch origin {base} excedeu {}s",
                    FETCH_TIMEOUT.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("git fetch origin {base}: {e}")),
        }
    }
}

fn check_push(inv: &Invocation, cwd: &str, warnings: &mut Vec<String>) -> Option<Refusal> {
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
    if let Err(e) = sync_base(&info.toplevel, &base) {
        warnings.push(format!(
            "{e}; a usar o ref local {remote_base}, que pode estar desatualizado"
        ));
    }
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
        let top = &info.toplevel;
        return Some(Refusal::new(
            format!("{remote_base} não é ancestral de HEAD: corre `git fetch origin {base} && git merge {remote_base}` e depois `kf gate --full`"),
            format!(
                "git -C \"{top}\" fetch origin {base} && git -C \"{top}\" merge {remote_base} && kf gate --full --repo \"{top}\""
            ),
        ));
    }
    if gate_commands(&info.toplevel).is_empty() {
        return None;
    }
    let sealed = std::fs::read_to_string(seal_path(&info.git_dir)).unwrap_or_default();
    if sealed.trim() != head {
        return Some(Refusal::new(
            "sem selo de gate completo verde para o HEAD atual",
            format!("kf gate --full --repo \"{}\"", info.toplevel),
        ));
    }
    None
}

fn cd_target(seg: &[String]) -> Option<&str> {
    seg.iter()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .map(String::as_str)
}

fn expand_home(target: &str, home: Option<&str>) -> String {
    match (target, home) {
        ("~", Some(h)) => h.to_string(),
        (t, Some(h)) if t.starts_with("~/") => format!("{}{}", h.trim_end_matches('/'), &t[1..]),
        (t, _) => t.to_string(),
    }
}

fn assignment(tok: &str) -> Option<(&str, &str)> {
    let (name, value) = tok.split_once('=')?;
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

pub(crate) fn expand_vars(
    target: &str,
    vars: &std::collections::HashMap<String, String>,
) -> String {
    let bytes = target.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut j = start;
            let mut braced = false;
            if j < bytes.len() && bytes[j] == b'{' {
                braced = true;
                j += 1;
            }
            let name_start = j;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if braced && j < bytes.len() && bytes[j] == b'}' {
                j += 1;
            }
            let name = &target[name_start..j];
            if !name.is_empty() {
                if let Some(v) = vars.get(name) {
                    out.push_str(v);
                    i = j;
                    continue;
                }
            }
            out.push('$');
            i = start;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

pub(crate) fn record_assignments(
    seg: &[String],
    vars: &mut std::collections::HashMap<String, String>,
) -> bool {
    if !seg.iter().all(|s| assignment(s).is_some()) {
        return false;
    }
    for (name, value) in seg.iter().filter_map(|s| assignment(s)) {
        let value = expand_vars(value, vars);
        vars.insert(name.to_string(), value);
    }
    true
}

pub(crate) fn cd_dir(
    seg: &[String],
    current: &str,
    event_cwd: &str,
    vars: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let Some(target) = cd_target(seg) else {
        return Some(event_cwd.to_string());
    };
    let home = std::env::var("HOME").ok();
    let expanded = expand_vars(&expand_home(target, home.as_deref()), vars);
    let target = expanded.as_str();
    if target.contains('$') || (current.is_empty() && !target.starts_with('/')) {
        return None;
    }
    let path = Path::new(current).join(target);
    path.is_dir().then(|| path.to_string_lossy().into_owned())
}

fn known_vars() -> std::collections::HashMap<String, String> {
    std::env::var("HOME")
        .map(|home| ("HOME".to_string(), home))
        .into_iter()
        .collect()
}

pub fn evaluate_with_warnings(command: &str, cwd: &str) -> (Option<String>, Vec<String>) {
    let mut warnings = Vec::new();
    if !command.contains("git") {
        return (None, warnings);
    }
    let mut effective = cwd.to_string();
    let mut unsafe_cd = false;
    let mut target: Option<String> = None;
    let mut vars = known_vars();
    let segments = super::segmentos_sep(command);
    for (index, (seg, sep)) in segments.iter().enumerate() {
        if is_cd(seg) {
            let dir = cd_dir(seg, target.as_deref().unwrap_or(&effective), cwd, &vars);
            if !is_guarded(sep, segments.get(index + 1), dir.is_some()) {
                unsafe_cd = true;
            }
            if unsafe_cd {
                target = dir.or_else(|| cd_target(seg).map(String::from));
            } else {
                effective = dir.unwrap_or(effective);
            }
            continue;
        }
        if record_assignments(seg, &mut vars) {
            continue;
        }
        let Some(mut inv) = parse(seg) else {
            continue;
        };
        inv.dir = inv.dir.map(|d| {
            let home = std::env::var("HOME").ok();
            expand_vars(&expand_home(&d, home.as_deref()), &vars)
        });
        if !matches!(inv.sub.as_str(), "commit" | "push") {
            continue;
        }
        if unsafe_cd {
            return (
                Some(unsafe_cd_refusal(command, cwd, &inv.sub, seg, target.as_deref()).render()),
                warnings,
            );
        }
        let reason = match inv.sub.as_str() {
            "commit" => check_commit(&inv, &effective),
            _ => check_push(&inv, &effective, &mut warnings),
        };
        if let Some(refusal) = reason {
            return (Some(refusal.render()), warnings);
        }
    }
    (None, warnings)
}

pub fn evaluate(command: &str, cwd: &str) -> Option<String> {
    evaluate_with_warnings(command, cwd).0
}

fn shell_word(token: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./=:@,+%^~".contains(c);
    let redirect = token
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .starts_with(['<', '>', '&'])
        && !token.contains(' ');
    if redirect || (!token.is_empty() && token.chars().all(plain)) {
        token.to_string()
    } else if token.contains('$') && !token.contains(['"', '\\', '`']) {
        format!("\"{token}\"")
    } else {
        format!("'{}'", token.replace('\'', "'\\''"))
    }
}

fn git_in(seg: &[String], dir: &str) -> String {
    let mut words = Vec::new();
    let mut placed = false;
    for token in seg {
        if let Some((name, value)) = assignment(token).filter(|_| !placed) {
            words.push(format!("{name}={}", shell_word(value)));
            continue;
        }
        words.push(shell_word(token));
        if !placed {
            words.push(format!("-C \"{dir}\""));
            placed = true;
        }
    }
    words.join(" ")
}

fn is_guarded(sep: &str, next: Option<&(Vec<String>, String)>, resolved: bool) -> bool {
    let exits = || next.is_some_and(|(seg, _)| seg.first().is_some_and(|w| w == "exit"));
    sep == "&&" || (sep == "||" && resolved && exits())
}

fn every_cd_guarded(command: &str, cwd: &str) -> bool {
    let segments = super::segmentos_sep(command);
    let mut vars = known_vars();
    let mut current = cwd.to_string();
    for (index, (seg, sep)) in segments.iter().enumerate() {
        if !is_cd(seg) {
            record_assignments(seg, &mut vars);
            continue;
        }
        let dir = cd_dir(seg, &current, cwd, &vars);
        if !is_guarded(sep, segments.get(index + 1), dir.is_some()) {
            return false;
        }
        current = dir.unwrap_or(current);
    }
    true
}

fn unsafe_cd_refusal(
    command: &str,
    cwd: &str,
    sub: &str,
    seg: &[String],
    target: Option<&str>,
) -> Refusal {
    let next = match crate::rewrite::guard_cd(command).filter(|fixed| every_cd_guarded(fixed, cwd))
    {
        Some(fixed) if fixed.len() <= INLINE_LIMIT => fixed,
        Some(_) => crate::rewrite::guarded_cds(command).unwrap_or_default(),
        None => git_in(seg, target.unwrap_or(".")),
    };
    Refusal::new(
        format!(
            "`cd <dir>` seguido de `;`, nova linha ou `||` antes de `git {sub}`: se o cd falhar, o git corre no sítio errado; use `cd <dir> && git ...` ou git -C <dir>"
        ),
        next,
    )
}

const REWRITABLE_PROGRAMS: [&str; 14] = [
    "cd", "echo", "printf", "true", "test", "[", "ls", "cat", "grep", "head", "tail", "wc", "pwd",
    "set",
];
const REWRITABLE_GIT: [&str; 7] = [
    "add",
    "commit",
    "status",
    "log",
    "diff",
    "show",
    "rev-parse",
];
const HARMLESS_REDIRECTS: [&str; 4] = ["2>&1", "2>/dev/null", ">/dev/null", "2> /dev/null"];

const NOT_LITERAL: [char; 7] = ['$', '`', '\\', '<', '>', '{', '#'];

fn is_literal_local_command(command: &str) -> bool {
    let plain = HARMLESS_REDIRECTS
        .iter()
        .fold(command.to_string(), |c, r| c.replace(r, " "));
    if plain.contains(NOT_LITERAL) {
        return false;
    }
    let commands = crate::repo_guard::tokenize(&plain);
    let cds = commands.iter().filter(|c| is_cd(&c.toks)).count();
    let starts_with_cd = commands.first().is_some_and(|c| {
        is_cd(&c.toks) && c.toks.len() == 2 && c.toks[1].starts_with(['/', '~', '.'])
    });
    cds == 1
        && starts_with_cd
        && commands.iter().all(|c| match c.toks[0].as_str() {
            "git" => {
                c.toks
                    .get(1)
                    .is_some_and(|sub| REWRITABLE_GIT.contains(&sub.as_str()))
                    && !c
                        .toks
                        .iter()
                        .any(|a| a.starts_with("--am") || a.starts_with("--ou"))
            }
            name => REWRITABLE_PROGRAMS.contains(&name),
        })
}

fn safe_rewrite(command: &str, cwd: &str) -> Option<String> {
    if !is_literal_local_command(command) || evaluate(command, cwd).is_none() {
        return None;
    }
    crate::rewrite::guard_cd(command).filter(|fixed| evaluate(fixed, cwd).is_none())
}

pub fn run(stdin: &[u8]) -> (String, String, i32) {
    respond(stdin, kf_modelos::applies_hook_rewrites())
}

pub fn respond(stdin: &[u8], rewrites: bool) -> (String, String, i32) {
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
        .or_else(kf_core::session::project_dir)
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|d| d.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    if let Some(fixed) = safe_rewrite(command, &cwd).filter(|_| rewrites) {
        let mut input = data.get("tool_input").cloned().unwrap_or_default();
        input["command"] = Value::String(fixed);
        let out = serde_json::json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": input,
            "additionalContext": "push-guard: comando reescrito, `|| exit 1` acrescentado a cada `cd <dir>` antes do commit",
        }});
        return (format!("{out}\n"), String::new(), 0);
    }
    let (reason, warnings) = evaluate_with_warnings(command, &cwd);
    let mut err: String = warnings
        .iter()
        .map(|w| format!("push-guard: aviso: {w}\n"))
        .collect();
    match reason {
        Some(reason) => {
            err.push_str(&format!("push-guard: {reason}\n"));
            (String::new(), err, 2)
        }
        None => (String::new(), err, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::expand_home;

    #[test]
    fn tilde_expands_only_as_home_prefix() {
        assert_eq!(expand_home("~/a/b", Some("/home/u")), "/home/u/a/b");
        assert_eq!(expand_home("~", Some("/home/u")), "/home/u");
        assert_eq!(expand_home("~/a", Some("/home/u/")), "/home/u/a");
        assert_eq!(expand_home("~x/a", Some("/home/u")), "~x/a");
        assert_eq!(expand_home("rel/a", Some("/home/u")), "rel/a");
        assert_eq!(expand_home("~/a", None), "~/a");
    }
}
