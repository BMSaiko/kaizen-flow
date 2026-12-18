use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{json, Value};

pub const TIMEOUT_S: u64 = 10;

pub struct RunOut {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub enum RunErr {
    NotFound,
    Timeout,
}

pub trait Sys {
    fn run(&self, argv: &[String], timeout_s: u64) -> Result<RunOut, RunErr>;
    fn env(&self, key: &str) -> Option<String>;
    fn stdin_all(&self) -> String;
    fn stdin_line(&self) -> Option<String>;
    fn out(&self, s: &str);
    fn err(&self, s: &str);
    fn prompt(&self, _s: &str) {}
    fn exe_dir(&self) -> Option<String> {
        None
    }
}

pub(crate) struct RealSys;

impl Sys for RealSys {
    fn run(&self, argv: &[String], timeout_s: u64) -> Result<RunOut, RunErr> {
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| RunErr::NotFound)?;
        let mut so = child.stdout.take().expect("stdout");
        let mut se = child.stderr.take().expect("stderr");
        let h_out = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = so.read_to_end(&mut b);
            b
        });
        let h_err = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = se.read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => {
                    if start.elapsed() > Duration::from_secs(timeout_s) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(RunErr::Timeout);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return Err(RunErr::NotFound),
            }
        };
        let stdout = h_out.join().unwrap_or_default();
        let stderr = h_err.join().unwrap_or_default();
        Ok(RunOut {
            code: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }

    fn exe_dir(&self) -> Option<String> {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
    }

    fn stdin_all(&self) -> String {
        let mut s = String::new();
        let _ = std::io::stdin().read_to_string(&mut s);
        s
    }

    fn stdin_line(&self) -> Option<String> {
        let mut s = String::new();
        match std::io::stdin().read_line(&mut s) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(s),
        }
    }

    fn out(&self, s: &str) {
        let mut o = std::io::stdout();
        let _ = o.write_all(s.as_bytes());
        let _ = o.flush();
    }

    fn err(&self, s: &str) {
        let mut o = std::io::stderr();
        let _ = o.write_all(s.as_bytes());
        let _ = o.flush();
    }

    fn prompt(&self, s: &str) {
        self.out(s);
    }
}

pub type Res<T> = Result<T, String>;

const HELP: &str = "uso: kf wez <subcomando> [args...]\n\n\
CLI do vault sobre `wezterm cli`.\n\n\
subcomandos:\n  \
pane    Painéis pelo nome: ls, open, focus, kill\n  \
send    Mandar texto a um painel pelo nome\n  \
read    Ler o texto de um painel pelo nome\n  \
layout  Layouts guardados: ls, open\n  \
cfg     Config: check, diff, sync com wezterm-config\n";

fn binary() -> String {
    "wezterm".to_string()
}

