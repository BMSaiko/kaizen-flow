use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

pub const SEND_DELAY: f64 = 5.0;
pub const SEND_GAP: f64 = 2.0;
pub const ENTER_GAP: f64 = 0.5;
pub const ENTER_TRIES: usize = 3;
pub const ENTER_SETTLE: f64 = 6.0;
pub const PROMPT_STEP: f64 = 2.0;
pub const PROMPT_WAIT: f64 = 30.0;
pub const IDLE_TIMEOUT: f64 = 180.0;
pub const CLI_TIMEOUT: u64 = 10;
pub const BUSY: [&str; 2] = ["esc to interrupt", "Enter to select"];

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffError(pub String);

impl std::fmt::Display for HandoffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

pub type Res<T> = Result<T, HandoffError>;

pub fn err<T>(msg: impl Into<String>) -> Res<T> {
    Err(HandoffError(msg.into()))
}

pub trait Io {
    fn run(&mut self, argv: &[String], env: &[(String, String)]) -> Res<String>;
    fn sleep(&mut self, secs: f64);
}

pub(crate) fn with_no_auto_start(argv: &[String]) -> Vec<String> {
    let mut argv = argv.to_vec();
    if argv.len() >= 2
        && argv[0] == "wezterm"
        && argv[1] == "cli"
        && !argv.iter().any(|a| a == "--no-auto-start")
    {
        argv.insert(2, "--no-auto-start".to_string());
    }
    argv
}

pub(crate) fn timeout_msg(argv: &[String]) -> String {
    format!(
        "{} não respondeu em {}s",
        argv[..argv.len().min(3)].join(" "),
        CLI_TIMEOUT
    )
}

pub(crate) fn inaccessible_msg(argv: &[String], rc: i32) -> String {
    format!(
        "{} inacessível ({}, rc={}): abre a sessão nova à mão com o /michi impresso",
        argv[0],
        argv[..argv.len().min(4)].join(" "),
        rc
    )
}

pub(crate) fn failure_msg(prog: &str, rc: i32) -> String {
    format!("{prog} falhou (rc={rc})")
}

pub(crate) struct RealIo;

impl Io for RealIo {
    fn run(&mut self, argv: &[String], env: &[(String, String)]) -> Res<String> {
        let cli = matches!(
            argv.first().map(String::as_str),
            Some("wezterm" | "tmux" | "herdr")
        );
        let argv = with_no_auto_start(argv);
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in env {
            if v.is_empty() {
                cmd.env_remove(k);
            } else {
                cmd.env(k, v);
            }
        }
        let mut child = cmd
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| HandoffError(format!("{}: {e}", argv[0])))?;
        let mut stdout = child.stdout.take();
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(s) = stdout.as_mut() {
                let _ = std::io::Read::read_to_end(s, &mut buf);
            }
            buf
        });
        let limit = Duration::from_secs(CLI_TIMEOUT);
        let start = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => {
                    if cli && start.elapsed() > limit {
                        let _ = child.kill();
                        let _ = child.wait();
                        return err(timeout_msg(&argv));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return err(e.to_string()),
            }
        };
        let out = reader.join().unwrap_or_default();
        if !status.success() {
            if !cli {
                return err(failure_msg(&argv[0], status.code().unwrap_or(-1)));
            }
            return err(inaccessible_msg(&argv, status.code().unwrap_or(-1)));
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn sleep(&mut self, secs: f64) {
        std::thread::sleep(Duration::from_secs_f64(secs.max(0.0)));
    }
}

pub(crate) fn pane_env_name(backend: Option<&str>) -> &'static str {
    match backend {
        Some("herdr") => "HERDR_PANE_ID",
        Some("tmux") => "TMUX_PANE",
        _ => "WEZTERM_PANE",
    }
}

pub fn pane_id(env: &HashMap<String, String>, backend: Option<&str>) -> Res<String> {
    let name = pane_env_name(backend);
    match env.get(name) {
        Some(v) if !v.is_empty() => Ok(v.clone()),
        _ => err(format!(
            "{name} não definido: o Claude Code não está a correr num painel do {}",
            backend.unwrap_or("WezTerm")
        )),
    }
}

pub(crate) fn process_env() -> HashMap<String, String> {
    std::env::vars().collect()
}

