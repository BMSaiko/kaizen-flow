use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;

pub struct Cmd {
    pub toks: Vec<String>,
    pub literal: HashSet<usize>,
}

pub struct Program {
    pub name: String,
    pub off: usize,
}

#[derive(Default)]
struct Lexer {
    chars: Vec<char>,
    cmds: Vec<Cmd>,
    toks: Vec<String>,
    literal: HashSet<usize>,
    cur: String,
    has: bool,
    single_quoted_var: bool,
    heredocs: Vec<String>,
}

impl Lexer {
    fn end_token(&mut self) {
        if self.has {
            if self.single_quoted_var {
                self.literal.insert(self.toks.len());
            }
            self.toks.push(std::mem::take(&mut self.cur));
        }
        self.cur.clear();
        self.has = false;
        self.single_quoted_var = false;
    }

    fn end_command(&mut self) {
        self.end_token();
        if !self.toks.is_empty() {
            self.cmds.push(Cmd {
                toks: std::mem::take(&mut self.toks),
                literal: std::mem::take(&mut self.literal),
            });
        }
        self.toks.clear();
        self.literal.clear();
    }

    fn single_quoted(&mut self, start: usize) -> usize {
        let n = self.chars.len();
        let end = (start + 1..n).find(|&j| self.chars[j] == '\'').unwrap_or(n);
        let lit: String = self.chars[start + 1..end.min(n)].iter().collect();
        if lit.contains('$') {
            self.single_quoted_var = true;
        }
        self.cur.push_str(&lit);
        self.has = true;
        end + 1
    }

    fn double_quoted(&mut self, start: usize) -> usize {
        let n = self.chars.len();
        let mut j = start + 1;
        while j < n && self.chars[j] != '"' {
            if self.chars[j] == '\\' && j + 1 < n && "\"\\$`".contains(self.chars[j + 1]) {
                j += 1;
            }
            self.cur.push(self.chars[j]);
            j += 1;
        }
        self.has = true;
        j + 1
    }

    fn heredoc_word(&mut self, start: usize) -> usize {
        let c = &self.chars;
        let mut j = start + 2;
        if c.get(j) == Some(&'-') {
            j += 1;
        }
        while matches!(c.get(j), Some(' ') | Some('\t')) {
            j += 1;
        }
        let quote = c.get(j).copied().filter(|q| matches!(q, '\'' | '"'));
        if quote.is_some() {
            j += 1;
        }
        let mut word = String::new();
        while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') {
            word.push(c[j]);
            j += 1;
        }
        if quote.is_some() && c.get(j).copied() == quote {
            j += 1;
        }
        if !word.is_empty() {
            self.heredocs.push(word);
        }
        j
    }

    fn skip_heredoc_bodies(&mut self, mut i: usize) -> usize {
        let n = self.chars.len();
        for word in std::mem::take(&mut self.heredocs) {
            while i < n {
                let e = (i..n).find(|&j| self.chars[j] == '\n');
                let line: String = self.chars[i..e.unwrap_or(n)].iter().collect();
                i = e.map_or(n, |e| e + 1);
                if line.trim() == word {
                    break;
                }
            }
        }
        i
    }

    fn step(&mut self, i: usize) -> usize {
        let ch = self.chars[i];
        let next = self.chars.get(i + 1).copied();
        match ch {
            '\'' => self.single_quoted(i),
            '"' => self.double_quoted(i),
            '\\' if next == Some('\n') => i + 2,
            '<' if next == Some('<') && self.chars.get(i + 2) != Some(&'<') => self.heredoc_word(i),
            '\n' => {
                self.end_command();
                self.skip_heredoc_bodies(i + 1)
            }
            '$' if next == Some('(') => {
                self.end_command();
                i + 2
            }
            ';' | '|' | '&' | '(' | ')' | '`' => {
                self.end_command();
                i + 1
            }
            ' ' | '\t' | '\r' => {
                self.end_token();
                i + 1
            }
            _ => {
                self.cur.push(ch);
                self.has = true;
                i + 1
            }
        }
    }
}

pub fn tokenize(cmd: &str) -> Vec<Cmd> {
    let mut lexer = Lexer {
        chars: cmd.chars().collect(),
        ..Lexer::default()
    };
    let mut i = 0;
    while i < lexer.chars.len() {
        i = lexer.step(i);
    }
    lexer.end_command();
    lexer.cmds
}