pub fn run_cli(sys: &dyn Sys, args: &[&str]) -> Res<String> {
    let mut argv = vec![binary(), "cli".to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let joined = args.join(" ");
    match sys.run(&argv, TIMEOUT_S) {
        Err(RunErr::NotFound) => Err("wezterm não encontrado no PATH".into()),
        Err(RunErr::Timeout) => Err(format!(
            "wezterm cli {joined}: sem resposta (tempo > {TIMEOUT_S}s)"
        )),
        Ok(r) if r.code != 0 => {
            let msg = if r.stderr.is_empty() {
                &r.stdout
            } else {
                &r.stderr
            };
            Err(format!(
                "wezterm cli {joined} (rc {}): {}",
                r.code,
                msg.trim()
            ))
        }
        Ok(r) => Ok(r.stdout),
    }
}

pub(crate) fn list_panes(sys: &dyn Sys) -> Res<Vec<Value>> {
    let out = run_cli(sys, &["list", "--format", "json"])?;
    let data: Value =
        serde_json::from_str(&out).map_err(|e| format!("output de list não é JSON válido: {e}"))?;
    match data {
        Value::Array(v) => Ok(v),
        _ => Err("output de list não é uma lista JSON".into()),
    }
}

pub fn norm(nome: &str) -> String {
    let s = nome.trim();
    let s = s.trim_start_matches(|c: char| !c.is_alphanumeric());
    let re = Regex::new(r"[\s_]+").expect("regex");
    let lower = s.to_lowercase();
    let r = re.replace_all(&lower, "-");
    r.trim_matches('-').to_string()
}

fn field(p: &Value, key: &str) -> String {
    match p.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn pane_id(p: &Value) -> Option<i64> {
    p.get("pane_id").and_then(Value::as_i64)
}

pub fn resolve_pane(nome: &str, panes: &[Value]) -> Res<i64> {
    let alvo = nome.trim();
    if !alvo.is_empty() && alvo.chars().all(|c| c.is_ascii_digit()) {
        let want: i64 = alvo.parse().unwrap_or(-1);
        for p in panes {
            if pane_id(p) == Some(want) {
                return Ok(want);
            }
        }
        return Err(format!("painel {alvo} não encontrado"));
    }
    let n = norm(alvo);
    if n.is_empty() {
        return Err("nome de painel vazio".into());
    }
    let tests: [fn(&str, &str) -> bool; 3] =
        [|x, n| x == n, |x, n| x.starts_with(n), |x, n| x.contains(n)];
    for test in tests {
        for campo in ["title", "tab_title"] {
            let hits: Vec<i64> = panes
                .iter()
                .filter(|p| {
                    let v = norm(&field(p, campo));
                    !v.is_empty() && test(&v, &n)
                })
                .filter_map(pane_id)
                .collect();
            if hits.len() == 1 {
                return Ok(hits[0]);
            }
            if !hits.is_empty() {
                let cand: Vec<String> = panes
                    .iter()
                    .filter_map(|p| {
                        let id = pane_id(p)?;
                        hits.contains(&id)
                            .then(|| format!("{id}={}", field(p, campo)))
                    })
                    .collect();
                return Err(format!("nome '{alvo}' ambíguo: {}", cand.join(", ")));
            }
        }
    }
    Err(format!(
        "painel '{alvo}' não encontrado (ver `wez pane ls`)"
    ))
}

fn pane_cwd(p: &Value) -> String {
    let c = field(p, "cwd");
    let c = c.strip_prefix("file://").unwrap_or(&c).to_string();
    let re = Regex::new(r"^/[A-Za-z]:/").expect("regex");
    if re.is_match(&c) {
        c[1..].to_string()
    } else {
        c
    }
}

fn pad(s: &str, width: usize) -> String {
    let n = s.chars().count();
    if n >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - n))
    }
}

fn clip(s: &str, width: usize) -> String {
    s.chars().take(width).collect()
}

fn pane_ls(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let mut as_json = false;
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            _ => return Err(usage_marker()),
        }
    }
    let rows: Vec<Value> = list_panes(sys)?
        .iter()
        .map(|p| {
            json!({
                "id": p.get("pane_id").cloned().unwrap_or(Value::Null),
                "tab": field(p, "tab_title"),
                "titulo": field(p, "title"),
                "cwd": pane_cwd(p),
                "ativo": matches!(p.get("is_active"), Some(Value::Bool(true))),
            })
        })
        .collect();
    if as_json {
        let s = serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?;
        sys.out(&format!("{s}\n"));
        return Ok(0);
    }
    sys.out(&format!(
        "{:>4}  {:1}  {}  {}  cwd\n",
        "id",
        "*",
        pad("separador", 22),
        pad("título", 36)
    ));
    for r in &rows {
        let id = match &r["id"] {
            Value::Null => "None".to_string(),
            v => v.to_string(),
        };
        let ativo = if r["ativo"] == Value::Bool(true) {
            "*"
        } else {
            " "
        };
        sys.out(&format!(
            "{:>4}  {}  {}  {}  {}\n",
            id,
            ativo,
            pad(&clip(r["tab"].as_str().unwrap_or(""), 22), 22),
            pad(&clip(r["titulo"].as_str().unwrap_or(""), 36), 36),
            r["cwd"].as_str().unwrap_or("")
        ));
    }
    Ok(0)
}

const USAGE_MARK: &str = "\u{0}usage";

fn usage_marker() -> String {
    USAGE_MARK.to_string()
}

