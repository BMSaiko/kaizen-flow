//! `kf guard`: porte de `kf_guard.py` (hook PreToolUse + `diff`). Bloqueia, com a razão, o que o agente não deve fazer sozinho.
pub mod audit;
pub mod bug_rules;
pub mod ci;
pub mod commands;
pub mod gate;
mod literals;
pub mod mirror;
pub mod mutate;
pub mod push_guard;
pub mod repo_guard;
pub mod rewrite;
pub mod risk;
pub mod rules;
pub mod shadow;
use ci::CiTarget;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const LEITORES: [&str; 16] = [
    "cat", "less", "more", "head", "tail", "bat", "grep", "rg", "sed", "awk", "cp", "xxd",
    "base64", "strings", "source", ".",
];

fn segredos() -> &'static Regex {
    kf_core::rx!(r"(^|/)(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)\n?\z")
}

pub(crate) fn e_segredo(caminho: &str) -> bool {
    segredos().is_match(&caminho.replace('\\', "/"))
}

// ---- caminhos (pathlib/os.path) ----

fn normpath(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for c in p.split('/') {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            if out.last().is_some_and(|l| *l != "..") {
                out.pop();
            } else if !abs {
                out.push("..");
            }
        } else {
            out.push(c);
        }
    }
    let j = out.join("/");
    if abs {
        format!("/{j}")
    } else if j.is_empty() {
        ".".into()
    } else {
        j
    }
}

fn juntar(base: &str, p: &str) -> String {
    if p.starts_with('/') || base.is_empty() {
        p.to_string()
    } else if base.ends_with('/') {
        format!("{base}{p}")
    } else {
        format!("{base}/{p}")
    }
}

fn abspath(p: &str) -> String {
    let abs = if p.starts_with('/') {
        p.to_string()
    } else {
        juntar(
            &std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default(),
            p,
        )
    };
    normpath(&abs)
}

/// `os.path.realpath` (não estrito): resolve symlinks componente a componente.
fn realpath(p: &str) -> String {
    let mut pendentes: Vec<String> = abspath_without_norm(p)
        .split('/')
        .rev()
        .map(String::from)
        .collect();
    let mut res: Vec<String> = Vec::new();
    let mut voltas = 0;
    while let Some(c) = pendentes.pop() {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            res.pop();
            continue;
        }
        res.push(c);
        let atual = format!("/{}", res.join("/"));
        if let Ok(alvo) = std::fs::read_link(&atual) {
            voltas += 1;
            if voltas > 40 {
                break;
            }
            res.pop();
            let alvo = alvo.to_string_lossy().into_owned();
            if alvo.starts_with('/') {
                res.clear();
            }
            for parte in alvo.split('/').rev() {
                pendentes.push(parte.to_string());
            }
        }
    }
    format!("/{}", res.join("/"))
}

fn abspath_without_norm(p: &str) -> String {
    if p.starts_with('/') {
        p.to_string()
    } else {
        juntar(
            &std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default(),
            p,
        )
    }
}

fn rel(caminho: &str, repo: &str) -> Option<String> {
    let alvo = abspath(&juntar(repo, caminho));
    let base = abspath(repo);
    if alvo == base {
        return Some(".".into());
    }
    let pref = if base == "/" {
        "/".to_string()
    } else {
        format!("{base}/")
    };
    alvo.strip_prefix(&pref).map(String::from)
}

fn protegidos(repo: &str) -> Vec<String> {
    kf_config::protected_files(&kf_config::ler(Path::new(repo)))
}

pub(crate) fn e_protegido(caminho: &str, repo: &str) -> bool {
    rel(caminho, repo).is_some_and(|r| protegidos(repo).contains(&r))
}

fn tmpdir() -> String {
    for k in ["TMPDIR", "TEMP", "TMP"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() && Path::new(&v).is_dir() {
                return v;
            }
        }
    }
    "/tmp".into()
}

fn dentro(caminho: &str, repo: &str) -> bool {
    let p = realpath(&juntar(repo, caminho));
    [realpath(repo), realpath(&tmpdir())]
        .iter()
        .any(|b| p == *b || p.starts_with(&format!("{b}/")))
}

