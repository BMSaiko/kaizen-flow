use crate::{e_segredo, heredoc_tag, push_guard, segmentos_sep, skip_heredocs};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DEFAULT_MAX_AGE_HOURS: u64 = 24;
const PREFIXES: [&str; 12] = [
    "do", "then", "else", "if", "while", "!", "sudo", "time", "nohup", "command", "rtk", "env",
];
const RUNNERS: [&str; 6] = ["npx", "pnpm", "yarn", "bunx", "exec", "dlx"];
const GREP_VALUE_FLAGS: [&str; 10] = [
    "-e",
    "-f",
    "-m",
    "-A",
    "-B",
    "-C",
    "-d",
    "-D",
    "--include",
    "--exclude",
];

pub struct CommandHit {
    pub rule: &'static str,
    pub reason: String,
}

fn hit(rule: &'static str, reason: impl Into<String>) -> Option<CommandHit> {
    Some(CommandHit {
        rule,
        reason: reason.into(),
    })
}

pub fn shadowed(rule: &str) -> bool {
    std::env::var("KF_GUARD_SHADOW_RULES")
        .is_ok_and(|list| list.split(',').any(|r| r.trim() == rule))
}

fn space_pipes(command: &str) -> String {
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::with_capacity(command.len() + 8);
    let mut heredocs: Vec<String> = Vec::new();
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' && i + 1 < chars.len() {
                    out.push(c);
                    i += 1;
                    out.push(chars[i]);
                    i += 1;
                    continue;
                }
                out.push(c);
            }
            None => match c {
                '\\' if i + 1 < chars.len() => {
                    out.push(c);
                    i += 1;
                    out.push(chars[i]);
                }
                '\'' | '"' => {
                    quote = Some(c);
                    out.push(c);
                }
                '#' if i == 0 || chars[i - 1].is_whitespace() => {
                    while i < chars.len() && chars[i] != '\n' {
                        i += 1;
                    }
                    continue;
                }
                '<' if chars.get(i + 1) == Some(&'<') && chars.get(i + 2) == Some(&'<') => {
                    out.push_str("<<<");
                    i += 3;
                    continue;
                }
                '<' => match heredoc_tag(&chars, i) {
                    Some((tag, next)) => {
                        heredocs.push(tag);
                        out.push_str(" <<< ");
                        i = next;
                        continue;
                    }
                    None => out.push(c),
                },
                '\n' => {
                    out.push_str(" ; ");
                    i = skip_heredocs(&chars, i + 1, &mut heredocs);
                    continue;
                }
                '|' => {
                    if chars.get(i + 1) == Some(&'|') {
                        out.push_str(" || ");
                        i += 2;
                        continue;
                    }
                    out.push_str(" | ");
                    if chars.get(i + 1) == Some(&'&') {
                        i += 1;
                    }
                }
                _ => out.push(c),
            },
        }
        i += 1;
    }
    out
}

fn base_name(token: &str) -> &str {
    token
        .trim_start_matches('(')
        .rsplit('/')
        .next()
        .unwrap_or("")
}

fn is_assignment(token: &str) -> bool {
    token.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn strip_prefixes(mut s: &[String]) -> &[String] {
    loop {
        let Some(first) = s.first() else { return s };
        if PREFIXES.contains(&first.trim_start_matches('(')) || is_assignment(first) {
            s = &s[1..];
        } else if base_name(first) == "timeout" {
            let skip = s[1..]
                .iter()
                .position(|a| !a.starts_with('-'))
                .map_or(s.len(), |p| p + 2);
            s = &s[skip.min(s.len())..];
        } else {
            return s;
        }
    }
}

fn git_hit(s: &[String]) -> Option<CommandHit> {
    let at =
        (1..s.len()).find(|&i| !s[i].starts_with('-') && s[i - 1] != "-C" && s[i - 1] != "-c")?;
    let rest = &s[at + 1..];
    match s[at].as_str() {
        "stash" if !matches!(rest.first().map(String::as_str), Some("list" | "show")) => hit(
            "git-stash",
            "git stash esconde trabalho: faz um commit WIP numa worktree (`kf sb-worktree ensure <slug>`)",
        ),
        "reset" if rest.iter().any(|a| a == "--hard") => hit(
            "git-reset-hard",
            "git reset --hard apaga alterações: usa `git reset --keep <ref>` ou um commit WIP antes",
        ),
        _ => None,
    }
}

fn gh_hit(s: &[String]) -> Option<CommandHit> {
    let watches = s.len() > 2
        && s[1] == "pr"
        && s[2] == "checks"
        && s.iter().any(|a| a == "--watch" || a == "--watch=true");
    if !watches {
        return None;
    }
    hit(
        "pr-watch",
        "gh pr checks --watch gasta contexto: usa `kf ci-watch <pr>`",
    )
}

fn resolve(dir: &str, target: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    match target.strip_prefix("~/") {
        Some(rest) => Path::new(&home).join(rest),
        None => Path::new(dir).join(target),
    }
}

fn config_root(dir: &str) -> Option<&Path> {
    Path::new(dir)
        .ancestors()
        .find(|a| a.join(kf_config::CONFIG_NAME).is_file() || a.join(".git").exists())
}

pub fn newest_backup_mtime(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return (meta.len() > 0).then(|| meta.modified().ok()).flatten();
    }
    std::fs::read_dir(path)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
        .filter_map(|e| newest_backup_mtime(&e.path()))
        .max()
}