fn pane_open(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let (head, prog): (&[String], &[String]) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[]),
    };
    let mut nome: Option<&str> = None;
    let mut cwd: Option<&str> = None;
    let mut new_window = false;
    let mut i = 0;
    while i < head.len() {
        match head[i].as_str() {
            "--new-window" => new_window = true,
            "--cwd" => {
                i += 1;
                cwd = Some(head.get(i).ok_or_else(usage_marker)?);
            }
            a if a.starts_with('-') && a.len() > 1 => return Err(usage_marker()),
            a => {
                if nome.is_some() {
                    return Err(usage_marker());
                }
                nome = Some(a);
            }
        }
        i += 1;
    }
    let nome = nome.ok_or_else(usage_marker)?;
    let mut cmd: Vec<&str> = vec!["spawn"];
    if new_window {
        cmd.push("--new-window");
    }
    if let Some(c) = cwd.filter(|c| !c.is_empty()) {
        cmd.push("--cwd");
        cmd.push(c);
    }
    if !prog.is_empty() {
        cmd.push("--");
        cmd.extend(prog.iter().map(String::as_str));
    }
    let out = run_cli(sys, &cmd)?;
    let pid = out.trim();
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("spawn não devolveu um id: {}", py_repr(pid)));
    }
    run_cli(sys, &["set-tab-title", "--pane-id", pid, nome])?;
    sys.out(&format!("{pid}\n"));
    Ok(0)
}

fn py_repr(s: &str) -> String {
    if s.contains('\'') && !s.contains('"') {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\'', "\\'"))
    }
}

fn resolve(sys: &dyn Sys, nome: &str) -> Res<i64> {
    let panes = list_panes(sys)?;
    resolve_pane(nome, &panes)
}

fn pane_focus(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let [nome] = args else {
        return Err(usage_marker());
    };
    if nome.starts_with('-') && nome.len() > 1 {
        return Err(usage_marker());
    }
    let id = resolve(sys, nome)?;
    run_cli(sys, &["activate-pane", "--pane-id", &id.to_string()])?;
    Ok(0)
}

fn pane_kill(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let mut nome: Option<&str> = None;
    let mut force = false;
    for a in args {
        match a.as_str() {
            "--force" => force = true,
            x if x.starts_with('-') && x.len() > 1 => return Err(usage_marker()),
            x => {
                if nome.is_some() {
                    return Err(usage_marker());
                }
                nome = Some(x);
            }
        }
    }
    let nome = nome.ok_or_else(usage_marker)?;
    let id = resolve(sys, nome)?;
    if !force && sys.env("WEZTERM_PANE").as_deref() == Some(id.to_string().as_str()) {
        return Err(format!("o painel {id} é este; usar --force para o fechar"));
    }
    run_cli(sys, &["kill-pane", "--pane-id", &id.to_string()])?;
    Ok(0)
}

fn pane(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    match args.first().map(String::as_str) {
        Some("ls") => pane_ls(sys, &args[1..]),
        Some("open") => pane_open(sys, &args[1..]),
        Some("focus") => pane_focus(sys, &args[1..]),
        Some("kill") => pane_kill(sys, &args[1..]),
        _ => Err(usage_marker()),
    }
}

fn send(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let mut nome: Option<&str> = None;
    let mut enter = false;
    let mut texto: Vec<&str> = vec![];
    for a in args {
        if a == "--enter" {
            enter = true;
        } else if nome.is_none() {
            if a.starts_with('-') && a.len() > 1 {
                return Err(usage_marker());
            }
            nome = Some(a);
        } else {
            texto.push(a);
        }
    }
    let nome = nome.ok_or_else(usage_marker)?;
    if texto.is_empty() {
        return Err(usage_marker());
    }
    let mut t = if texto == ["-"] {
        sys.stdin_all()
    } else {
        texto.join(" ")
    };
    let id = resolve(sys, nome)?;
    if enter {
        t.push('\r');
    }
    run_cli(
        sys,
        &["send-text", "--no-paste", "--pane-id", &id.to_string(), &t],
    )?;
    Ok(0)
}

