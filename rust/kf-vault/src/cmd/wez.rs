use std::io::{Read, Write};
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
}

pub struct RealSys;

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
            let msg = if r.stderr.is_empty() { &r.stdout } else { &r.stderr };
            Err(format!(
                "wezterm cli {joined} (rc {}): {}",
                r.code,
                msg.trim()
            ))
        }
        Ok(r) => Ok(r.stdout),
    }
}

pub fn list_panes(sys: &dyn Sys) -> Res<Vec<Value>> {
    let out = run_cli(sys, &["list", "--format", "json"])?;
    let data: Value = serde_json::from_str(&out)
        .map_err(|e| format!("output de list não é JSON válido: {e}"))?;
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
    let tests: [fn(&str, &str) -> bool; 3] = [
        |x, n| x == n,
        |x, n| x.starts_with(n),
        |x, n| x.contains(n),
    ];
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
                        hits.contains(&id).then(|| format!("{id}={}", field(p, campo)))
                    })
                    .collect();
                return Err(format!("nome '{alvo}' ambíguo: {}", cand.join(", ")));
            }
        }
    }
    Err(format!("painel '{alvo}' não encontrado (ver `wez pane ls`)"))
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
        let ativo = if r["ativo"] == Value::Bool(true) { "*" } else { " " };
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
    run_cli(sys, &["send-text", "--no-paste", "--pane-id", &id.to_string(), &t])?;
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
        &["get-text", "--pane-id", &id.to_string(), "--start-line", &(-lines).to_string()],
    )?;
    let mut ls: Vec<&str> = out.lines().map(str::trim_end).collect();
    while ls.last().is_some_and(|l| l.is_empty()) {
        ls.pop();
    }
    let keep = ls.len().saturating_sub(lines as usize);
    sys.out(&format!("{}\n", ls[keep..].join("\n")));
    Ok(0)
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