fn destructive_sql(args: &[String], dir: &str) -> bool {
    let file = args.iter().enumerate().find_map(|(i, a)| {
        if a == "-f" || a == "--file" {
            args.get(i + 1).cloned()
        } else {
            a.strip_prefix("--file=").map(String::from)
        }
    });
    let Some(file) = file.filter(|f| !e_segredo(f)) else {
        return false;
    };
    let Ok(sql) = std::fs::read_to_string(resolve(dir, &file)) else {
        return false;
    };
    sql.split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("alter") || w.eq_ignore_ascii_case("drop"))
}

fn is_migration(s: &[String], dir: &str, extra: &[String]) -> bool {
    let line = s.join(" ");
    if extra
        .iter()
        .any(|c| !c.is_empty() && line.starts_with(c.as_str()))
    {
        return true;
    }
    let s: Vec<String> = s
        .iter()
        .skip_while(|a| RUNNERS.contains(&base_name(a)))
        .cloned()
        .collect();
    let words: Vec<&str> = s
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let has = |flag: &str| s.iter().any(|a| a == flag);
    if has("--help") || has("--dry-run") {
        return false;
    }
    match words.first().map(|w| base_name(w)) {
        Some("supabase") => words.get(1..3) == Some(&["db", "push"][..]) && !has("--local"),
        Some("prisma") => {
            words.get(1) == Some(&"migrate")
                && matches!(
                    words.get(2),
                    Some(&("deploy" | "dev" | "reset" | "resolve"))
                )
        }
        Some("sqlx") => words.get(1..3) == Some(&["migrate", "run"][..]),
        Some("diesel") => words.get(1..3) == Some(&["migration", "run"][..]),
        Some("psql") => destructive_sql(&s, dir),
        _ => false,
    }
}

fn migration_hit(s: &[String], dir: &str) -> Option<CommandHit> {
    let root = config_root(dir);
    let config = root.map(kf_config::ler).unwrap_or_default();
    let section = config.get("migrationBackup");
    let text = |key: &str| {
        section
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
    };
    let extra: Vec<String> = section
        .and_then(|v| v.get("commands"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    if !is_migration(s, dir, &extra) {
        return None;
    }
    let (Some(root), Some(path)) = (root, text("path")) else {
        return hit(
            "migration-no-backup",
            "migration sem backup verificável: define `migrationBackup` {path, command} no kaizen.config.json do repo",
        );
    };
    let hours = section
        .and_then(|v| v.get("maxAgeHours"))
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_MAX_AGE_HOURS);
    let limit = Duration::from_secs(hours.saturating_mul(3600));
    let fresh = newest_backup_mtime(&resolve(&root.to_string_lossy(), path))
        .is_some_and(|m| m.elapsed().map_or(true, |age| age <= limit));
    if fresh {
        return None;
    }
    let command = text("command").unwrap_or("o backup do repo");
    hit(
        "migration-no-backup",
        format!("migration sem backup com menos de {hours} h: corre primeiro `{command}`"),
    )
}

fn in_vault(path: &Path) -> bool {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real.ancestors()
        .any(|a| a.join("knowledge").is_dir() && a.join("AGENTS.md").is_file())
}

fn is_redirect(arg: &str) -> bool {
    arg.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&')
        .starts_with(['<', '>'])
}

fn path_args<'a>(name: &str, args: &'a [String]) -> Vec<&'a String> {
    if name == "find" {
        return args
            .iter()
            .skip_while(|a| matches!(a.as_str(), "-H" | "-L" | "-P"))
            .take_while(|a| !a.starts_with(['-', '!', '(', '\\']))
            .collect();
    }
    let explicit = args
        .iter()
        .any(|a| a.starts_with("-e") || a.starts_with("-f") || a.starts_with("--regexp"));
    let mut pattern_pending = !explicit;
    let mut value_next = false;
    let mut paths = Vec::new();
    for arg in args {
        if std::mem::take(&mut value_next) {
            continue;
        }
        if GREP_VALUE_FLAGS.contains(&arg.as_str()) {
            value_next = true;
        } else if is_redirect(arg)
            || (!arg.starts_with('-') && !std::mem::take(&mut pattern_pending))
        {
            paths.push(arg);
        }
    }
    paths
}