fn read(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let mut nome: Option<&str> = None;
    let mut lines: i64 = 50;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--lines" => {
                i += 1;
                lines = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(usage_marker)?;
            }
            x if x.starts_with('-') && x.len() > 1 && x.parse::<i64>().is_err() => {
                return Err(usage_marker())
            }
            x => {
                if nome.is_some() {
                    return Err(usage_marker());
                }
                nome = Some(x);
            }
        }
        i += 1;
    }
    let nome = nome.ok_or_else(usage_marker)?;
    let id = resolve(sys, nome)?;
    if lines < 1 {
        return Err("--lines tem de ser >= 1".into());
    }
    let out = run_cli(
        sys,
        &[
            "get-text",
            "--pane-id",
            &id.to_string(),
            "--start-line",
            &(-lines).to_string(),
        ],
    )?;
    let mut ls: Vec<&str> = out.lines().map(str::trim_end).collect();
    while ls.last().is_some_and(|l| l.is_empty()) {
        ls.pop();
    }
    let keep = ls.len().saturating_sub(lines as usize);
    sys.out(&format!("{}\n", ls[keep..].join("\n")));
    Ok(0)
}

pub fn abspath(p: &str) -> String {
    let path = Path::new(p);
    let full: PathBuf = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut parts: Vec<String> = vec![];
    for c in full.components() {
        match c {
            Component::Normal(n) => parts.push(n.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    format!("/{}", parts.join("/"))
}

fn cfg_dir(sys: &dyn Sys) -> String {
    match sys.env("WEZ_CFG_DIR").filter(|v| !v.is_empty()) {
        Some(d) => abspath(&d),
        None => {
            let home = sys.env("HOME").unwrap_or_else(|| "~".into());
            abspath(&format!("{home}/.config/wezterm"))
        }
    }
}

pub(crate) fn config_errors(sys: &dyn Sys, config_file: &str) -> Res<Vec<String>> {
    if !Path::new(config_file).is_file() {
        return Ok(vec![format!("config não existe: {config_file}")]);
    }
    let argv = vec![
        binary(),
        "--config-file".to_string(),
        config_file.to_string(),
        "ls-fonts".to_string(),
    ];
    let r = match sys.run(&argv, TIMEOUT_S * 3) {
        Err(RunErr::NotFound) => return Err("wezterm não encontrado no PATH".into()),
        Err(RunErr::Timeout) => return Err("wezterm ls-fonts: sem resposta".into()),
        Ok(r) => r,
    };
    let re = Regex::new(r"\bERROR\b").expect("regex");
    let mut erros: Vec<String> = r
        .stderr
        .lines()
        .filter(|l| re.is_match(l))
        .map(|l| l.trim().to_string())
        .collect();
    if r.code != 0 && erros.is_empty() {
        let msg = if r.stderr.is_empty() {
            &r.stdout
        } else {
            &r.stderr
        };
        erros.push(format!("wezterm ls-fonts rc {}: {}", r.code, msg.trim()));
    }
    Ok(erros)
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let path = e.path();
        let Ok(ft) = e.file_type() else {
            continue;
        };
        let is_dir = if ft.is_symlink() {
            path.is_dir()
        } else {
            ft.is_dir()
        };
        if is_dir {
            if ft.is_symlink() || e.file_name() == ".git" {
                continue;
            }
            walk(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn files_of(root: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    walk(Path::new(root), Path::new(root), &mut out);
    out
}

pub type Diff = (Vec<String>, Vec<String>, Vec<String>);

pub(crate) fn files_diff(src: &str, dst: &str) -> Diff {
    let a = files_of(src);
    let b = files_of(dst);
    let dif = a
        .intersection(&b)
        .filter(|rel| {
            std::fs::read(Path::new(src).join(rel)).ok()
                != std::fs::read(Path::new(dst).join(rel)).ok()
        })
        .cloned()
        .collect();
    (
        a.difference(&b).cloned().collect(),
        b.difference(&a).cloned().collect(),
        dif,
    )
}

pub(crate) fn sync_copy(src: &str, dst: &str) -> Res<Vec<String>> {
    let (so_src, _, dif) = files_diff(src, dst);
    let mut copiados: Vec<String> = so_src.into_iter().chain(dif).collect();
    copiados.sort();
    for rel in &copiados {
        let alvo = Path::new(dst).join(rel);
        if let Some(parent) = alvo.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(Path::new(src).join(rel), &alvo).map_err(|e| e.to_string())?;
    }
    Ok(copiados)
}

fn git(sys: &dyn Sys, repo: &str, args: &[&str]) -> Res<String> {
    let mut argv = vec!["git".to_string(), "-C".to_string(), repo.to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let joined = args.join(" ");
    match sys.run(&argv, TIMEOUT_S * 6) {
        Err(RunErr::NotFound) => Err("git não encontrado no PATH".into()),
        Err(RunErr::Timeout) => Err(format!("git {joined}: sem resposta")),
        Ok(r) if r.code != 0 => {
            let msg = if r.stderr.is_empty() {
                &r.stdout
            } else {
                &r.stderr
            };
            Err(format!("git {joined} (rc {}): {}", r.code, msg.trim()))
        }
        Ok(r) => Ok(r.stdout),
    }
}

pub(crate) struct GitState {
    pub sujos: Vec<String>,
    pub frente: i64,
    pub atras: i64,
}

pub(crate) fn git_state(sys: &dyn Sys, repo: &str) -> Res<GitState> {
    let sujos: Vec<String> = git(sys, repo, &["status", "--porcelain"])?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(String::from)
        .collect();
    let (mut frente, mut atras) = (0, 0);
    if let Ok(out) = git(
        sys,
        repo,
        &["rev-list", "--left-right", "--count", "HEAD...@{u}"],
    ) {
        let parts: Vec<&str> = out.split_whitespace().collect();
        if let [f, t] = parts[..] {
            if let (Ok(f), Ok(t)) = (f.parse(), t.parse()) {
                frente = f;
                atras = t;
            }
        }
    }
    Ok(GitState {
        sujos,
        frente,
        atras,
    })
}

fn confirm(sys: &dyn Sys, pergunta: &str) -> bool {
    sys.prompt(&format!("{pergunta} [s/N] "));
    match sys.stdin_line() {
        None => false,
        Some(l) => matches!(l.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes"),
    }
}

fn print_state(sys: &dyn Sys, st: &GitState) {
    for l in &st.sujos {
        sys.out(&format!("  {l}\n"));
    }
    sys.out(&format!(
        "git: {} alterado(s), {} commit(s) à frente, {} atrás da origem\n",
        st.sujos.len(),
        st.frente,
        st.atras
    ));
}

struct CfgArgs {
    config_dir: String,
    repo: String,
    config_file: Option<String>,
    push: bool,
}

fn cfg_parse(sys: &dyn Sys, action: &str, args: &[String]) -> Res<CfgArgs> {
    let (mut dir, mut repo, mut file, mut push) = (None, None, None, false);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (key, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (a, None),
        };
        let value = |i: &mut usize| -> Res<String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            *i += 1;
            args.get(*i).cloned().ok_or_else(usage_marker)
        };
        match key {
            "--config-dir" => dir = Some(value(&mut i)?),
            "--repo" => repo = Some(value(&mut i)?),
            "--config-file" if action == "check" => file = Some(value(&mut i)?),
            "--push" if action == "sync" && inline.is_none() => push = true,
            _ => return Err(usage_marker()),
        }
        i += 1;
    }
    let config_dir = match dir.filter(|d| !d.is_empty()) {
        Some(d) => abspath(&d),
        None => cfg_dir(sys),
    };
    let repo_raw = repo
        .filter(|r| !r.is_empty())
        .or_else(|| sys.env("WEZ_CFG_REPO").filter(|r| !r.is_empty()))
        .unwrap_or_else(|| config_dir.clone());
    Ok(CfgArgs {
        config_dir,
        repo: abspath(&repo_raw),
        config_file: file,
        push,
    })
}

fn cfg_check(sys: &dyn Sys, a: &CfgArgs) -> Res<i32> {
    let f = a
        .config_file
        .clone()
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| format!("{}/wezterm.lua", a.config_dir));
    let erros = config_errors(sys, &f)?;
    if !erros.is_empty() {
        sys.out(&format!("config partida: {f}\n"));
        for e in erros {
            sys.out(&format!("  {e}\n"));
        }
        return Ok(1);
    }
    sys.out(&format!("config ok: {f}\n"));
    Ok(0)
}

fn cfg_diff(sys: &dyn Sys, a: &CfgArgs) -> Res<i32> {
    if a.config_dir == a.repo {
        let st = git_state(sys, &a.repo)?;
        print_state(sys, &st);
        return Ok(i32::from(
            !st.sujos.is_empty() || st.frente != 0 || st.atras != 0,
        ));
    }
    let (so_cfg, so_repo, dif) = files_diff(&a.config_dir, &a.repo);
    for (marca, lista) in [("+", &so_cfg), ("-", &so_repo), ("~", &dif)] {
        for rel in lista {
            sys.out(&format!("{marca} {rel}\n"));
        }
    }
    if so_cfg.is_empty() && so_repo.is_empty() && dif.is_empty() {
        sys.out("config e repo iguais\n");
        return Ok(0);
    }
    Ok(1)
}

fn cfg_sync(sys: &dyn Sys, a: &CfgArgs) -> Res<i32> {
    if a.config_dir != a.repo {
        let copiados = sync_copy(&a.config_dir, &a.repo)?;
        for rel in &copiados {
            sys.out(&format!("copiado {rel}\n"));
        }
        sys.out(&format!(
            "{} ficheiro(s) copiado(s) para {}\n",
            copiados.len(),
            a.repo
        ));
    }
    let st = git_state(sys, &a.repo)?;
    print_state(sys, &st);
    if !a.push {
        return Ok(0);
    }
    if !st.sujos.is_empty() {
        sys.err("há alterações por commitar: commit no repo antes do push\n");
        return Ok(1);
    }
    if st.frente == 0 {
        sys.out("nada para enviar\n");
        return Ok(0);
    }
    let log = git(sys, &a.repo, &["log", "--oneline", "@{u}..HEAD"])?;
    sys.out(&format!("{}\n", log.trim_end()));
    if !confirm(
        sys,
        &format!("git push de {} commit(s) em {}?", st.frente, a.repo),
    ) {
        sys.out("push cancelado\n");
        return Ok(1);
    }
    git(sys, &a.repo, &["push"])?;
    sys.out("push feito\n");
    Ok(0)
}

const LAYOUT_DIRS: [&str; 4] = ["right", "left", "top", "bottom"];

struct Split {
    de: String,
    dir: String,
    percent: i64,
}

struct LayoutPane {
    nome: String,
    cwd: Option<String>,
    cmd: Vec<String>,
    split: Option<Split>,
}

pub(crate) struct Layout {
    titulo: String,
    descricao: String,
    janela_nova: bool,
    paineis: Vec<LayoutPane>,
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

fn layouts_dir(sys: &dyn Sys) -> String {
    match sys.env("WEZ_LAYOUTS_DIR").filter(|v| !v.is_empty()) {
        Some(d) => abspath(&d),
        None => {
            let local = abspath("scripts/wez-layouts");
            if Path::new(&local).is_dir() {
                local
            } else {
                let base = sys.exe_dir().unwrap_or_else(|| ".".into());
                abspath(&format!("{base}/wez-layouts"))
            }
        }
    }
}

fn validate_split(split: Option<&Value>, vistos: &[String], onde: &str) -> Res<Option<Split>> {
    let given = split.filter(|v| truthy(v));
    if vistos.is_empty() {
        if given.is_some() {
            return Err(format!("{onde}: o primeiro painel não leva 'split'"));
        }
        return Ok(None);
    }
    let empty = serde_json::Map::new();
    let obj = given.and_then(Value::as_object).unwrap_or(&empty);
    let de_v = obj.get("de");
    let de = match de_v {
        None => vistos[vistos.len() - 1].clone(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => {
            return Err(format!(
                "{onde}: 'de' = '{}' não é um painel anterior",
                py_str(other)
            ))
        }
    };
    if !vistos.contains(&de) {
        return Err(format!("{onde}: 'de' = '{de}' não é um painel anterior"));
    }
    let dir = match obj.get("dir") {
        None => "right".to_string(),
        Some(Value::String(s)) if LAYOUT_DIRS.contains(&s.as_str()) => s.clone(),
        Some(_) => {
            return Err(format!(
                "{onde}: 'dir' tem de ser um de {}",
                LAYOUT_DIRS.join(", ")
            ))
        }
    };
    let percent = match obj.get("percent") {
        None => 50,
        Some(v) => match v.as_i64() {
            Some(n) if (1..=99).contains(&n) && !v.is_boolean() => n,
            _ => return Err(format!("{onde}: 'percent' tem de ser inteiro entre 1 e 99")),
        },
    };
    Ok(Some(Split { de, dir, percent }))
}

pub(crate) fn validate_layout(data: &Value, nome: &str) -> Res<Layout> {
    let Some(obj) = data.as_object() else {
        return Err(format!("{nome}: o layout tem de ser um objeto JSON"));
    };
    let list = match obj.get("paineis").and_then(Value::as_array) {
        Some(l) if !l.is_empty() => l,
        _ => return Err(format!("{nome}: 'paineis' tem de ser uma lista não vazia")),
    };
    let mut vistos: Vec<String> = vec![];
    let mut out = vec![];
    for (i, p) in list.iter().enumerate() {
        let onde = format!("{nome}: painel {}", i + 1);
        let pn = p
            .get("nome")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{onde}: falta 'nome'"))?
            .to_string();
        if vistos.contains(&pn) {
            return Err(format!("{onde}: nome repetido '{pn}'"));
        }
        let cmd_err = || format!("{onde}: 'cmd' tem de ser texto ou lista de textos");
        let cmd: Vec<String> = match p.get("cmd") {
            None => vec![],
            Some(v) if !truthy(v) => vec![],
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(a)) => a
                .iter()
                .map(|x| x.as_str().map(str::to_string).ok_or_else(cmd_err))
                .collect::<Res<Vec<_>>>()?,
            Some(_) => return Err(cmd_err()),
        };
        let cwd = match p.get("cwd") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => return Err(format!("{onde}: 'cwd' tem de ser texto")),
        };
        let split = validate_split(p.get("split"), &vistos, &onde)?;
        vistos.push(pn.clone());
        out.push(LayoutPane {
            nome: pn,
            cwd,
            cmd,
            split,
        });
    }
    let titulo = obj
        .get("titulo")
        .filter(|v| truthy(v))
        .map(py_str)
        .unwrap_or_else(|| nome.to_string());
    let descricao = obj.get("descricao").map(py_str).unwrap_or_default();
    let janela_nova = obj.get("janela_nova").map(truthy).unwrap_or(false);
    Ok(Layout {
        titulo,
        descricao,
        janela_nova,
        paineis: out,
    })
}

fn load_layout(sys: &dyn Sys, nome: &str) -> Res<Layout> {
    let pasta = layouts_dir(sys);
    let re = Regex::new(r"^[\w.-]+$").expect("static regex");
    if !re.is_match(nome) {
        return Err(format!("nome de layout inválido: {}", py_repr(nome)));
    }
    let f = format!("{pasta}/{nome}.json");
    let raw = match std::fs::read(&f) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "layout '{nome}' não existe em {pasta} (ver `wez layout ls`)"
            ))
        }
        Err(e) => return Err(format!("{f}: {e}")),
    };
    let data: Value =
        serde_json::from_slice(&raw).map_err(|e| format!("{f}: JSON inválido: {e}"))?;
    validate_layout(&data, nome)
}

fn list_layouts(sys: &dyn Sys) -> Vec<String> {
    let pasta = layouts_dir(sys);
    let Ok(rd) = std::fs::read_dir(&pasta) else {
        return vec![];
    };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
        .collect();
    names.sort();
    names
}

fn expand(sys: &dyn Sys, c: &str) -> String {
    let mut s = c.to_string();
    if s == "~" || s.starts_with("~/") {
        if let Some(home) = sys.env("HOME") {
            s = format!("{home}{}", &s[1..]);
        }
    }
    let re = Regex::new(r"\$(\w+|\{[^}]*\})").expect("static regex");
    re.replace_all(&s, |c: &regex::Captures| {
        let raw = &c[1];
        let key = raw.trim_start_matches('{').trim_end_matches('}');
        sys.env(key).unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

fn pane_id_out(out: &str, acao: &str) -> Res<String> {
    let pid = out.trim();
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("{acao} não devolveu um id: {}", py_repr(pid)));
    }
    Ok(pid.to_string())
}

fn open_layout(sys: &dyn Sys, lay: &Layout) -> Res<Vec<(String, String)>> {
    let mut ids: Vec<(String, String)> = vec![];
    for p in &lay.paineis {
        let mut extra: Vec<String> = vec![];
        if let Some(cwd) = p.cwd.as_ref().filter(|c| !c.is_empty()) {
            extra.push("--cwd".into());
            extra.push(expand(sys, cwd));
        }
        if !p.cmd.is_empty() {
            extra.push("--".into());
            extra.extend(p.cmd.iter().cloned());
        }
        let mut cmd: Vec<String> = vec![];
        let (acao, nome) = match &p.split {
            None => {
                cmd.push("spawn".into());
                if lay.janela_nova {
                    cmd.push("--new-window".into());
                }
                cmd.extend(extra);
                ("spawn", &p.nome)
            }
            Some(s) => {
                let target = ids
                    .iter()
                    .find(|(n, _)| *n == s.de)
                    .map(|(_, id)| id.clone())
                    .ok_or_else(|| format!("'de' = '{}' não é um painel anterior", s.de))?;
                cmd.extend(
                    ["split-pane", "--pane-id", &target]
                        .iter()
                        .map(|x| x.to_string()),
                );
                cmd.push(format!("--{}", s.dir));
                cmd.push("--percent".into());
                cmd.push(s.percent.to_string());
                cmd.extend(extra);
                ("split-pane", &p.nome)
            }
        };
        let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
        let id = pane_id_out(&run_cli(sys, &refs)?, acao)?;
        if p.split.is_none() {
            run_cli(sys, &["set-tab-title", "--pane-id", &id, &lay.titulo])?;
        }
        ids.push((nome.clone(), id));
    }
    Ok(ids)
}

fn layout_ls(sys: &dyn Sys) -> Res<i32> {
    let nomes = list_layouts(sys);
    if nomes.is_empty() {
        sys.out(&format!("sem layouts em {}\n", layouts_dir(sys)));
    }
    for n in nomes {
        match load_layout(sys, &n) {
            Ok(lay) => sys.out(&format!(
                "{}  {} painéis  {}\n",
                pad(&n, 16),
                lay.paineis.len(),
                lay.descricao
            )),
            Err(e) => sys.out(&format!("{}  INVÁLIDO: {e}\n", pad(&n, 16))),
        }
    }
    Ok(0)
}

fn layout_open(sys: &dyn Sys, nome: &str) -> Res<i32> {
    let ids = open_layout(sys, &load_layout(sys, nome)?)?;
    for (n, pid) in ids {
        sys.out(&format!("{pid:>4}  {n}\n"));
    }
    Ok(0)
}

fn layout(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    match args {
        [a] if a == "ls" => layout_ls(sys),
        [a, nome] if a == "open" && !(nome.starts_with('-') && nome.len() > 1) => {
            layout_open(sys, nome)
        }
        _ => Err(usage_marker()),
    }
}

fn cfg(sys: &dyn Sys, args: &[String]) -> Res<i32> {
    let action = args.first().map(String::as_str).ok_or_else(usage_marker)?;
    if !matches!(action, "check" | "diff" | "sync") {
        return Err(usage_marker());
    }
    let a = cfg_parse(sys, action, &args[1..])?;
    match action {
        "check" => cfg_check(sys, &a),
        "diff" => cfg_diff(sys, &a),
        _ => cfg_sync(sys, &a),
    }
}

pub fn run_with(sys: &dyn Sys, args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        sys.out(HELP);
        return 0;
    };
    if cmd == "-h" || cmd == "--help" {
        sys.out(HELP);
        return 0;
    }
    let rest = &args[1..];
    let res = match cmd {
        "pane" => pane(sys, rest),
        "send" => send(sys, rest),
        "read" => read(sys, rest),
        "layout" => layout(sys, rest),
        "cfg" => cfg(sys, rest),
        _ => Err(usage_marker()),
    };
    match res {
        Ok(rc) => rc,
        Err(e) if e == USAGE_MARK => {
            sys.err("uso: kf wez <pane|send|read|layout|cfg> [args...] (kf wez --help)\n");
            2
        }
        Err(e) => {
            sys.err(&format!("wez {cmd}: {e}\n"));
            1
        }
    }
}

pub fn run(args: &[String]) -> u8 {
    run_with(&RealSys, args) as u8
}