const WRAPPERS: [&str; 10] = [
    "sudo", "time", "command", "env", "nohup", "exec", "xargs", "nice", "builtin", "!",
];

fn assign_re() -> &'static Regex {
    kf_core::rx!(r"(?s)^([A-Za-z_][A-Za-z0-9_]*)=(.*)$")
}

fn var_re() -> &'static Regex {
    kf_core::rx!(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))")
}

pub fn program(toks: &[String]) -> Option<Program> {
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if assign_re().is_match(t) {
            i += 1;
            continue;
        }
        if WRAPPERS.contains(&t.to_lowercase().as_str()) {
            i += 1;
            while i < toks.len() && toks[i].starts_with('-') {
                i += 1;
            }
            continue;
        }
        break;
    }
    if i >= toks.len() {
        return None;
    }
    let raw = toks[i].replace('\\', "/");
    let base = raw.rsplit('/').next().unwrap_or("");
    let lower = base.to_lowercase();
    let name = lower.strip_suffix(".exe").unwrap_or(&lower).to_string();
    Some(Program { name, off: i + 1 })
}

fn win_drive(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        format!("{}:/{}", (b[1] as char).to_ascii_uppercase(), &p[3..])
    } else {
        p.to_string()
    }
}

fn norm_base(p: &str) -> String {
    let s = win_drive(&p.replace('\\', "/"));
    s.trim_end_matches('/').to_string()
}

fn expand_home(p: &str) -> String {
    let rest = ["~", "$HOME", "${HOME}"]
        .iter()
        .find_map(|prefix| p.strip_prefix(prefix))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    match rest {
        Some(rest) if !home().is_empty() => format!("{}{rest}", home()),
        _ => p.to_string(),
    }
}