fn control_chars(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\r' | '\n' | '\x1b'))
}

fn s(v: &str) -> String {
    v.to_string()
}

pub(crate) fn send_argv(pane: &str, text: &str) -> Res<Vec<String>> {
    if control_chars(text) {
        return err("texto com caracteres de controlo");
    }
    Ok(vec![
        s("wezterm"),
        s("cli"),
        s("send-text"),
        s("--pane-id"),
        s(pane),
        s("--no-paste"),
        s(text),
    ])
}

pub(crate) fn enter_argv(pane: &str) -> Vec<String> {
    vec![
        s("wezterm"),
        s("cli"),
        s("send-text"),
        s("--pane-id"),
        s(pane),
        s("--no-paste"),
        s("\r"),
    ]
}

pub(crate) fn tmux_send_argv(pane: &str, text: &str) -> Res<Vec<String>> {
    if control_chars(text) {
        return err("texto com caracteres de controlo");
    }
    Ok(vec![
        s("tmux"),
        s("send-keys"),
        s("-t"),
        s(pane),
        s("-l"),
        s(text),
    ])
}

pub(crate) fn tmux_enter_argv(pane: &str) -> Vec<String> {
    vec![s("tmux"), s("send-keys"), s("-t"), s(pane), s("Enter")]
}

pub(crate) fn herdr_send_argv(pane: &str, text: &str) -> Res<Vec<String>> {
    if control_chars(text) {
        return err("texto com caracteres de controlo");
    }
    Ok(vec![
        s("herdr"),
        s("pane"),
        s("send-text"),
        s(pane),
        s(text),
    ])
}

pub(crate) fn herdr_enter_argv(pane: &str) -> Vec<String> {
    vec![s("herdr"), s("pane"), s("send-keys"), s(pane), s("Enter")]
}

pub(crate) fn text_argv(backend: &str, pane: &str, text: &str) -> Res<Vec<String>> {
    match backend {
        "wezterm" => send_argv(pane, text),
        "tmux" => tmux_send_argv(pane, text),
        "herdr" => herdr_send_argv(pane, text),
        other => err(format!("backend '{other}' não envia para painéis")),
    }
}

pub(crate) fn key_argv(backend: &str, pane: &str) -> Res<Vec<String>> {
    match backend {
        "wezterm" => Ok(enter_argv(pane)),
        "tmux" => Ok(tmux_enter_argv(pane)),
        "herdr" => Ok(herdr_enter_argv(pane)),
        other => err(format!("backend '{other}' não envia para painéis")),
    }
}

pub(crate) fn clear_argv(backend: &str, pane: &str) -> Vec<String> {
    match backend {
        "herdr" => vec![s("herdr"), s("pane"), s("send-keys"), s(pane), s("ctrl+u")],
        "tmux" => vec![s("tmux"), s("send-keys"), s("-t"), s(pane), s("C-u")],
        _ => vec![
            s("wezterm"),
            s("cli"),
            s("send-text"),
            s("--pane-id"),
            s(pane),
            s("--no-paste"),
            s("\x15"),
        ],
    }
}

pub(crate) fn detect_backend(env: &HashMap<String, String>) -> (String, Option<String>) {
    for (name, backend) in [
        ("HERDR_PANE_ID", "herdr"),
        ("WEZTERM_PANE", "wezterm"),
        ("TMUX_PANE", "tmux"),
    ] {
        if let Some(v) = env.get(name) {
            if !v.is_empty() {
                return (s(backend), Some(v.clone()));
            }
        }
    }
    (s("clipboard"), None)
}

pub(crate) fn pane_agent(env: &HashMap<String, String>) -> &'static str {
    match env.get("PI_CODING_AGENT") {
        Some(v) if !v.is_empty() => "pi",
        _ => "claude",
    }
}

fn placeholder() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"^Try "[^"]*"$"#).unwrap())
}

fn prompt_lines(screen: &str) -> Vec<&str> {
    screen
        .lines()
        .filter(|l| l.trim_start().starts_with('❯'))
        .collect()
}