// ---- shlex.split(posix=True) ----

fn shlex(cmd: &str) -> Option<Vec<String>> {
    let mut toks = Vec::new();
    let mut atual = String::new();
    let mut iniciado = false;
    let mut it = cmd.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            ' ' | '\t' | '\r' | '\n' => {
                if iniciado {
                    toks.push(std::mem::take(&mut atual));
                    iniciado = false;
                }
            }
            '\\' => {
                atual.push(it.next()?);
                iniciado = true;
            }
            '\'' => {
                iniciado = true;
                loop {
                    match it.next()? {
                        '\'' => break,
                        x => atual.push(x),
                    }
                }
            }
            '"' => {
                iniciado = true;
                loop {
                    match it.next()? {
                        '"' => break,
                        '\\' => match it.peek() {
                            Some(&n) if n == '"' || n == '\\' => {
                                atual.push(n);
                                it.next();
                            }
                            Some(_) => atual.push('\\'),
                            None => return None,
                        },
                        x => atual.push(x),
                    }
                }
            }
            x => {
                atual.push(x);
                iniciado = true;
            }
        }
    }
    if iniciado {
        toks.push(atual);
    }
    Some(toks)
}

fn heredoc_tag(chars: &[char], start: usize) -> Option<(String, usize)> {
    if chars.get(start + 1) != Some(&'<') {
        return None;
    }
    let mut j = start + 2;
    while matches!(chars.get(j), Some('-' | ' ' | '\t')) {
        j += 1;
    }
    let quote = chars
        .get(j)
        .copied()
        .filter(|c| matches!(c, '\'' | '"' | '\\'));
    if quote.is_some() {
        j += 1;
    }
    let from = j;
    while chars
        .get(j)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    {
        j += 1;
    }
    if j == from {
        return None;
    }
    let tag = chars[from..j].iter().collect();
    if quote.is_some() && chars.get(j).copied() == quote {
        j += 1;
    }
    Some((tag, j))
}

fn skip_heredocs(chars: &[char], mut i: usize, tags: &mut Vec<String>) -> usize {
    for tag in tags.drain(..) {
        let mut j = i;
        while j < chars.len() {
            let end = (j..chars.len())
                .find(|&k| chars[k] == '\n')
                .unwrap_or(chars.len());
            let line: String = chars[j..end].iter().collect();
            j = (end + 1).min(chars.len());
            if line.trim() == tag {
                i = j;
                break;
            }
        }
    }
    i
}

fn spaced(cmd: &str) -> String {
    let mut out = String::with_capacity(cmd.len() + 8);
    let mut quote: Option<char> = None;
    let chars: Vec<char> = cmd.chars().collect();
    let mut heredocs: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quote.is_none() {
            if c == '\n' {
                out.push_str(" ; ");
                i = skip_heredocs(&chars, i + 1, &mut heredocs);
                continue;
            }
            if c == '\\' && chars.get(i + 1) == Some(&'\n') {
                i += 2;
                continue;
            }
            if c == '#' && (i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == ';') {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if c == '<' {
                if chars.get(i + 1) == Some(&'<') && chars.get(i + 2) == Some(&'<') {
                    out.push_str("<<<");
                    i += 3;
                    continue;
                }
                if let Some((tag, next)) = heredoc_tag(&chars, i) {
                    heredocs.push(tag);
                    out.push(' ');
                    i = next;
                    continue;
                }
            }
        }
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
            None => {
                if c == '\\' && i + 1 < chars.len() {
                    out.push(c);
                    i += 1;
                    out.push(chars[i]);
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    out.push(c);
                } else if c == ';'
                    || (c == '&' && chars.get(i + 1) == Some(&'&'))
                    || (c == '|' && chars.get(i + 1) == Some(&'|'))
                {
                    out.push(' ');
                    out.push(c);
                    if c != ';' {
                        i += 1;
                        out.push(chars[i]);
                    }
                    out.push(' ');
                } else {
                    out.push(c);
                }
            }
        }
        i += 1;
    }
    out
}

