//! `kf guard`: porte de `kf_guard.py` (hook PreToolUse + `diff`). Bloqueia, com a razão, o que o agente não deve fazer sozinho.
pub mod audit;
pub mod gate;
pub mod mirror;
pub mod mutate;
pub mod push_guard;
pub mod repo_guard;
pub mod rules;
pub mod shadow;
use regex::Regex;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const LEITORES: [&str; 16] = [
    "cat", "less", "more", "head", "tail", "bat", "grep", "rg", "sed", "awk", "cp", "xxd",
    "base64", "strings", "source", ".",
];

fn segredos() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(^|/)(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)\n?\z",
        )
        .unwrap()
    })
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
        res.push(c.clone());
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

// ---- gh ----

pub(crate) fn ci_verde(repo: &str) -> bool {
    let Ok(mut filho) = Command::new("gh")
        .args(["pr", "checks", "--json", "state"])
        .current_dir(repo)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let mut saida = filho.stdout.take();
    let fim = Instant::now() + Duration::from_secs(60);
    let leitor = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = saida.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    let rc = loop {
        match filho.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if Instant::now() < fim => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return false;
            }
        }
    };
    let bytes = leitor.join().unwrap_or_default();
    let txt = String::from_utf8_lossy(&bytes);
    let txt = if txt.trim().is_empty() {
        "[]".into()
    } else {
        txt.into_owned()
    };
    let Ok(Value::Array(cs)) = serde_json::from_str::<Value>(&txt) else {
        return false;
    };
    let estados: Vec<Option<&str>> = cs
        .iter()
        .map(|c| c.get("state").and_then(Value::as_str))
        .collect();
    rc == Some(0)
        && !estados.is_empty()
        && estados
            .iter()
            .all(|e| matches!(e, Some("SUCCESS") | Some("SKIPPED")))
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
    let mut segs: Vec<(Vec<String>, String)> = vec![(vec![], String::new())];
    for t in toks {
        if matches!(t.as_str(), "&&" | "||" | ";" | "|") {
            segs.last_mut().unwrap().1 = t;
            segs.push((vec![], String::new()));
        } else {
            segs.last_mut().unwrap().0.push(t);
        }
    }
    segs.into_iter().filter(|(s, _)| !s.is_empty()).collect()
}

fn segmentos(cmd: &str) -> Vec<Vec<String>> {
    let cmd = spaced(cmd);
    let cmd = cmd.as_str();
    let toks = shlex(cmd).unwrap_or_else(|| cmd.split_whitespace().map(String::from).collect());
    let mut segs: Vec<Vec<String>> = vec![vec![]];
    for t in toks {
        if matches!(t.as_str(), "&&" | "||" | ";" | "|") {
            segs.push(vec![]);
        } else {
            segs.last_mut().unwrap().push(t);
        }
    }
    segs.into_iter().filter(|s| !s.is_empty()).collect()
}

fn force(a: &str) -> bool {
    a.starts_with("--force")
        || a == "-f"
        || (a.len() > 1
            && a.starts_with('-')
            && a[1..].chars().all(|c| c.is_ascii_alphabetic())
            && a[1..].contains('f'))
}

fn git(s: &[String]) -> Option<String> {
    let sub = (1..s.len())
        .find(|&i| !s[i].starts_with('-') && s[i - 1] != "-C" && s[i - 1] != "-c")
        .map(|i| s[i].as_str())
        .unwrap_or("");
    if sub == "push" && s.iter().any(|a| force(a)) {
        return Some("force-push é proibido".into());
    }
    if sub == "push"
        && s.iter()
            .skip(2)
            .any(|a| a.starts_with('+') || a == "--tags" || a == "--follow-tags")
    {
        return Some(
            "push forçado/de tags é proibido (tag só por `kf release publish --confirmo`)".into(),
        );
    }
    if sub == "tag"
        && !s.iter().any(|a| {
            matches!(
                a.as_str(),
                "-l" | "--list" | "-d" | "--delete" | "-v" | "--verify"
            )
        })
    {
        return Some("criar tag é decisão humana (`kf release publish --confirmo`)".into());
    }
    None
}

fn gh(s: &[String], repo: &str, ci: &dyn Fn(&str) -> bool) -> Option<String> {
    if s.iter().any(|a| a == "--admin") {
        return Some("`--admin` ignora as proteções do ramo: proibido".into());
    }
    if s.len() >= 3 && s[1] == "pr" && s[2] == "merge" && !ci(repo) {
        return Some("merge só com o CI verde (checks por passar ou a falhar)".into());
    }
    if s.len() >= 3 && s[1] == "release" && s[2] == "create" {
        return Some("release/tag é decisão humana".into());
    }
    None
}