fn search_targets(
    name: &str,
    args: &[String],
    dir: &str,
    vars: &HashMap<String, String>,
) -> Option<Vec<PathBuf>> {
    if args.iter().any(|a| a.starts_with('<')) {
        return None;
    }
    let mut found = Vec::new();
    let mut skip = false;
    for arg in path_args(name, args) {
        if std::mem::take(&mut skip) {
            continue;
        }
        if is_redirect(arg) {
            skip = arg.ends_with('>');
            continue;
        }
        let expanded = push_guard::expand_vars(arg, vars);
        if expanded.contains('$') {
            return None;
        }
        let fixed = match expanded.find(['*', '?', '[']) {
            Some(at) => match expanded[..at].rfind('/') {
                Some(slash) => &expanded[..=slash],
                None => continue,
            },
            None => expanded.as_str(),
        };
        let path = resolve(dir, fixed);
        let absolute = fixed.starts_with('/') || fixed.starts_with("~/");
        if !fixed.is_empty() && (absolute || path.exists()) {
            found.push(path);
        }
    }
    Some(found)
}

fn search_hit(s: &[String], dir: &str, vars: &HashMap<String, String>) -> Option<CommandHit> {
    let name = base_name(&s[0]);
    if !matches!(name, "find" | "grep" | "egrep" | "fgrep") {
        return None;
    }
    let mut targets = search_targets(name, &s[1..], dir, vars)?;
    if targets.is_empty() {
        targets.push(PathBuf::from(dir));
    }
    if !targets.iter().any(|t| in_vault(t)) {
        return None;
    }
    hit(
        "vault-search",
        "no vault não se usa find/grep: usa `rg` (conteúdo) ou `fd` (nomes)",
    )
}

fn is_gate(s: &[String]) -> bool {
    let s: Vec<&str> = s
        .iter()
        .map(|a| base_name(a))
        .skip_while(|a| RUNNERS.contains(a))
        .filter(|a| !a.starts_with(['-', '+']))
        .collect();
    let second = s.get(1).copied().unwrap_or("");
    let third = s.get(2).copied().unwrap_or("");
    let script = |name: &str| {
        ["test", "lint", "typecheck", "check", "e2e"]
            .iter()
            .any(|gate| name == *gate || name.starts_with(&format!("{gate}:")))
    };
    match s.first().copied().unwrap_or("") {
        "pytest" | "tsc" | "eslint" | "vitest" | "jest" => true,
        "cargo" => matches!(second, "test" | "nextest" | "clippy" | "check"),
        "npm" | "pnpm" | "yarn" => script(second) || (second == "run" && script(third)),
        "playwright" => second == "test",
        "python" | "python3" => second == "pytest",
        "kf" => matches!(second, "gate" | "sp-gates" | "test"),
        "gh" => (second == "pr" && third == "checks") || (second == "run" && third == "watch"),
        _ => false,
    }
}

pub fn evaluate(command: &str, cwd: &str) -> Vec<CommandHit> {
    let mut dir = Some(cwd.to_string());
    let mut vars: HashMap<String, String> = std::env::var("HOME")
        .map(|home| ("HOME".to_string(), home))
        .into_iter()
        .collect();
    let mut piped = false;
    let mut hits = Vec::new();
    let mut gate_upstream = false;
    let keeps_status = command.contains("pipefail") || command.contains("PIPESTATUS");
    for (segment, separator) in segmentos_sep(&space_pipes(command)) {
        let after_pipe = std::mem::replace(&mut piped, separator == "|");
        let s = strip_prefixes(&segment);
        let gate_feeds = after_pipe && gate_upstream;
        gate_upstream = gate_feeds || is_gate(s) || is_gate(&segment);
        if gate_feeds
            && !keeps_status
            && matches!(s.first().map(|w| base_name(w)), Some("tail" | "head"))
        {
            hits.extend(hit(
                "piped-gate",
                "gate cortado por tail/head esconde o rc: começa o comando com `set -o pipefail;` ou redireciona para um ficheiro",
            ));
        }
        if s.is_empty() {
            push_guard::record_assignments(&segment, &mut vars);
            continue;
        }
        if push_guard::is_cd(s) {
            let current = dir.as_deref().unwrap_or("");
            dir = push_guard::cd_dir(s, current, cwd, &vars);
            continue;
        }
        let here = dir.as_deref().unwrap_or("");
        let found = match base_name(&s[0]) {
            "git" => git_hit(s),
            "gh" => gh_hit(s),
            "find" | "grep" | "egrep" | "fgrep" if !after_pipe && !here.is_empty() => {
                search_hit(s, here, &vars)
            }
            _ => migration_hit(s, here),
        };
        hits.extend(found);
    }
    hits
}