pub(crate) fn prompt_has_text(screen: &str) -> bool {
    let lines = prompt_lines(screen);
    let Some(last) = lines.last() else {
        return false;
    };
    let rest = last.trim_start().strip_prefix('❯').unwrap_or("").trim();
    !rest.is_empty() && !placeholder().is_match(rest)
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect()
}

pub(crate) fn text_arrived(screen: &str, text: &str) -> bool {
    if prompt_has_text(screen) {
        return true;
    }
    let all: Vec<char> = squash(text).chars().collect();
    let tail: String = all[all.len().saturating_sub(24)..].iter().collect();
    !tail.is_empty() && squash(screen).contains(&tail)
}

fn dim_span() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?m)\x1b\[2m.*?(?:\x1b\[0m|\x1b\[22m|$)").unwrap())
}

fn ansi() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\x1b\[[0-9;:?]*[A-Za-z]").unwrap())
}

pub(crate) fn strip_ghost(text: &str) -> String {
    let without_dim = dim_span().replace_all(text, "");
    ansi().replace_all(&without_dim, "").into_owned()
}

pub(crate) fn read_screen(io: &mut dyn Io, backend: &str, pane: &str) -> Res<String> {
    let argv = match backend {
        "wezterm" => vec![
            s("wezterm"),
            s("cli"),
            s("get-text"),
            s("--pane-id"),
            s(pane),
        ],
        "herdr" => vec![
            s("herdr"),
            s("pane"),
            s("read"),
            s(pane),
            s("--source"),
            s("visible"),
            s("--ansi"),
        ],
        _ => vec![s("tmux"), s("capture-pane"), s("-p"), s("-t"), s(pane)],
    };
    let out = io.run(&argv, &[])?;
    Ok(if backend == "herdr" {
        strip_ghost(&out)
    } else {
        out
    })
}

pub(crate) fn clear_prompt(io: &mut dyn Io, pane: &str, backend: &str) -> Res<()> {
    io.run(&clear_argv(backend, pane), &[]).map(|_| ())
}

pub(crate) fn check_prompt(
    io: &mut dyn Io,
    pane: &str,
    backend: &str,
    wait: f64,
    clear: bool,
) -> Res<()> {
    let mut waited = 0.0;
    let mut cleared = false;
    loop {
        let screen = read_screen(io, backend, pane)?;
        if !prompt_has_text(&screen) {
            return Ok(());
        }
        if waited >= wait {
            if clear && !cleared {
                clear_prompt(io, pane, backend)?;
                cleared = true;
                io.sleep(PROMPT_STEP);
                continue;
            }
            let last = prompt_lines(&screen)
                .last()
                .map(|l| l.trim().chars().take(80).collect::<String>())
                .unwrap_or_default();
            return err(format!(
                "o prompt do painel {pane} tem texto por enviar ({last:?}): handoff abortado para não o corromper"
            ));
        }
        io.sleep(PROMPT_STEP);
        waited += PROMPT_STEP;
    }
}

pub(crate) fn wait_idle(io: &mut dyn Io, backend: &str, pane: &str, timeout: f64) -> Res<()> {
    let mut waited = 0.0;
    while waited < timeout {
        let screen = read_screen(io, backend, pane)?;
        if !BUSY.iter().any(|m| screen.contains(m)) {
            return Ok(());
        }
        io.sleep(PROMPT_STEP);
        waited += PROMPT_STEP;
    }
    Ok(())
}

pub struct Timing {
    pub delay: f64,
    pub gap: f64,
    pub enter_gap: f64,
    pub settle: f64,
    pub tries: usize,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            delay: SEND_DELAY,
            gap: SEND_GAP,
            enter_gap: ENTER_GAP,
            settle: ENTER_SETTLE,
            tries: ENTER_TRIES,
        }
    }
}