/// `Path(p).name`.
fn nome_base(p: &str) -> &str {
    p.split('/')
        .rfind(|c| !c.is_empty() && *c != ".")
        .unwrap_or("")
}

fn segmento(s: &[String], repo: &str, ci: &dyn Fn(&str) -> bool) -> Option<String> {
    let nome = nome_base(&s[0]);
    if LEITORES.contains(&nome) && s[1..].iter().any(|a| !a.starts_with('-') && e_segredo(a)) {
        return Some("ler segredos (.env, chaves, certificados) é proibido".into());
    }
    if matches!(nome, "npm" | "pnpm" | "yarn")
        && s[1..s.len().min(3)].iter().any(|a| a == "publish")
    {
        return Some("publish é decisão humana (workflow `publish.yml` com provenance)".into());
    }
    match nome {
        "git" => git(s),
        "gh" => gh(s, repo, ci),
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
pub fn avaliar(tool: &str, input: &Value, repo: &str, ci: &dyn Fn(&str) -> bool) -> Option<String> {
    if tool == "Bash" {
        let cmd = input.get("command").and_then(Value::as_str).unwrap_or("");
        return segmentos(cmd).iter().find_map(|s| segmento(s, repo, ci));
    }
    let alvo = ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|k| truthy_str(input.get(k)))?;
    if e_segredo(&alvo) {
        return Some(format!("{alvo}: segredos nunca passam pelo agente"));
    }
    if matches!(tool, "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        if !dentro(&alvo, repo) {
            return Some(format!("{alvo}: escrita fora do repo/worktree"));
        }
        if e_protegido(&alvo, repo) {
            let razao = std::env::var("KAIZEN_ALLOW_PROTECTED").unwrap_or_default();
            let razao = py_strip(&razao);
            if razao.is_empty() {
                return Some(format!("{alvo} é ficheiro de contexto protegido: só com pedido explícito (KAIZEN_ALLOW_PROTECTED=<razão>)"));
            }
            log(&format!("override {alvo}: {razao}"));
        }
    }
    None
}

fn alterados_protegidos(repo: &str, base: &str) -> Vec<String> {
    let nomes = |args: Vec<String>| {
        Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()
            .ok()
    };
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

/// `(stdout, stderr, rc)`; `stdin` só no modo hook.
pub fn run(args: &[String], stdin: &[u8]) -> (String, String, i32) {
    if args.first().map(String::as_str) == Some("audit") {
        return audit::run(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("check") {
        return repo_guard::run(&args[1..], stdin);
    }
    if args.first().map(String::as_str) == Some("diff") {
        let (mut repo, mut base) = (".".to_string(), "origin/main".to_string());
        for (i, a) in args.iter().enumerate() {
            if a == "--repo" && i + 1 < args.len() {
                repo = args[i + 1].clone();
            }
            if a == "--base" && i + 1 < args.len() {
                base = args[i + 1].clone();
            }
        }
        return cmd_diff(&repo, &base);
    }
    let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(stdin) else {
        return (String::new(), String::new(), 0);
    };
    let repo = kf_core::session::project_dir().unwrap_or_else(|| {
        std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let tool = data.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let input = data
        .get("tool_input")
        .cloned()
        .filter(|v| v.is_object())
        .unwrap_or(Value::Object(Default::default()));
    let mode = shadow::mode();
    if mode == shadow::Mode::Off {
        return (String::new(), String::new(), 0);
    }
    let verdict = avaliar(tool, &input, &repo, &ci_verde);
    let hit = rules::evaluate(tool, &input);
    if mode == shadow::Mode::Shadow {
        let rule = verdict
            .as_ref()
            .map(|_| "existing-block".to_string())
            .or_else(|| hit.map(|h| h.rule));
        if let Some(rule) = rule {
            shadow::record(mode, tool, &rule, &input);
        }
        return (String::new(), String::new(), 0);
    }
    if let Some(r) = verdict {
        return (String::new(), format!("kf_guard: bloqueado — {r}\n"), 2);
    }
    let Some(hit) = hit else {
        return (String::new(), String::new(), 0);
    };
    shadow::record(mode, tool, &hit.rule, &input);
    if shadow::auto_context() {
        return (String::new(), String::new(), 0);
    }
    let reason = format!("kf_guard: {} requires confirmation", hit.rule);
    let out = serde_json::json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": reason}});
    (format!("{out}\n"), String::new(), 0)
}