fn segmentos_sep(cmd: &str) -> Vec<(Vec<String>, String)> {
    let cmd = spaced(cmd);
    let cmd = cmd.as_str();
    let toks = shlex(cmd).unwrap_or_else(|| cmd.split_whitespace().map(String::from).collect());
    let mut segs: Vec<(Vec<String>, String)> = Vec::new();
    let mut current = Vec::new();
    for t in toks {
        if matches!(t.as_str(), "&&" | "||" | ";" | "|") {
            segs.push((std::mem::take(&mut current), t));
        } else {
            current.push(t);
        }
    }
    segs.push((current, String::new()));
    segs.into_iter().filter(|(s, _)| !s.is_empty()).collect()
}

pub struct Block {
    pub code: &'static str,
    pub reason: String,
}

fn block(code: &'static str, reason: impl Into<String>) -> Option<Block> {
    Some(Block {
        code,
        reason: reason.into(),
    })
}

fn force(a: &str) -> bool {
    a.starts_with("--force")
        || a == "-f"
        || (a.len() > 1
            && a.starts_with('-')
            && a[1..].chars().all(|c| c.is_ascii_alphabetic())
            && a[1..].contains('f'))
}

fn parse_git(s: &[String]) -> Option<Block> {
    let sub = (1..s.len())
        .find(|&i| !s[i].starts_with('-') && s[i - 1] != "-C" && s[i - 1] != "-c")
        .map(|i| s[i].as_str())
        .unwrap_or("");
    if sub == "push" && s.iter().any(|a| force(a)) {
        return block("force-push", "force-push é proibido");
    }
    if sub == "push"
        && s.iter()
            .skip(2)
            .any(|a| a.starts_with('+') || a == "--tags" || a == "--follow-tags")
    {
        return block(
            "push-tags",
            "push forçado/de tags é proibido (tag só por `kf release publish --confirmo`)",
        );
    }
    if sub == "tag" && creates_tag(s) {
        return block(
            "tag",
            "criar tag é decisão humana (`kf release publish --confirmo`)",
        );
    }
    None
}

fn creates_tag(s: &[String]) -> bool {
    let mut args = s.iter().skip_while(|a| *a != "tag").skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-l" | "--list" | "-d" | "--delete" | "-v" | "--verify" | "--contains"
            | "--no-contains" | "--points-at" | "--merged" | "--no-merged" => return false,
            "--sort" | "--format" => {
                args.next();
            }
            ">" | ">>" | "<" | "2>" => {
                args.next();
            }
            flag if flag.starts_with("-n") => return false,
            flag if flag.starts_with('-') => {}
            redirect if redirect.contains('>') => {}
            _ => return true,
        }
    }
    false
}

fn gh(s: &[String], target: Option<CiTarget>, ci: &dyn Fn(&CiTarget) -> bool) -> Option<Block> {
    if s.iter().any(|a| a == "--admin") {
        return block("admin", "`--admin` ignora as proteções do ramo: proibido");
    }
    if let Some(target) = target {
        if !ci(&target) {
            return block(
                "ci-not-green",
                format!(
                    "merge só com o CI verde (checks por passar ou a falhar; verificado: {})",
                    target.describe()
                ),
            );
        }
    }
    if s.len() >= 3 && s[1] == "release" && s[2] == "create" {
        return block("release", "release/tag é decisão humana");
    }
    None
}

/// `Path(p).name`.
fn nome_base(p: &str) -> &str {
    p.split('/')
        .rfind(|c| !c.is_empty() && *c != ".")
        .unwrap_or("")
}

fn segmento(
    s: &[String],
    dir: Option<&str>,
    vars: &HashMap<String, String>,
    ci: &dyn Fn(&CiTarget) -> bool,
) -> Option<Block> {
    let nome = nome_base(&s[0]);
    if LEITORES.contains(&nome) && s[1..].iter().any(|a| !a.starts_with('-') && e_segredo(a)) {
        return block(
            "read-secret",
            "ler segredos (.env, chaves, certificados) é proibido",
        );
    }
    if matches!(nome, "npm" | "pnpm" | "yarn")
        && s[1..s.len().min(3)].iter().any(|a| a == "publish")
    {
        return block(
            "publish",
            "publish é decisão humana (workflow `publish.yml` com provenance)",
        );
    }
    match nome {
        "git" => parse_git(s),
        "gh" => {
            let expand = |t: &str| push_guard::expand_vars(t, vars);
            gh(s, ci::merge_target(s, dir, &expand), ci)
        }
        _ => None,
    }
}