pub fn send_confirmed(
    io: &mut dyn Io,
    backend: &str,
    pane: &str,
    text: &str,
    t: &Timing,
    clear: bool,
) -> Res<()> {
    let mut arrived = false;
    let mut read_failed = false;
    for attempt in 0..t.tries {
        if attempt == 0 || !read_failed {
            if attempt > 0 && clear {
                io.run(&clear_argv(backend, pane), &[])?;
                io.sleep(t.enter_gap);
            }
            io.run(&text_argv(backend, pane, text)?, &[])?;
            io.sleep(t.enter_gap);
        }
        let screen = match read_screen(io, backend, pane) {
            Ok(screen) => screen,
            Err(_) => {
                read_failed = true;
                io.sleep(t.settle);
                continue;
            }
        };
        read_failed = false;
        if text_arrived(&screen, text) {
            arrived = true;
            break;
        }
        io.sleep(t.settle);
    }
    if !arrived {
        return err(format!(
            "painel {pane}: o texto {text:?} não chegou ao prompt"
        ));
    }
    let mut last_read_err: Option<String> = None;
    for _ in 0..t.tries {
        io.sleep(t.enter_gap);
        io.run(&key_argv(backend, pane)?, &[])?;
        io.sleep(t.settle);
        let screen = match read_screen(io, backend, pane) {
            Ok(screen) => {
                last_read_err = None;
                screen
            }
            Err(e) => {
                last_read_err = Some(e.0);
                continue;
            }
        };
        if !prompt_has_text(&screen) {
            return Ok(());
        }
    }
    match last_read_err {
        Some(e) => err(format!(
            "painel {pane}: o Enter não submeteu {text:?} (última leitura: {e})"
        )),
        None => err(format!("painel {pane}: o Enter não submeteu {text:?}")),
    }
}

pub(crate) enum Inspect {
    None,
    CheckPrompt,
    ClearPrompt,
}