fn resolve(base: &str, p: &str) -> String {
    let joined = if p.starts_with('/') || (p.len() > 1 && p.as_bytes()[1] == b':') {
        p.to_string()
    } else {
        super::juntar(base, p)
    };
    super::normpath(&joined)
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn git_without_locks(dir: &str, args: &[&str]) -> Option<String> {
    let out = kf_git::command_in(dir)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

const GUARDED: [&str; 6] = ["commit", "push", "add", "checkout", "switch", "merge"];

struct GitHit {
    sub: String,
    dir: String,
    args: Vec<String>,
}

fn find_guarded(command: &str, cwd: &str) -> Vec<GitHit> {
    let mut hits = Vec::new();
    let mut base = cwd.to_string();
    for cmd in tokenize(command) {
        let Some(p) = program(&cmd.toks) else {
            continue;
        };
        let rest = &cmd.toks[p.off..];
        if p.name == "cd" || p.name == "set-location" {
            if let Some(t) = rest.iter().find(|t| !t.starts_with('-')) {
                base = resolve(&base, &expand_home(&win_drive(t)));
            }
            continue;
        }
        if p.name != "git" {
            continue;
        }
        let mut dir = base.clone();
        let mut i = 0;
        while i < rest.len() && rest[i].starts_with('-') {
            if rest[i] == "-C" && i + 1 < rest.len() {
                dir = resolve(&dir, &expand_home(&win_drive(&rest[i + 1])));
                i += 2;
            } else if rest[i] == "-c" && i + 1 < rest.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        let Some(sub) = rest.get(i) else { continue };
        if !GUARDED.contains(&sub.as_str()) {
            continue;
        }
        let args: Vec<&String> = rest[i + 1..]
            .iter()
            .filter(|t| !t.starts_with('-'))
            .collect();
        if (sub == "checkout" || sub == "switch")
            && args.first().map(|s| s.as_str()) == Some("master")
            && new_branch(&rest[i + 1..]).is_none()
        {
            continue;
        }
        hits.push(GitHit {
            sub: sub.clone(),
            dir,
            args: rest[i + 1..].to_vec(),
        });
    }
    hits
}

const LEAVE_FLAGS: [&str; 9] = [
    "-b",
    "-B",
    "-c",
    "-C",
    "-d",
    "--create",
    "--force-create",
    "--orphan",
    "--detach",
];

fn leaves_branch(hit: &GitHit) -> bool {
    if !matches!(hit.sub.as_str(), "checkout" | "switch") {
        return false;
    }
    if hit
        .args
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| LEAVE_FLAGS.contains(&a.as_str()))
        || new_branch(&hit.args).is_some()
    {
        return true;
    }
    if hit.args.iter().any(|a| a == "--") {
        return false;
    }
    let targets: Vec<&str> = hit
        .args
        .iter()
        .map(String::as_str)
        .filter(|a| *a == "-" || !a.starts_with('-'))
        .collect();
    let [target] = targets[..] else {
        return false;
    };
    if hit.sub == "switch" || target == "-" {
        return true;
    }
    if target == "HEAD" {
        return false;
    }
    [
        format!("{target}^{{commit}}"),
        format!("refs/remotes/origin/{target}"),
    ]
    .iter()
    .any(|r| git_without_locks(&hit.dir, &["rev-parse", "--verify", "--quiet", r]).is_some())
}

fn norm_sys(p: &str) -> String {
    norm_base(p)
}

fn project_root() -> String {
    kf_core::session::project_dir().unwrap_or_else(|| {
        std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn parent_of(p: &str) -> String {
    match p.rfind('/') {
        Some(0) => "/".into(),
        Some(i) => p[..i].to_string(),
        None => ".".into(),
    }
}

pub fn check_branch(command: &str, cwd: &str) -> Option<String> {
    find_guarded(command, cwd).iter().find_map(check_hit)
}

fn check_hit(hit: &GitHit) -> Option<String> {
    let root_dir = project_root();
    let root = norm_sys(&root_dir);
    let top = git_without_locks(&hit.dir, &["rev-parse", "--show-toplevel"])?;
    let common = git_without_locks(
        &hit.dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let root_common = git_without_locks(
        &root_dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let main_root = root_common
        .as_ref()
        .map_or(root.clone(), |rc| norm_sys(&parent_of(&norm_sys(rc))));
    let same_vault = match (&common, &root_common) {
        (Some(a), Some(b)) => norm_sys(a) == norm_sys(b),
        _ => false,
    };
    let top_n = norm_sys(&top);
    if !(top_n == root || top_n == main_root || same_vault) {
        return None;
    }
    let mut branch = git_without_locks(&hit.dir, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if branch == "HEAD" {
        for d in ["rebase-merge", "rebase-apply"] {
            let path = format!("{d}/head-name");
            let Some(f) = git_without_locks(
                &hit.dir,
                &["rev-parse", "--path-format=absolute", "--git-path", &path],
            ) else {
                continue;
            };
            if let Ok(s) = std::fs::read_to_string(&f) {
                branch = s.trim().trim_start_matches("refs/heads/").to_string();
                break;
            }
        }
    }
    let agent_worktree = branch.starts_with("agent/") && top_n != main_root;
    if branch != "master" && !agent_worktree {
        return Some(refusal(
            format!(
                "KF: \"git {}\" bloqueado — o vault está na branch \"{}\", não em master. Corre primeiro: git checkout master",
                hit.sub, branch
            ),
            format!("git -C \"{top}\" checkout master"),
        ));
    }
    if branch == "master" && top_n == main_root && leaves_branch(hit) {
        let target = new_branch(&hit.args)
            .or_else(|| hit.args.iter().rfind(|a| !a.starts_with('-')).cloned());
        let slug = target.map_or("<slug>".to_string(), |t| branch_slug(&t));
        return Some(refusal(
            format!(
                "KF: \"git {}\" bloqueado — o checkout principal do vault fica em master.",
                hit.sub
            ),
            format!("kf sb-worktree ensure {slug} --repo \"{top}\""),
        ));
    }
    None
}

fn glob_re(g: &str) -> Option<Regex> {
    let c: Vec<char> = g.chars().collect();
    let mut s = String::from("^");
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '*' => {
                if c.get(i + 1) == Some(&'*') {
                    s.push_str(".*");
                    i += 1;
                    if c.get(i + 1) == Some(&'/') {
                        i += 1;
                    }
                } else {
                    s.push_str("[^/]*");
                }
            }
            '?' => s.push_str("[^/]"),
            ch => s.push_str(&regex::escape(&ch.to_string())),
        }
        i += 1;
    }
    s.push('$');
    Regex::new(&s).ok()
}

struct Exceptions(Vec<Regex>);

impl Exceptions {
    fn load(project_dir: &str) -> Self {
        let file = Path::new(project_dir)
            .join(".claude")
            .join("worktree-excecoes.json");
        let list: Vec<String> = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Exceptions(
            list.iter()
                .filter_map(|g| glob_re(&g.to_lowercase()))
                .collect(),
        )
    }

    fn hit(&self, rel: &str) -> bool {
        let l = rel.to_lowercase();
        let slash = format!("{l}/");
        self.0.iter().any(|r| r.is_match(&l) || r.is_match(&slash))
    }
}

fn create_only(rel: &str) -> bool {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| glob_re("knowledge/projects/*/*/sp/todo/*.md"))
        .as_ref()
        .is_some_and(|r| r.is_match(&rel.to_lowercase()))
}

fn norm_lower(p: &str) -> String {
    norm_base(p).to_lowercase()
}

fn root_of(dir: &str) -> Option<String> {
    let common = git_without_locks(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Some(parent_of(&common))
}

struct Managed {
    main: String,
    top: String,
}

struct Ctx {
    vault: String,
    code_roots: Vec<String>,
    exc: Exceptions,
}

impl Ctx {
    fn new() -> Self {
        let project = project_root();
        let vault = root_of(&project).unwrap_or_else(|| project.clone());
        let roots = std::env::var("WORKTREE_GUARD_ROOTS")
            .unwrap_or_else(|_| format!("{}/Documents/code", home()));
        Ctx {
            vault,
            code_roots: roots
                .split(';')
                .filter(|s| !s.is_empty())
                .map(norm_lower)
                .collect(),
            exc: Exceptions::load(&project),
        }
    }

    fn main_checkout(&self, dir: &str) -> Option<Managed> {
        let mut d = PathBuf::from(resolve(
            &std::env::current_dir().ok()?.to_string_lossy(),
            dir,
        ));
        while !d.exists() {
            let up = d.parent()?.to_path_buf();
            if up == d {
                return None;
            }
            d = up;
        }
        let ds = d.to_string_lossy().into_owned();
        let top = git_without_locks(&ds, &["rev-parse", "--show-toplevel"])?;
        let main = root_of(&ds)?;
        if norm_lower(&top) != norm_lower(&main) {
            return None;
        }
        let mn = norm_lower(&main);
        if git_without_locks(&ds, &["rev-list", "-n1", "--all"]).is_some_and(|c| c.is_empty()) {
            return None;
        }
        let managed = mn == norm_lower(&self.vault)
            || self
                .code_roots
                .iter()
                .any(|r| mn.starts_with(&format!("{r}/")));
        managed.then_some(Managed { main, top })
    }
}

fn expand(tok: &str, vars: &HashMap<String, Option<String>>, literal: bool) -> Option<String> {
    if !tok.contains('$') {
        return Some(tok.to_string());
    }
    if literal {
        return None;
    }
    let out = var_re().replace_all(tok, |caps: &regex::Captures| {
        let name = caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str());
        match name.and_then(|n| vars.get(n)) {
            Some(Some(v)) if !v.is_empty() => v.clone(),
            _ => caps[0].to_string(),
        }
    });
    if out.contains('$') {
        None
    } else {
        Some(out.into_owned())
    }
}

enum Add {
    All,
    File { dir: String, file: String },
}

struct CommitHit {
    dir: String,
    all: bool,
    merge: bool,
    source: Option<String>,
    adds: Vec<Add>,
    unresolved: bool,
}

fn commit_all_flag(t: &str) -> bool {
    if t == "--all" {
        return true;
    }
    let b = t.as_bytes();
    b.len() >= 2
        && b[0] == b'-'
        && b[1] != b'-'
        && t[1..].chars().all(|c| c.is_ascii_alphabetic())
        && t[1..].contains('a')
}

fn short_value<'a>(arg: &'a str, valued: &[char]) -> Option<&'a str> {
    let cluster = arg.strip_prefix('-').filter(|c| !c.starts_with('-'))?;
    let at = cluster.find(valued)?;
    Some(&cluster[at + 1..])
}

fn merge_source(args: &[String]) -> Option<String> {
    const VALUED: [&str; 6] = [
        "--message",
        "--file",
        "--strategy",
        "--strategy-option",
        "--into-name",
        "--cleanup",
    ];
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let short = short_value(arg, &['m', 'F', 's', 'X', 'S']);
        let detached = short == Some("") && !arg.ends_with('S');
        if VALUED.contains(&arg.as_str()) || detached {
            it.next();
        } else if !arg.starts_with('-') {
            return Some(arg.clone());
        }
    }
    None
}

fn new_branch(args: &[String]) -> Option<String> {
    const LONG: [&str; 3] = ["--create", "--force-create", "--orphan"];
    let options = args.iter().take_while(|a| *a != "--");
    options.enumerate().find_map(|(i, arg)| {
        match short_value(arg, &['b', 'B', 'c', 'C']) {
            Some("") => return args.get(i + 1).cloned(),
            Some(name) => return Some(name.to_string()),
            None => {}
        }
        if LONG.contains(&arg.as_str()) {
            return args.get(i + 1).cloned();
        }
        let (flag, name) = arg.split_once('=')?;
        LONG.contains(&flag).then(|| name.to_string())
    })
}

struct CommitScan {
    base: String,
    unresolved: bool,
    vars: HashMap<String, Option<String>>,
    adds: Vec<Add>,
}

impl CommitScan {
    fn new(cwd: &str) -> Self {
        CommitScan {
            base: cwd.to_string(),
            unresolved: false,
            vars: HashMap::from([
                ("HOME".to_string(), Some(home())),
                ("PWD".to_string(), Some(cwd.to_string())),
            ]),
            adds: Vec::new(),
        }
    }

    fn assign(&mut self, cmd: &Cmd, list: &[String], offset: usize) {
        for (k, t) in list.iter().enumerate() {
            if let Some(m) = assign_re().captures(t) {
                let literal = cmd.literal.contains(&(offset + k));
                let v = expand(&m[2], &self.vars, literal);
                self.vars.insert(m[1].to_string(), v);
            }
        }
    }

    fn arg(&self, cmd: &Cmd, k: usize) -> Option<String> {
        expand(&cmd.toks[k], &self.vars, cmd.literal.contains(&k))
    }

    fn change_dir(&mut self, cmd: &Cmd, off: usize) {
        let Some(k) = cmd.toks[off..].iter().position(|x| !x.starts_with('-')) else {
            return;
        };
        let Some(t) = self.arg(cmd, off + k) else {
            self.unresolved = true;
            return;
        };
        let t = if t == "~" {
            home()
        } else if let Some(r) = t.strip_prefix("~/") {
            format!("{}/{}", home(), r)
        } else {
            t
        };
        self.base = resolve(&self.base, &win_drive(&t));
        self.vars.insert("PWD".to_string(), Some(self.base.clone()));
    }

    fn git_options(&mut self, cmd: &Cmd, off: usize) -> (String, usize) {
        let mut dir = self.base.clone();
        let mut i = off;
        let toks = &cmd.toks;
        while i < toks.len() && toks[i].starts_with('-') {
            if toks[i] == "-C" && i + 1 < toks.len() {
                match self.arg(cmd, i + 1) {
                    None => self.unresolved = true,
                    Some(t) => dir = resolve(&dir, &win_drive(&t)),
                }
                i += 2;
            } else if toks[i] == "-c" && i + 1 < toks.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        (dir, i)
    }

    fn record_adds(&mut self, dir: &str, tail: &[String]) {
        for t in tail {
            if matches!(t.as_str(), "." | "-A" | "--all" | "-u" | "--update") {
                self.adds.push(Add::All);
            } else if !t.starts_with('-') {
                self.adds.push(Add::File {
                    dir: dir.to_string(),
                    file: t.clone(),
                });
            }
        }
    }

    fn git_invocation(&mut self, cmd: &Cmd, off: usize) -> Option<CommitHit> {
        let (dir, i) = self.git_options(cmd, off);
        let sub = cmd.toks.get(i).map(String::as_str);
        let tail = cmd.toks.get(i + 1..).unwrap_or(&[]);
        let (all, merge, source) = match sub {
            Some("add") => {
                self.record_adds(&dir, tail);
                return None;
            }
            Some("merge") if !tail.iter().any(|t| t == "--abort" || t == "--quit") => {
                (false, true, merge_source(tail))
            }
            Some("commit") => {
                let all = tail
                    .iter()
                    .any(|t| commit_all_flag(t) && !t.starts_with("--m"));
                (all, false, None)
            }
            _ => return None,
        };
        Some(CommitHit {
            dir,
            all,
            merge,
            source,
            adds: std::mem::take(&mut self.adds),
            unresolved: self.unresolved,
        })
    }

    fn command(&mut self, cmd: &Cmd) -> Option<CommitHit> {
        let Some(p) = program(&cmd.toks) else {
            self.assign(cmd, &cmd.toks, 0);
            return None;
        };
        match p.name.as_str() {
            "export" => self.assign(cmd, &cmd.toks[p.off..], p.off),
            "cd" | "set-location" => self.change_dir(cmd, p.off),
            "git" => return self.git_invocation(cmd, p.off),
            _ => {}
        }
        None
    }
}

fn commit_dir(command: &str, cwd: &str) -> Option<CommitHit> {
    let mut scan = CommitScan::new(cwd);
    tokenize(command).iter().find_map(|cmd| scan.command(cmd))
}

pub fn slug_of(file: &str) -> String {
    let name = file.replace('\\', "/");
    let base = name.rsplit('/').next().unwrap_or("");
    let stem = match base.rfind('.') {
        Some(i) if i > 0 || base.starts_with('.') => &base[..i],
        _ => base,
    };
    let stem = kf_core::rx!(r"-\d{4}-\d{2}-\d{2}$")
        .replace(stem, "")
        .into_owned();
    let kebab = kf_core::rx!(r"[^A-Za-z0-9]+")
        .replace_all(&stem, "-")
        .trim_matches('-')
        .to_lowercase();
    let cut: String = kebab.chars().take(31).collect();
    let cut = cut.trim_end_matches('-').to_string();
    if cut.is_empty() {
        "trabalho".into()
    } else {
        cut
    }
}

fn refusal(reason: String, next: String) -> String {
    format!("{reason}\n  Próximo: {next}")
}

fn ensure_cmd(repo: &str, file: Option<&str>) -> String {
    let slug = file.map_or("<slug>".to_string(), slug_of);
    let map = file.map_or(String::new(), |f| {
        format!(" --map \"{}\"", resolve(repo, f))
    });
    format!("kf sb-worktree ensure {slug}{map} --repo \"{repo}\"")
}

fn branch_slug(branch: &str) -> String {
    match slug_of(branch).as_str() {
        "master" | "main" | "head" | "trabalho" => "<slug>".into(),
        slug => slug.into(),
    }
}

fn merge_cmd(repo: &str, source: Option<&str>) -> String {
    match source {
        Some(branch) if branch.starts_with("agent/") => {
            format!("kf sb-worktree merge {} --repo \"{repo}\"", &branch[6..])
        }
        Some(branch) => format!(
            "kf sb-worktree ensure {} --repo \"{repo}\"",
            branch_slug(branch)
        ),
        None => ensure_cmd(repo, None),
    }
}

fn block_msg(what: &str, repo: &str, next: String, unresolved: bool) -> String {
    let reason = format!(
        "KF worktree-guard: bloqueado — {what} está no checkout principal de {repo}. {}Trabalha numa worktree. Recuperação: KF_WORKTREE_GUARD=off.",
        if unresolved {
            "Variável de shell não resolvida: usa o caminho literal (ex.: git -C \"<worktree>\" merge ...). "
        } else {
            ""
        }
    );
    refusal(reason, next)
}

fn split_z(s: &str) -> Vec<String> {
    s.split('\0')
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

const QUOTE: [&str; 2] = ["-c", "core.quotepath=off"];

fn gitq(dir: &str, extra: &[&str]) -> Option<String> {
    let mut a: Vec<&str> = QUOTE.to_vec();
    a.extend_from_slice(extra);
    git_without_locks(dir, &a)
}

fn event_cwd(input: &Value) -> String {
    input
        .get("cwd")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| {
            std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn creates_new_sp(tool: &str, path: &str, rel: &str, top: &str) -> bool {
    let exists = Path::new(path).exists();
    create_only(rel)
        && ((tool == "Write" && !exists)
            || ((tool == "Write" || tool == "Edit")
                && exists
                && git_without_locks(top, &["ls-files", "--", rel]).as_deref() == Some("")))
}

fn check_file(ctx: &Ctx, tool: &str, cwd: &str, path: &str) -> Option<String> {
    let f = resolve(cwd, &win_drive(path));
    let hit = ctx.main_checkout(&parent_of(&f))?;
    let rel = relative(&hit.top, &f);
    if ctx.exc.hit(&rel) || creates_new_sp(tool, &f, &rel, &hit.top) {
        return None;
    }
    let next = ensure_cmd(&hit.main, Some(&f));
    Some(block_msg(&format!("\"{path}\""), &hit.main, next, false))
}

fn staged_names(dir: &str) -> Vec<String> {
    let mut names = Vec::new();
    let Some(staged) = gitq(dir, &["diff", "--cached", "--name-status", "-z"]) else {
        return names;
    };
    let mut fields = staged.split('\0');
    while let Some(status) = fields.next() {
        if status.is_empty() {
            continue;
        }
        let count = if status.starts_with('R') || status.starts_with('C') {
            2
        } else {
            1
        };
        let paths: Vec<&str> = fields.by_ref().take(count).collect();
        if status == "A" && paths.first().is_some_and(|p| create_only(p)) {
            continue;
        }
        names.extend(paths.iter().map(|s| s.to_string()));
    }
    names
}

fn names_added_by_all(dir: &str) -> Vec<String> {
    let outs = [
        gitq(dir, &["diff", "--name-only", "-z"]),
        gitq(dir, &["ls-files", "--others", "--exclude-standard", "-z"]),
    ];
    let mut names = Vec::new();
    for out in outs.into_iter().flatten() {
        for n in split_z(&out) {
            if create_only(&n)
                && git_without_locks(dir, &["ls-files", "--error-unmatch", &n]).is_none()
            {
                continue;
            }
            names.push(n);
        }
    }
    names
}

fn names_added_by_path(dir: &str, top: &str, abs: &str) -> Vec<String> {
    if relative(top, abs).starts_with("..") {
        return Vec::new();
    }
    let mut names = Vec::new();
    if let Some(m) = gitq(dir, &["diff", "--name-only", "-z", "--", abs]) {
        names.extend(split_z(&m));
    }
    let untracked = [
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
        abs,
    ];
    if let Some(o) = gitq(dir, &untracked) {
        names.extend(split_z(&o).into_iter().filter(|n| !create_only(n)));
    }
    names
}

fn committed_names(commit: &CommitHit, top: &str) -> Vec<String> {
    let mut names = staged_names(&commit.dir);
    if commit.all {
        if let Some(d) = gitq(&commit.dir, &["diff", "--name-only", "-z"]) {
            names.extend(split_z(&d));
        }
    }
    for add in &commit.adds {
        names.extend(match add {
            Add::All => names_added_by_all(&commit.dir),
            Add::File { dir, file } => {
                let abs = resolve(dir, &win_drive(file));
                names_added_by_path(&commit.dir, top, &abs)
            }
        });
    }
    names
}

fn only_new_staged(commit: &CommitHit, main: &str) -> bool {
    if commit.all || !commit.adds.is_empty() || Path::new(main).join("scripts/sb.py").exists() {
        return false;
    }
    gitq(
        &commit.dir,
        &["diff", "--cached", "--name-status", "--no-renames"],
    )
    .is_some_and(|out| !out.trim().is_empty() && out.trim().lines().all(|l| l.starts_with('A')))
}

fn check_commit(ctx: &Ctx, cwd: &str, command: &str) -> Option<String> {
    let c = commit_dir(command, cwd)?;
    let hit = ctx.main_checkout(&c.dir)?;
    if c.merge {
        let next = merge_cmd(&hit.main, c.source.as_deref());
        return Some(block_msg("o merge", &hit.main, next, c.unresolved));
    }
    let names = committed_names(&c, &hit.top);
    let bad: Vec<&String> = names
        .iter()
        .filter(|n| !n.is_empty() && !ctx.exc.hit(n))
        .collect();
    let first = bad.first()?;
    let extra = if bad.len() > 1 {
        format!(" +{}", bad.len() - 1)
    } else {
        String::new()
    };
    let next = if only_new_staged(&c, &hit.main) {
        format!(
            "kf sb-worktree adopt {} -m \"<mensagem>\" --repo \"{}\"",
            slug_of(first),
            hit.main
        )
    } else {
        ensure_cmd(&hit.main, Some(first))
    };
    Some(block_msg(
        &format!("o commit ({first}{extra})"),
        &hit.main,
        next,
        c.unresolved,
    ))
}

pub fn check_worktree(input: &Value) -> Option<String> {
    if std::env::var("KF_WORKTREE_GUARD").as_deref() == Ok("off") {
        return None;
    }
    let ti = input.get("tool_input").cloned().unwrap_or(Value::Null);
    let cwd = event_cwd(input);
    let ctx = Ctx::new();
    let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let file = ti
        .get("file_path")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    if let Some(path) = file {
        return check_file(&ctx, tool, &cwd, path);
    }
    let command = ti.get("command").and_then(Value::as_str)?;
    check_commit(&ctx, &cwd, command)
}

fn relative(from: &str, to: &str) -> String {
    let f: Vec<&str> = from.split('/').filter(|s| !s.is_empty()).collect();
    let t: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
    let common = f.iter().zip(t.iter()).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; f.len() - common];
    out.extend(&t[common..]);
    out.join("/")
}

pub fn check_input(input: &Value, only: Option<&str>) -> Option<String> {
    let cwd = event_cwd(input);
    if let Some(cmd) = input
        .get("tool_input")
        .and_then(|t| t.get("command"))
        .and_then(Value::as_str)
    {
        if only != Some("worktree") {
            if let Some(m) = check_branch(cmd, &cwd) {
                return Some(m);
            }
        }
    }
    if only == Some("branch") {
        return None;
    }
    check_worktree(input)
}

pub fn run(args: &[String], stdin: &[u8]) -> (String, String, i32) {
    let mut cmd: Option<String> = None;
    let mut path: Option<String> = None;
    let mut cwd: Option<String> = None;
    let mut only: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--command" => cmd = it.next().cloned(),
            "--path" => path = it.next().cloned(),
            "--cwd" => cwd = it.next().cloned(),
            "--only" => only = it.next().cloned(),
            _ => {}
        }
    }
    let input: Value = if cmd.is_some() || path.is_some() {
        let mut o = serde_json::Map::new();
        let mut ti = serde_json::Map::new();
        if let Some(c) = cmd {
            ti.insert("command".into(), Value::String(c));
        }
        if let Some(p) = path {
            ti.insert("file_path".into(), Value::String(p));
            o.insert("tool_name".into(), Value::String("Write".into()));
        }
        o.insert("tool_input".into(), Value::Object(ti));
        if let Some(c) = cwd {
            o.insert("cwd".into(), Value::String(c));
        }
        Value::Object(o)
    } else {
        serde_json::from_slice(stdin).unwrap_or(Value::Null)
    };
    match check_input(&input, only.as_deref()) {
        Some(m) => (String::new(), format!("{m}\n"), 2),
        None => (String::new(), String::new(), 0),
    }
}

pub fn check_state_change() -> Option<String> {
    kf_core::session::project_dir()?;
    let cwd = std::env::current_dir().ok()?.to_string_lossy().into_owned();
    let input = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {"command": "git commit -a"},
        "cwd": cwd,
    });
    check_input(&input, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_exception_glob_is_dropped_and_widens_nothing() {
        let dir = std::env::temp_dir().join(format!("kf-guard-glob-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        let globs = ["?".repeat(1_000_000), "docs/*.md".to_string()];
        std::fs::write(
            dir.join(".claude").join("worktree-excecoes.json"),
            serde_json::to_string(&globs).unwrap(),
        )
        .unwrap();
        let exceptions = Exceptions::load(&dir.to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(exceptions.0.len(), 1);
        assert!(exceptions.hit("docs/a.md"));
        assert!(!exceptions.hit("src/a.rs"));
    }
}