fn py_strip(s: &str) -> &str {
    s.trim()
}

fn utc_agora() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (dias, resto) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = dias + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

fn log(linha: &str) {
    let Ok(home) = std::env::var("HOME") else {
        return;
    };
    let f: PathBuf = Path::new(&home).join(".claude").join("kaizen-guard.log");
    if let Some(p) = f.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if let Ok(mut fh) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
    {
        let _ = std::io::Write::write_all(&mut fh, format!("{} {linha}\n", utc_agora()).as_bytes());
    }
}

fn truthy_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Razão do bloqueio ou `None`.
pub fn avaliar(
    tool: &str,
    input: &Value,
    repo: &str,
    ci: &dyn Fn(&CiTarget) -> bool,
) -> Option<String> {
    evaluate_in(tool, input, repo, repo, ci).map(|b| b.reason)
}

fn publishes_message(s: &[String]) -> bool {
    let has = |word: &str| s.iter().skip(1).any(|a| a == word);
    match nome_base(&s[0]) {
        "git" => has("commit"),
        "gh" => has("pr") && (has("create") || has("edit") || has("merge")),
        _ => false,
    }
}

fn bash_block(command: &str, cwd: &str, ci: &dyn Fn(&CiTarget) -> bool) -> Option<Block> {
    let mut dir = Some(cwd.to_string());
    let mut vars: HashMap<String, String> = HashMap::new();
    for (seg, _) in segmentos_sep(command) {
        if push_guard::is_cd(&seg) {
            let current = dir.as_deref().unwrap_or("");
            dir = push_guard::cd_dir(&seg, current, cwd, &vars);
            continue;
        }
        if push_guard::record_assignments(&seg, &mut vars) {
            continue;
        }
        if publishes_message(&seg) && kf_core::attribution::found_in(command) {
            return block("agent-attribution", kf_core::attribution::REASON);
        }
        if let Some(found) = segmento(&seg, dir.as_deref(), &vars, ci) {
            return Some(found);
        }
    }
    None
}

pub fn evaluate_in(
    tool: &str,
    input: &Value,
    repo: &str,
    cwd: &str,
    ci: &dyn Fn(&CiTarget) -> bool,
) -> Option<Block> {
    if tool == "Bash" {
        let cmd = input.get("command").and_then(Value::as_str).unwrap_or("");
        return bash_block(cmd, cwd, ci);
    }
    let alvo = ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|k| truthy_str(input.get(k)))?;
    if e_segredo(&alvo) {
        return block(
            "secret-file",
            format!("{alvo}: segredos nunca passam pelo agente"),
        );
    }
    if matches!(tool, "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        if !dentro(&alvo, repo) {
            return block(
                "outside-repo",
                format!("{alvo}: escrita fora do repo/worktree"),
            );
        }
        if e_protegido(&alvo, repo) {
            let razao = std::env::var("KAIZEN_ALLOW_PROTECTED").unwrap_or_default();
            let razao = py_strip(&razao);
            if razao.is_empty() {
                return block("protected-file", format!("{alvo} é ficheiro de contexto protegido: só com pedido explícito (KAIZEN_ALLOW_PROTECTED=<razão>)"));
            }
            log(&format!("override {alvo}: {razao}"));
        }
    }
    None
}

fn risk_block(targets: &[CiTarget], cwd: &str, transcript: Option<&str>) -> Option<Block> {
    targets.iter().find_map(|target| {
        let dir = target.dir.as_deref().unwrap_or(cwd);
        let gh = risk::gh_in(dir);
        match risk::assess(&gh, target.selector.as_deref(), target.repo.as_deref()) {
            Ok(None) => None,
            Ok(Some(found)) => {
                let history = transcript.and_then(|p| std::fs::read_to_string(p).ok());
                if history.is_some_and(|h| risk::approved(&h, &found)) {
                    None
                } else {
                    block("risk-paths", found.message())
                }
            }
            Err(e) => block("risk-paths", format!("cannot check risk paths: {e}")),
        }
    })
}