pub(crate) fn send_commands(
    io: &mut dyn Io,
    lines: &[String],
    pane: &str,
    backend: &str,
    t: &Timing,
    inspect: &Inspect,
    confirm: bool,
) -> Res<()> {
    text_argv(backend, pane, "")?;
    io.sleep(t.delay);
    if confirm {
        wait_idle(io, backend, pane, IDLE_TIMEOUT)?;
    }
    match inspect {
        Inspect::None => {}
        Inspect::CheckPrompt => check_prompt(io, pane, backend, PROMPT_WAIT, false)?,
        Inspect::ClearPrompt => clear_prompt(io, pane, backend)?,
    }
    for (n, text) in lines.iter().enumerate() {
        if n > 0 {
            io.sleep(t.gap);
        }
        if confirm {
            send_confirmed(io, backend, pane, text, t, true)?;
        } else {
            io.run(&text_argv(backend, pane, text)?, &[])?;
            io.sleep(t.enter_gap);
            io.run(&key_argv(backend, pane)?, &[])?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn consume_file(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8(bytes)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::remove_file(path)?;
    Ok(text)
}

pub fn quote(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if a.is_empty() || a.contains([' ', '\t', '"']) {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub const LOCK_TTL: f64 = 30.0;

pub(crate) fn socket_dir(env: &HashMap<String, String>) -> std::path::PathBuf {
    let home = env
        .get("USERPROFILE")
        .filter(|v| !v.is_empty())
        .or_else(|| env.get("HOME").filter(|v| !v.is_empty()))
        .cloned()
        .unwrap_or_else(|| std::env::var("HOME").unwrap_or_default());
    Path::new(&home)
        .join(".local")
        .join("share")
        .join("wezterm")
}

fn list_panes(io: &mut dyn Io, env: &[(String, String)]) -> Res<Vec<String>> {
    let argv = vec![s("wezterm"), s("cli"), s("list"), s("--format"), s("json")];
    let out = io.run(&argv, env)?;
    let json = crate::json::parse(&out).map_err(HandoffError)?;
    let items = json
        .as_arr()
        .ok_or_else(|| HandoffError("lista de painéis inválida".into()))?;
    Ok(items
        .iter()
        .map(|p| match p.get("pane_id") {
            Some(crate::json::Json::Int(n)) => n.to_string(),
            Some(crate::json::Json::Str(v)) => v.clone(),
            _ => String::new(),
        })
        .collect())
}

fn sockets_by_recency(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<(std::time::SystemTime, String)> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("gui-sock-"))
        .filter_map(|e| {
            Some((
                e.metadata().ok()?.modified().ok()?,
                e.path().to_string_lossy().into_owned(),
            ))
        })
        .collect();
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

pub(crate) fn live_socket(
    env: &HashMap<String, String>,
    io: &mut dyn Io,
    sockets: Option<Vec<String>>,
) -> Option<String> {
    let current = env.get("WEZTERM_UNIX_SOCKET").cloned().unwrap_or_default();
    let sockets = sockets.unwrap_or_else(|| sockets_by_recency(&socket_dir(env)));
    let mut candidates: Vec<String> = if !current.is_empty() || sockets.is_empty() {
        vec![current.clone()]
    } else {
        vec![String::new()]
    };
    candidates.extend(sockets.into_iter().filter(|x| *x != current));
    for sock in candidates {
        let over = vec![(s("WEZTERM_UNIX_SOCKET"), sock.clone())];
        if list_panes(io, &over).is_ok() {
            return Some(sock);
        }
    }
    None
}

pub(crate) fn socket_env(sock: &str) -> Vec<(String, String)> {
    if sock.is_empty() {
        vec![]
    } else {
        vec![(s("WEZTERM_UNIX_SOCKET"), s(sock))]
    }
}

pub(crate) fn pane_exists(
    io: &mut dyn Io,
    pane: &str,
    env: &[(String, String)],
    resume: Option<&str>,
) -> Res<()> {
    if list_panes(io, env)?.iter().any(|p| p == pane) {
        return Ok(());
    }
    let hint = resume
        .map(|r| format!(": retoma à mão numa sessão nova com `kf handoff --consume \"{r}\"`"))
        .unwrap_or_default();
    err(format!(
        "painel {pane} não existe no WezTerm (janela fechada?){hint}"
    ))
}

pub(crate) fn copy_text(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tools: [(&str, &[&str]); 4] = [
        ("clip", &[]),
        ("pbcopy", &[]),
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
    ];
    for (tool, args) in tools {
        let Ok(mut child) = Command::new(tool)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        let payload: Vec<u8> = if tool == "clip" {
            text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
        } else {
            text.as_bytes().to_vec()
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&payload);
        }
        if child.wait().map(|st| st.success()).unwrap_or(false) {
            return Ok(());
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "nenhuma ferramenta de área de transferência",
    ))
}

pub(crate) fn lock_path(tmp: &Path, pane: &str) -> std::path::PathBuf {
    let safe: String = pane
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    tmp.join(format!("handoff-{safe}.lock"))
}

pub(crate) fn claim_lock(tmp: &Path, pane: &str, now: f64) -> Res<()> {
    let lock = lock_path(tmp, pane);
    if let Ok(meta) = std::fs::metadata(&lock) {
        let m = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        if now - m < LOCK_TTL {
            return err("já há um envio em curso para este painel: handoff duplicado ignorado");
        }
    }
    std::fs::write(&lock, std::process::id().to_string()).map_err(|e| HandoffError(e.to_string()))
}

pub(crate) fn launch_detached(args: &[String], env: &[(String, String)]) -> Res<Vec<String>> {
    launch_detached_sub("handoff", args, env)
}

pub(crate) fn launch_detached_sub(
    sub: &str,
    args: &[String],
    env: &[(String, String)],
) -> Res<Vec<String>> {
    use std::os::unix::process::CommandExt;
    let tmp = std::env::temp_dir();
    if let Some(i) = args.iter().position(|a| a == "--pane") {
        if let Some(pane) = args.get(i + 1) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            claim_lock(&tmp, pane, now)?;
        }
    }
    let exe = std::env::current_exe().map_err(|e| HandoffError(e.to_string()))?;
    let mut argv = vec![exe.to_string_lossy().into_owned(), s(sub)];
    argv.extend(args.iter().cloned());
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(tmp.join("handoff-send.log"))
        .map_err(|e| HandoffError(e.to_string()))?;
    {
        use std::io::Write;
        let _ = writeln!(log, "--- {}", argv.join(" "));
    }
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0);
    for (k, v) in env {
        if v.is_empty() {
            cmd.env_remove(k);
        } else {
            cmd.env(k, v);
        }
    }
    cmd.spawn()
        .map_err(|e| HandoffError(format!("{}: {e}", argv[0])))?;
    Ok(argv)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct Fake {
        pub calls: Vec<Vec<String>>,
        pub sleeps: Vec<f64>,
        pub screens: Vec<String>,
    }

    impl Fake {
        pub fn new(screens: &[&str]) -> Fake {
            Fake {
                calls: vec![],
                sleeps: vec![],
                screens: screens.iter().map(|x| x.to_string()).collect(),
            }
        }
    }

    impl Io for Fake {
        fn run(&mut self, argv: &[String], _env: &[(String, String)]) -> Res<String> {
            self.calls.push(argv.to_vec());
            let reads = argv
                .iter()
                .any(|a| a == "get-text" || a == "capture-pane" || a == "read");
            if reads {
                if self.screens.len() > 1 {
                    return Ok(self.screens.remove(0));
                }
                return Ok(self.screens.first().cloned().unwrap_or_default());
            }
            Ok(String::new())
        }
        fn sleep(&mut self, secs: f64) {
            self.sleeps.push(secs);
        }
    }

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    struct SockIo {
        alive: Vec<String>,
    }

    impl Io for SockIo {
        fn run(&mut self, _argv: &[String], env: &[(String, String)]) -> Res<String> {
            let sock = env
                .iter()
                .find(|(k, _)| k == "WEZTERM_UNIX_SOCKET")
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            if self.alive.contains(&sock) {
                Ok("[{\"pane_id\": 0}]".to_string())
            } else {
                Err(HandoffError("inacessível".into()))
            }
        }
        fn sleep(&mut self, _secs: f64) {}
    }

    #[test]
    fn live_socket_dead_current_picks_most_recent_live() {
        let dead = "/s/gui-sock-1".to_string();
        let older = "/s/gui-sock-2".to_string();
        let newer = "/s/gui-sock-3".to_string();
        let e = env(&[("WEZTERM_UNIX_SOCKET", &dead)]);
        let mut io = SockIo {
            alive: vec![older.clone(), newer.clone()],
        };
        let got = live_socket(
            &e,
            &mut io,
            Some(vec![newer.clone(), older.clone(), dead.clone()]),
        );
        assert_eq!(got, Some(newer));
        let mut none = SockIo { alive: vec![] };
        assert_eq!(live_socket(&e, &mut none, Some(vec![older])), None);
        let mut cur = SockIo {
            alive: vec![dead.clone()],
        };
        assert_eq!(live_socket(&e, &mut cur, Some(vec![])), Some(dead));
    }

    #[test]
    fn argv_per_backend() {
        assert_eq!(
            send_argv("3", "hi").unwrap(),
            [
                "wezterm",
                "cli",
                "send-text",
                "--pane-id",
                "3",
                "--no-paste",
                "hi"
            ]
        );
        assert_eq!(enter_argv("3").last().unwrap(), "\r");
        assert_eq!(
            tmux_send_argv("%1", "hi").unwrap(),
            ["tmux", "send-keys", "-t", "%1", "-l", "hi"]
        );
        assert_eq!(
            tmux_enter_argv("%1"),
            ["tmux", "send-keys", "-t", "%1", "Enter"]
        );
        assert_eq!(
            herdr_send_argv("p1", "hi").unwrap(),
            ["herdr", "pane", "send-text", "p1", "hi"]
        );
        assert_eq!(
            herdr_enter_argv("p1"),
            ["herdr", "pane", "send-keys", "p1", "Enter"]
        );
        assert_eq!(clear_argv("herdr", "p1").last().unwrap(), "ctrl+u");
        assert_eq!(clear_argv("wezterm", "3").last().unwrap(), "\x15");
    }

    #[test]
    fn rejects_control_chars_and_unknown_backend() {
        assert!(send_argv("3", "a\nb").is_err());
        assert!(tmux_send_argv("3", "a\x1bb").is_err());
        assert!(herdr_send_argv("3", "a\rb").is_err());
        assert!(text_argv("clipboard", "3", "x").is_err());
        assert!(key_argv("clipboard", "3").is_err());
    }

    #[test]
    fn detects_backend_in_priority_order() {
        assert_eq!(
            detect_backend(&env(&[("HERDR_PANE_ID", "h"), ("WEZTERM_PANE", "w")])),
            ("herdr".into(), Some("h".into()))
        );
        assert_eq!(
            detect_backend(&env(&[("WEZTERM_PANE", "w"), ("TMUX_PANE", "t")])),
            ("wezterm".into(), Some("w".into()))
        );
        assert_eq!(
            detect_backend(&env(&[("TMUX_PANE", "t")])),
            ("tmux".into(), Some("t".into()))
        );
        assert_eq!(detect_backend(&env(&[])), ("clipboard".into(), None));
    }

    #[test]
    fn pane_id_errors_name_the_variable() {
        assert_eq!(pane_id(&env(&[("WEZTERM_PANE", "7")]), None).unwrap(), "7");
        let e = pane_id(&env(&[]), Some("herdr")).unwrap_err();
        assert!(e.0.starts_with("HERDR_PANE_ID não definido"));
        assert!(e.0.contains("herdr"));
    }

    #[test]
    fn agent_detection() {
        assert_eq!(pane_agent(&env(&[("PI_CODING_AGENT", "1")])), "pi");
        assert_eq!(pane_agent(&env(&[])), "claude");
    }

    #[test]
    fn prompt_text_detection() {
        assert!(!prompt_has_text("nothing"));
        assert!(!prompt_has_text("❯ "));
        assert!(!prompt_has_text("❯ Try \"fix bug\""));
        assert!(prompt_has_text("x\n❯ hello"));
        assert!(!prompt_has_text("❯ hello\n❯ "));
    }

    #[test]
    fn text_arrival_uses_tail_when_prompt_is_off_screen() {
        let text = "continue the previous conversation please now";
        assert!(text_arrived("❯ something", text));
        assert!(text_arrived("previous conversation\nplease now", text));
        assert!(!text_arrived("empty", text));
    }

    #[test]
    fn strips_ghost_text_and_ansi() {
        assert_eq!(strip_ghost("a\x1b[2mghost\x1b[0mb\x1b[31mc\x1b[0m"), "abc");
    }

    #[test]
    fn check_prompt_passes_waits_and_aborts() {
        let mut ok = Fake::new(&["❯ "]);
        assert!(check_prompt(&mut ok, "1", "wezterm", 30.0, false).is_ok());
        let mut wait = Fake::new(&["❯ draft", "❯ "]);
        assert!(check_prompt(&mut wait, "1", "wezterm", 30.0, false).is_ok());
        assert_eq!(wait.sleeps, vec![PROMPT_STEP]);
        let mut stuck = Fake::new(&["❯ draft"]);
        let e = check_prompt(&mut stuck, "1", "wezterm", 4.0, false).unwrap_err();
        assert!(e.0.contains("handoff abortado"));
    }

    #[test]
    fn check_prompt_clears_once_before_aborting() {
        let mut f = Fake::new(&["❯ draft", "❯ "]);
        assert!(check_prompt(&mut f, "1", "tmux", 0.0, true).is_ok());
        assert!(f
            .calls
            .iter()
            .any(|c| c.last().map(String::as_str) == Some("C-u")));
    }

    #[test]
    fn send_confirmed_retries_enter_until_prompt_clears() {
        let mut f = Fake::new(&["❯ /clear", "❯ /clear", "❯ "]);
        send_confirmed(&mut f, "wezterm", "1", "/clear", &Timing::default(), false).unwrap();
        let enters = f
            .calls
            .iter()
            .filter(|c| c.last().map(String::as_str) == Some("\r"))
            .count();
        assert_eq!(enters, 2);
    }

    #[test]
    fn send_confirmed_fails_when_text_never_arrives() {
        let mut f = Fake::new(&["❯ "]);
        let e =
            send_confirmed(&mut f, "wezterm", "1", "/clear", &Timing::default(), true).unwrap_err();
        assert!(e.0.contains("não chegou ao prompt"));
    }

    #[test]
    fn send_commands_unconfirmed_sends_text_then_enter_per_line() {
        let mut f = Fake::new(&[]);
        let lines = vec!["/clear".to_string(), "go".to_string()];
        send_commands(
            &mut f,
            &lines,
            "9",
            "herdr",
            &Timing::default(),
            &Inspect::None,
            false,
        )
        .unwrap();
        assert_eq!(f.calls.len(), 4);
        assert_eq!(f.calls[0], ["herdr", "pane", "send-text", "9", "/clear"]);
        assert_eq!(f.calls[1], ["herdr", "pane", "send-keys", "9", "Enter"]);
        assert_eq!(f.sleeps[0], SEND_DELAY);
        assert!(f.sleeps.contains(&SEND_GAP));
    }

    #[test]
    fn wait_idle_polls_while_busy() {
        let mut f = Fake::new(&["working (esc to interrupt)", "idle"]);
        wait_idle(&mut f, "wezterm", "1", 10.0).unwrap();
        assert_eq!(f.sleeps, vec![PROMPT_STEP]);
    }

    #[test]
    fn with_no_auto_start_policy() {
        let base: Vec<String> = ["wezterm", "cli", "list", "--format", "json"]
            .map(s)
            .to_vec();
        assert_eq!(
            with_no_auto_start(&base),
            [
                "wezterm",
                "cli",
                "--no-auto-start",
                "list",
                "--format",
                "json"
            ]
        );
        let already: Vec<String> = ["wezterm", "cli", "--no-auto-start", "list"]
            .map(s)
            .to_vec();
        assert_eq!(with_no_auto_start(&already), already);
        let tmux: Vec<String> = ["tmux", "list-panes"].map(s).to_vec();
        assert_eq!(with_no_auto_start(&tmux), tmux);
        let short: Vec<String> = ["wezterm"].map(s).to_vec();
        assert_eq!(with_no_auto_start(&short), short);
        let other: Vec<String> = ["wezterm", "show", "--key", "x"].map(s).to_vec();
        assert_eq!(with_no_auto_start(&other), other);
    }

    #[test]
    fn cli_message_formatters() {
        let argv: Vec<String> = ["wezterm", "cli", "list", "--format", "json"]
            .map(s)
            .to_vec();
        assert_eq!(timeout_msg(&argv), "wezterm cli list não respondeu em 10s");
        let t: Vec<String> = ["tmux", "list-panes", "-a", "-F", "x"].map(s).to_vec();
        assert_eq!(
            inaccessible_msg(&t, 1),
            "tmux inacessível (tmux list-panes -a -F, rc=1): abre a sessão nova à mão com o /michi impresso"
        );
        assert_eq!(failure_msg("sh", 127), "sh falhou (rc=127)");
    }

    #[test]
    fn read_screen_argv_and_ghost_stripping_per_backend() {
        let mut f = Fake::new(&["plain"]);
        read_screen(&mut f, "wezterm", "3").unwrap();
        assert_eq!(f.calls[0], ["wezterm", "cli", "get-text", "--pane-id", "3"]);
        let mut f2 = Fake::new(&["plain"]);
        read_screen(&mut f2, "tmux", "%1").unwrap();
        assert_eq!(f2.calls[0], ["tmux", "capture-pane", "-p", "-t", "%1"]);
        let mut f3 = Fake::new(&["a\x1b[2mghost\x1b[0mb\x1b[31mc\x1b[0m"]);
        assert_eq!(read_screen(&mut f3, "herdr", "p1").unwrap(), "abc");
        assert_eq!(
            f3.calls[0],
            ["herdr", "pane", "read", "p1", "--source", "visible", "--ansi"]
        );
    }

    struct ListIo {
        json: String,
    }

    impl Io for ListIo {
        fn run(&mut self, _argv: &[String], _env: &[(String, String)]) -> Res<String> {
            Ok(self.json.clone())
        }
        fn sleep(&mut self, _secs: f64) {}
    }

    #[test]
    fn pane_exists_ok_missing_and_resume_hint() {
        let mut ok = ListIo {
            json: r#"[{"pane_id": 4}]"#.into(),
        };
        pane_exists(&mut ok, "4", &[], None).unwrap();
        let e = pane_exists(&mut ok, "9", &[], None).unwrap_err();
        assert!(e.0.contains("painel 9 não existe"));
        let e2 = pane_exists(&mut ok, "9", &[], Some("handoff.md")).unwrap_err();
        assert!(e2.0.contains("kf handoff --consume \"handoff.md\""));
    }

    #[test]
    fn consume_prints_then_deletes() {
        let dir = std::env::temp_dir().join(format!("kf-consume-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.md");
        std::fs::write(&p, "olá").unwrap();
        assert_eq!(consume_file(&p).unwrap(), "olá");
        assert!(!p.exists());
        std::fs::write(&p, [0xff, 0xfe]).unwrap();
        assert!(consume_file(&p).is_err());
        assert!(p.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
