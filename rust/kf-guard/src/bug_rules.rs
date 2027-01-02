use crate::push_guard::git_out;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const USAGE: &str =
    "kf rule prove <commit> [--rule lint:ID|ast-grep:ID|test:PATH] [--rules-at REF] [--repo DIR]";
const HINT: &str = "write `Rule: <lint:ID|ast-grep:ID|test:PATH>` or `Rule: none (<reason>)`";
const NO_AST_GREP: &str = "ast-grep did not run: install ast-grep and put it on PATH";

enum Failure {
    Rejected(String),
    Broken(String),
}

struct Config {
    dir: String,
    lint: Option<String>,
    test: Option<String>,
    test_build: Option<String>,
    files: Vec<String>,
    link: Vec<String>,
}

struct Proof<'a> {
    repo: &'a str,
    commit: &'a str,
    rules_at: &'a str,
    config: Config,
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, Failure> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kf-rule-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| broken(&e))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn broken(e: &dyn std::fmt::Display) -> Failure {
    Failure::Broken(e.to_string())
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

fn load_config(repo: &str, rev: &str) -> Result<Option<Config>, Failure> {
    let Some(text) = git_out(repo, &["show", &format!("{rev}:kaizen.config.json")]) else {
        return Ok(None);
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| broken(&e))?;
    let rules = &value["rules"];
    if !rules.is_object() {
        return Ok(None);
    }
    let text_of = |key: &str| rules[key].as_str().map(String::from);
    Ok(Some(Config {
        dir: text_of("dir").unwrap_or_else(|| ".kaizen/rules".into()),
        lint: text_of("lint"),
        test: text_of("test"),
        test_build: text_of("testBuild"),
        files: strings(rules, "config"),
        link: strings(rules, "link"),
    }))
}

fn git_ok(repo: &str, index: &Path, args: &[&str]) -> Result<(), Failure> {
    let out = kf_git::command_in(repo)
        .env("GIT_INDEX_FILE", index)
        .args(args)
        .output()
        .map_err(|e| broken(&e))?;
    if out.status.success() {
        return Ok(());
    }
    Err(broken(&String::from_utf8_lossy(&out.stderr).trim()))
}

impl Proof<'_> {
    fn tree(&self, scratch: &Path, name: &str, rev: &str) -> Result<PathBuf, Failure> {
        let tree = scratch.join(name);
        std::fs::create_dir_all(&tree).map_err(|e| broken(&e))?;
        let index = scratch.join(format!("{name}.index"));
        git_ok(self.repo, &index, &["read-tree", rev])?;
        let prefix = format!("--prefix={}/", tree.display());
        git_ok(self.repo, &index, &["checkout-index", "-a", &prefix])?;
        self.overlay(&tree, &index)?;
        for entry in &self.config.link {
            let source = Path::new(self.repo).join(entry);
            let target = tree.join(entry);
            if source.exists() && !target.exists() {
                link(&source, &target).map_err(|e| broken(&e))?;
            }
        }
        Ok(tree)
    }

    fn overlay(&self, tree: &Path, index: &Path) -> Result<(), Failure> {
        let mut wanted = self.config.files.clone();
        wanted.push(self.config.dir.clone());
        let mut args = vec!["ls-tree", "-r", "--name-only", self.rules_at, "--"];
        args.extend(wanted.iter().map(String::as_str));
        let listed = git_out(self.repo, &args)
            .ok_or_else(|| Failure::Broken(format!("unknown ref {}", self.rules_at)))?;
        if listed.is_empty() {
            return Ok(());
        }
        git_ok(self.repo, index, &["read-tree", self.rules_at])?;
        let prefix = format!("--prefix={}/", tree.display());
        let mut args = vec!["checkout-index", "-f", &prefix, "--"];
        args.extend(listed.lines());
        git_ok(self.repo, index, &args)
    }

    fn changed(&self) -> Result<(Vec<String>, Vec<String>), Failure> {
        let parent = format!("{}~1", self.commit);
        let names = |filter: &str| {
            git_out(
                self.repo,
                &[
                    "diff",
                    "--name-only",
                    "--no-renames",
                    filter,
                    &parent,
                    self.commit,
                ],
            )
            .map(|t| t.lines().map(String::from).collect::<Vec<_>>())
            .ok_or_else(|| Failure::Broken(format!("{} has no parent to compare", self.commit)))
        };
        Ok((names("--diff-filter=MD")?, names("--diff-filter=AM")?))
    }

    fn run(&self, rule: &str) -> Result<String, Failure> {
        let (kind, id) = rule
            .split_once(':')
            .ok_or_else(|| Failure::Broken(format!("bad rule `{rule}`: {HINT}")))?;
        let (old, new) = self.changed()?;
        let scratch = Scratch::new()?;
        let before = self.tree(&scratch.0, "before", &format!("{}~1", self.commit))?;
        let after = self.tree(&scratch.0, "after", self.commit)?;
        let (failed, still) = match kind {
            "ast-grep" => (
                self.ast_grep(&before, &old, id)?,
                self.ast_grep(&after, &new, id)?,
            ),
            "lint" => (self.lint(&before, &old, id)?, self.lint(&after, &new, id)?),
            "test" => self.test(&before, &after, id)?,
            _ => return Err(Failure::Broken(format!("unknown rule kind `{kind}`"))),
        };
        verdict(rule, failed, still)
    }

    fn ast_grep(&self, tree: &Path, files: &[String], id: &str) -> Result<usize, Failure> {
        let rule = tree.join(&self.config.dir).join(format!("{id}.yml"));
        if !rule.is_file() {
            return Err(Failure::Broken(format!(
                "no rule file {}/{id}.yml at {}",
                self.config.dir, self.rules_at
            )));
        }
        let present = existing(tree, files);
        let mut command = Command::new("ast-grep");
        command.current_dir(tree).arg("scan").arg("-r").arg(&rule);
        if present.is_empty() {
            command.arg("--help");
        } else {
            command.arg("--json=stream").args(&present);
        }
        let out = command
            .output()
            .map_err(|_| Failure::Broken(NO_AST_GREP.into()))?;
        if present.is_empty() {
            return Ok(0);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let hits = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["ruleId"] == id)
            .count();
        if hits == 0 && !out.status.success() {
            return Err(broken(&String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(hits)
    }

    fn lint(&self, tree: &Path, files: &[String], id: &str) -> Result<usize, Failure> {
        let template = self
            .config
            .lint
            .as_deref()
            .ok_or_else(|| Failure::Broken("`rules.lint` is not configured".into()))?;
        let present = existing(tree, files);
        if present.is_empty() {
            return Ok(0);
        }
        let quoted: Vec<String> = present.iter().map(|f| quote(f)).collect();
        let out = shell(tree, &template.replace("{files}", &quoted.join(" ")))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let documents: Vec<Value> = match serde_json::from_str(&text) {
            Ok(value) => vec![value],
            Err(_) => text
                .lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect(),
        };
        let hits: usize = documents.iter().map(|d| count(d, id)).sum();
        let clean = matches!(out.status.code(), Some(0 | 1));
        if documents.iter().any(fatal) || (hits == 0 && (documents.is_empty() || !clean)) {
            return Err(Failure::Broken(format!(
                "lint command did not run cleanly: {}{}",
                text.trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(hits)
    }

    fn test(&self, before: &Path, after: &Path, path: &str) -> Result<(usize, usize), Failure> {
        let template = self
            .config
            .test
            .as_deref()
            .ok_or_else(|| Failure::Broken("`rules.test` is not configured".into()))?;
        let source = after.join(path);
        if !source.is_file() {
            return Err(Failure::Broken(format!("no test file {path}")));
        }
        let target = before.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| broken(&e))?;
        }
        std::fs::copy(&source, &target).map_err(|e| broken(&e))?;
        let command = template.replace("{test}", &quote(path));
        if let Some(build) = &self.config.test_build {
            let build = build.replace("{test}", &quote(path));
            for tree in [before, after] {
                if !shell(tree, &build)?.status.success() {
                    return Err(Failure::Broken(format!(
                        "the test does not build, so it proves nothing: `{build}`"
                    )));
                }
            }
        }
        let failed = |tree: &Path| match shell(tree, &command)?.status.code() {
            Some(0) => Ok(0),
            Some(126 | 127) | None => Err(Failure::Broken(format!("`{command}` did not run"))),
            Some(_) => Ok(1),
        };
        Ok((failed(before)?, failed(after)?))
    }
}

fn verdict(rule: &str, failed: usize, still: usize) -> Result<String, Failure> {
    if failed == 0 {
        return Err(Failure::Rejected(format!(
            "rejected {rule}: it does not fail on the code before the fix"
        )));
    }
    if still > 0 {
        return Err(Failure::Rejected(format!(
            "rejected {rule}: it still fails on the fixed code ({still})"
        )));
    }
    Ok(format!("proven {rule}: {failed} before, 0 after"))
}

#[cfg(unix)]
fn link(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
fn link(source: &Path, target: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(source, target)
}

fn existing(tree: &Path, files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| tree.join(f).is_file())
        .cloned()
        .collect()
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn shell(dir: &Path, command: &str) -> Result<std::process::Output, Failure> {
    Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .output()
        .map_err(|e| broken(&e))
}

fn count(value: &Value, id: &str) -> usize {
    match value {
        Value::Array(items) => items.iter().map(|v| count(v, id)).sum(),
        Value::Object(map) => {
            let own = map.get("ruleId").is_some_and(|v| v == id)
                || map.get("code").is_some_and(|v| v == id);
            usize::from(own) + map.values().map(|v| count(v, id)).sum::<usize>()
        }
        _ => 0,
    }
}

fn fatal(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(fatal),
        Value::Object(map) => {
            map.get("fatal").is_some_and(|v| v == true) || map.values().any(fatal)
        }
        _ => false,
    }
}

fn rule_lines(message: &str) -> Vec<&str> {
    message
        .lines()
        .filter_map(|l| l.strip_prefix("Rule:"))
        .map(str::trim)
        .collect()
}

fn waived(rule: &str) -> bool {
    rule.strip_prefix("none")
        .map(str::trim)
        .and_then(|r| r.strip_prefix('('))
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|r| !r.trim().is_empty())
}

fn is_fix(subject: &str) -> bool {
    subject
        .strip_prefix("fix")
        .is_some_and(|rest| rest.starts_with([':', '(', '!']))
}

fn check_commit(repo: &str, commit: &str) -> Result<(), Failure> {
    let message = git_out(repo, &["log", "-1", "--format=%B", commit]).unwrap_or_default();
    let subject = message.lines().next().unwrap_or_default();
    if !is_fix(subject) {
        return Ok(());
    }
    let rules = rule_lines(&message);
    if rules.is_empty() {
        return Err(Failure::Rejected(format!(
            "`{subject}` has no Rule line; {HINT}"
        )));
    }
    for rule in rules {
        if waived(rule) {
            continue;
        }
        if rule.starts_with("none") {
            return Err(Failure::Rejected(format!(
                "`{subject}` waives without a reason; {HINT}"
            )));
        }
        prove(repo, commit, Some(rule), Some("HEAD"))?;
    }
    Ok(())
}

fn require_ast_grep(repo: &str, dir: &str) -> Result<(), Failure> {
    let listed =
        git_out(repo, &["ls-tree", "-r", "--name-only", "HEAD", "--", dir]).unwrap_or_default();
    if !listed.lines().any(|f| f.ends_with(".yml")) {
        return Ok(());
    }
    let ran = Command::new("ast-grep")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if ran {
        Ok(())
    } else {
        Err(Failure::Broken(NO_AST_GREP.into()))
    }
}

fn require_tracked(repo: &str, dir: &str) -> Result<(), Failure> {
    let listed = git_out(repo, &["ls-tree", "-r", "--name-only", "HEAD", "--", dir]);
    if listed.is_some_and(|files| !files.is_empty()) {
        return Ok(());
    }
    Err(Failure::Rejected(format!(
        "rules dir {dir} is not tracked by git: commit a .gitkeep and check .gitignore"
    )))
}

fn check(repo: &str, base: &str) -> Result<(), Failure> {
    let Some(config) = load_config(repo, "HEAD")? else {
        return Ok(());
    };
    require_tracked(repo, &config.dir)?;
    require_ast_grep(repo, &config.dir)?;
    let range = format!("{base}..HEAD");
    let commits = git_out(repo, &["rev-list", "--no-merges", &range])
        .ok_or_else(|| Failure::Broken(format!("cannot list {range}")))?;
    commits
        .lines()
        .try_for_each(|commit| check_commit(repo, commit))
}

pub(crate) fn check_range(repo: &str, base: &str) -> Result<(), String> {
    check(repo, base).map_err(|failure| match failure {
        Failure::Rejected(text) | Failure::Broken(text) => text,
    })
}

fn prove(
    repo: &str,
    commit: &str,
    rule: Option<&str>,
    rules_at: Option<&str>,
) -> Result<String, Failure> {
    let rules_at = rules_at.unwrap_or(commit);
    let config = load_config(repo, rules_at)?.ok_or_else(|| {
        Failure::Broken(format!(
            "no `rules` key in kaizen.config.json at {rules_at}"
        ))
    })?;
    let proof = Proof {
        repo,
        commit,
        rules_at,
        config,
    };
    if let Some(rule) = rule {
        return proof.run(rule);
    }
    let message = git_out(repo, &["log", "-1", "--format=%B", commit]).unwrap_or_default();
    let lines: Vec<&str> = rule_lines(&message)
        .into_iter()
        .filter(|r| !r.starts_with("none"))
        .collect();
    if lines.is_empty() {
        return Err(Failure::Rejected(format!("{commit} names no rule; {HINT}")));
    }
    let proven: Result<Vec<String>, Failure> = lines.into_iter().map(|r| proof.run(r)).collect();
    Ok(proven?.join("\n"))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let usage = || (String::new(), format!("usage: {USAGE}\n"), 2);
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return (format!("usage: {USAGE}\n"), String::new(), 0);
    }
    let mut rest = args.iter();
    let (Some("prove"), Some(commit)) = (rest.next().map(String::as_str), rest.next()) else {
        return usage();
    };
    let (mut rule, mut rules_at, mut repo) = (None, None, ".");
    while let Some(flag) = rest.next() {
        let Some(value) = rest.next() else {
            return usage();
        };
        match flag.as_str() {
            "--rule" => rule = Some(value.as_str()),
            "--rules-at" => rules_at = Some(value.as_str()),
            "--repo" => repo = value,
            _ => return usage(),
        }
    }
    let Some(top) = git_out(repo, &["rev-parse", "--show-toplevel"]) else {
        return (
            String::new(),
            format!("rule: {repo} is not a git repo\n"),
            2,
        );
    };
    match prove(&top, commit, rule, rules_at) {
        Ok(text) => (format!("{text}\n"), String::new(), 0),
        Err(Failure::Rejected(text)) => (String::new(), format!("rule: {text}\n"), 1),
        Err(Failure::Broken(text)) => (String::new(), format!("rule: {text}\n"), 2),
    }
}