fn alterados_protegidos(repo: &str, base: &str) -> Vec<String> {
    let nomes = |args: Vec<String>| kf_git::command().args(args).current_dir(repo).output().ok();
    let mut r = nomes(vec![
        "diff".into(),
        "--name-only".into(),
        format!("{base}...HEAD"),
    ]);
    if r.as_ref().is_none_or(|o| !o.status.success()) {
        r = nomes(vec!["diff".into(), "--name-only".into(), base.into()]);
    }
    let prot: std::collections::BTreeSet<String> = protegidos(repo).into_iter().collect();
    let saida = r
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut v: Vec<String> = saida
        .split_whitespace()
        .filter(|f| prot.contains(*f))
        .map(String::from)
        .collect();
    v.sort();
    v
}

fn is_comment(file: &str, line: &str) -> bool {
    let text = line.trim_start();
    match file.rsplit_once('.').map(|(_, ext)| ext) {
        Some("rs" | "js" | "jsx" | "ts" | "tsx") => {
            text.starts_with("//") || text.starts_with("/*")
        }
        Some("py" | "sh") => text.starts_with('#') && !text.starts_with("#!"),
        _ => false,
    }
}

fn added_comments(diff: &str) -> Vec<String> {
    let mut file = "";
    let mut number = 0usize;
    let mut in_hunk = false;
    let mut found = Vec::new();
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            in_hunk = false;
        } else if let Some(name) = line.strip_prefix("+++ b/").filter(|_| !in_hunk) {
            file = name;
        } else if let Some(hunk) = line.strip_prefix("@@ ") {
            in_hunk = true;
            number = hunk
                .split_once('+')
                .and_then(|(_, rest)| rest.split([',', ' ']).next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if let Some(added) = line.strip_prefix('+').filter(|_| in_hunk) {
            if is_comment(file, added) {
                found.push(format!("{file}:{number}"));
            }
            number += 1;
        }
    }
    found
}

fn cmd_comments(repo: &str, base: &str) -> (String, String, i32) {
    let out = kf_git::command_in(repo)
        .args([
            "diff",
            "-U0",
            "--no-color",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--merge-base",
            base,
        ])
        .output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else {
        return (String::new(), format!("cannot diff against {base}\n"), 1);
    };
    let found = added_comments(&String::from_utf8_lossy(&out.stdout));
    if found.is_empty() {
        return (String::new(), String::new(), 0);
    }
    (
        String::new(),
        format!("comments added in code: {}\n", found.join(", ")),
        1,
    )
}

fn cmd_diff(repo: &str, base: &str) -> (String, String, i32) {
    let tocados = alterados_protegidos(repo, base);
    if tocados.is_empty() {
        return (String::new(), String::new(), 0);
    }
    let razao = std::env::var("KAIZEN_ALLOW_PROTECTED").unwrap_or_default();
    let razao = py_strip(&razao);
    if !razao.is_empty() {
        log(&format!("override diff {}: {razao}", tocados.join(", ")));
        return (String::new(), String::new(), 0);
    }
    (
        String::new(),
        format!(
            "ficheiros protegidos alterados sem autorização: {} (KAIZEN_ALLOW_PROTECTED=<razão>)\n",
            tocados.join(", ")
        ),
        1,
    )
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a String> {
    args.windows(2).rev().find(|w| w[0] == flag).map(|w| &w[1])
}

fn cmd_mirror(args: &[String]) -> (String, String, i32) {
    let repo = args
        .iter()
        .position(|a| a == "--repo")
        .and_then(|i| args.get(i + 1))
        .map_or(".", String::as_str);
    match mirror::skills_mirror_apply(Path::new(repo)) {
        Ok(written) => (
            written.iter().map(|f| format!("{f}\n")).collect(),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), format!("guard mirror: {e}\n"), 1),
    }
}

fn silent() -> (String, String, i32) {
    (String::new(), String::new(), 0)
}

fn denied(reason: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("kf_guard: bloqueado — {reason}\n"),
        2,
    )
}

struct HookCall {
    data: serde_json::Map<String, Value>,
    repo: String,
    tool: String,
    input: Value,
}

impl HookCall {
    fn parse(stdin: &[u8]) -> Option<Self> {
        let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(stdin) else {
            return None;
        };
        let repo = kf_core::session::project_dir().unwrap_or_else(|| {
            std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
        let tool = data
            .get("tool_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let input = data
            .get("tool_input")
            .cloned()
            .filter(|v| v.is_object())
            .unwrap_or(Value::Object(Default::default()));
        Some(HookCall {
            data,
            repo,
            tool,
            input,
        })
    }

    fn cwd(&self) -> &str {
        self.data
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .unwrap_or(&self.repo)
    }

    fn verdict(&self) -> Option<Block> {
        let targets = std::cell::RefCell::new(Vec::new());
        evaluate_in(&self.tool, &self.input, &self.repo, self.cwd(), &|target| {
            targets.borrow_mut().push(target.clone());
            ci::checks_green(target)
        })
        .or_else(|| {
            let transcript = self.data.get("transcript_path").and_then(Value::as_str);
            risk_block(&targets.borrow(), self.cwd(), transcript)
        })
    }

    fn guarded(&self) -> Vec<commands::CommandHit> {
        match self.input.get("command").and_then(Value::as_str) {
            Some(command) if self.tool == "Bash" => commands::evaluate(command, self.cwd()),
            _ => Vec::new(),
        }
    }

    fn decide(&self, mode: shadow::Mode) -> (String, String, i32) {
        let verdict = self.verdict();
        let hit = rules::evaluate(&self.tool, &self.input);
        let guarded = self.guarded();
        if mode == shadow::Mode::Shadow {
            let rule = verdict
                .as_ref()
                .map(|b| format!("existing-block:{}", b.code))
                .or_else(|| hit.map(|h| h.rule))
                .or_else(|| guarded.first().map(|g| g.rule.to_string()));
            if let Some(rule) = rule {
                self.record(mode, &rule);
            }
            return silent();
        }
        if let Some(b) = verdict {
            self.record(mode, &format!("existing-block:{}", b.code));
            return denied(&b.reason);
        }
        self.enforce_commands(mode, guarded)
            .unwrap_or_else(|| self.confirm(mode, hit))
    }

    fn record(&self, mode: shadow::Mode, rule: &str) {
        shadow::record(mode, &self.tool, rule, &self.input);
    }

    fn enforce_commands(
        &self,
        mode: shadow::Mode,
        guarded: Vec<commands::CommandHit>,
    ) -> Option<(String, String, i32)> {
        let (shadowed, blocking): (Vec<_>, Vec<_>) = guarded
            .into_iter()
            .partition(|g| commands::shadowed(g.rule));
        for g in &shadowed {
            self.record(shadow::Mode::Shadow, g.rule);
        }
        let g = blocking.first()?;
        self.record(mode, g.rule);
        Some(denied(&g.reason))
    }

    fn confirm(&self, mode: shadow::Mode, hit: Option<rules::Hit>) -> (String, String, i32) {
        let Some(hit) = hit else {
            return silent();
        };
        self.record(mode, &hit.rule);
        if shadow::auto_context() {
            return silent();
        }
        let reason = format!("kf_guard: {} requires confirmation", hit.rule);
        let out = serde_json::json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": reason}});
        (format!("{out}\n"), String::new(), 0)
    }
}

/// `(stdout, stderr, rc)`; `stdin` só no modo hook.
pub fn run(args: &[String], stdin: &[u8]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("audit") => return audit::run(&args[1..]),
        Some("mirror") => return cmd_mirror(args),
        Some("check") => return repo_guard::run(&args[1..], stdin),
        Some("diff") => {
            let repo = flag_value(args, "--repo").map_or(".", String::as_str);
            let base = flag_value(args, "--base")
                .cloned()
                .unwrap_or_else(|| format!("origin/{}", kf_git::default_branch(repo)));
            if args.iter().any(|a| a == "--comments") {
                return cmd_comments(repo, &base);
            }
            return cmd_diff(repo, &base);
        }
        _ => {}
    }
    let Some(call) = HookCall::parse(stdin) else {
        return silent();
    };
    let mode = shadow::mode();
    if mode == shadow::Mode::Off {
        return silent();
    }
    call.decide(mode)
}
