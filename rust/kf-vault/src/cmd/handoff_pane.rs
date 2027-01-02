use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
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
const DIALOG_FOOTER: &str = "esc to cancel";
const DIALOG_FOOTER_LINES: usize = 3;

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
        let cli = matches!(argv.first().map(String::as_str), Some("tmux" | "herdr"));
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
                        return err(timeout_msg(argv));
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
            return err(inaccessible_msg(argv, status.code().unwrap_or(-1)));
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn sleep(&mut self, secs: f64) {
        std::thread::sleep(Duration::from_secs_f64(secs.max(0.0)));
    }
}

pub(crate) fn pane_env_name(backend: Option<&str>) -> &'static str {
    match backend {
        Some("tmux") => "TMUX_PANE",
        _ => "HERDR_PANE_ID",
    }
}

pub(crate) fn current_pane(env: &HashMap<String, String>) -> Option<String> {
    ["HERDR_PANE_ID", "TMUX_PANE", "WEZTERM_PANE"]
        .iter()
        .find_map(|k| {
            env.get(*k)
                .filter(|v| !v.is_empty())
                .map(|v| format!("{k}={v}"))
        })
}

pub fn pane_id(env: &HashMap<String, String>, backend: Option<&str>) -> Res<String> {
    let name = pane_env_name(backend);
    match env.get(name) {
        Some(v) if !v.is_empty() => Ok(v.clone()),
        _ => err(format!(
            "{name} não definido: o Claude Code não está a correr num painel do {}",
            backend.unwrap_or("herdr")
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
        "tmux" => tmux_send_argv(pane, text),
        "herdr" => herdr_send_argv(pane, text),
        other => err(format!("backend '{other}' não envia para painéis")),
    }
}

pub(crate) fn key_argv(backend: &str, pane: &str) -> Res<Vec<String>> {
    match backend {
        "tmux" => Ok(tmux_enter_argv(pane)),
        "herdr" => Ok(herdr_enter_argv(pane)),
        other => err(format!("backend '{other}' não envia para painéis")),
    }
}

pub(crate) fn clear_argv(backend: &str, pane: &str) -> Vec<String> {
    match backend {
        "tmux" => vec![s("tmux"), s("send-keys"), s("-t"), s(pane), s("C-u")],
        _ => vec![s("herdr"), s("pane"), s("send-keys"), s(pane), s("ctrl+u")],
    }
}

pub(crate) fn detect_backend(env: &HashMap<String, String>) -> (String, Option<String>) {
    for (name, backend) in [("HERDR_PANE_ID", "herdr"), ("TMUX_PANE", "tmux")] {
        if let Some(v) = env.get(name) {
            if !v.is_empty() {
                return (s(backend), Some(v.clone()));
            }
        }
    }
    (s("clipboard"), None)
}

pub(crate) const NEW_PANE: &str = "--new-pane";

fn is_remote(env: &HashMap<String, String>) -> bool {
    env.get("CLAUDE_CODE_ENTRYPOINT").map(String::as_str) == Some("sdk-cli")
}

pub(crate) fn detect_own_pane(env: &HashMap<String, String>) -> (String, Option<String>) {
    if is_remote(env) {
        return (s("clipboard"), None);
    }
    detect_backend(env)
}

pub(crate) fn remote_backend(
    env: &HashMap<String, String>,
    explicit: Option<&str>,
) -> Option<String> {
    if explicit.is_some() || !is_remote(env) {
        return None;
    }
    Some(detect_backend(env).0).filter(|b| b != "clipboard")
}

pub(crate) fn new_pane_args(backend: &str, model: Option<&str>, prompt: &str) -> Vec<String> {
    let mut args = vec![s(NEW_PANE), s(backend), s("claude")];
    if let Some(m) = model {
        args.extend([s("--model"), s(m)]);
    }
    args.push(s(prompt));
    args
}

pub(crate) fn new_pane_line(backend: &str, model: Option<&str>, prompt: &str) -> String {
    format!(
        "new {backend} pane: {}",
        quote(&new_pane_args(backend, model, prompt)[2..])
    )
}

fn open_new_pane(args: &[String]) -> Res<Vec<String>> {
    let [_, backend, cmd @ ..] = args else {
        return err("--new-pane needs a backend and a command");
    };
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(args, &mut hasher);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let key = format!("new-{:x}", std::hash::Hasher::finish(&hasher));
    claim_lock(&std::env::temp_dir(), &key, now)?;
    let runner = std::rc::Rc::new(kf_orq::pane_backend::SystemRunner::new(
        std::time::Duration::from_secs(10),
    ));
    let cwd = std::env::current_dir().map_err(|e| HandoffError(e.to_string()))?;
    let config = kf_config::ler(&crate::root::vault_root());
    let herdr = kf_config::herdr(&config);
    let options = kf_orq::pane_backend::HerdrOptions {
        max_panes: herdr["maxPanesPorTab"].as_u64().unwrap_or(2) as usize,
        workspace_per_project: herdr["workspacePorProjeto"].as_bool().unwrap_or(true),
    };
    let pane = kf_orq::pane_backend::by_name(backend, runner, None, options)
        .and_then(|b| b.open(cmd, &cwd.to_string_lossy(), None))
        .map_err(|e| HandoffError(e.0))?;
    println!("painel novo: {pane}");
    Ok(args.to_vec())
}

pub(crate) fn pane_agent(env: &HashMap<String, String>) -> &'static str {
    match env.get("PI_CODING_AGENT") {
        Some(v) if !v.is_empty() => "pi",
        _ => "claude",
    }
}

fn placeholder() -> &'static Regex {
    kf_core::rx!(r#"^Try "[^"]*"$"#)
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
    kf_core::rx!(r"(?m)\x1b\[2m.*?(?:\x1b\[0m|\x1b\[22m|$)")
}

fn ansi() -> &'static Regex {
    kf_core::rx!(r"\x1b\[[0-9;:?]*[A-Za-z]")
}

fn gray_span() -> &'static Regex {
    kf_core::rx!(
        r"(?:\x1b\[7m[^\x1b]\x1b\[(?:0|27)?m)?(?:\x1b\[0?m)*\x1b\[38;2;(\d+);(\d+);(\d+)m(?:\x1b\[48;[0-9;]*m)?[^\x1b\r\n]*"
    )
}

fn drop_gray_suggestion(line: &str) -> String {
    let Some((head, tail)) = line.split_once('❯') else {
        return s(line);
    };
    let kept = gray_span().replace_all(tail, |c: &regex::Captures| {
        let gray = c[1] == c[2] && c[2] == c[3] && c[1] != *"0" && c[1] != *"255";
        if gray {
            String::new()
        } else {
            s(&c[0])
        }
    });
    format!("{head}❯{kept}")
}

pub(crate) fn strip_ghost(text: &str) -> String {
    let without_dim = dim_span().replace_all(text, "");
    let without_gray: Vec<String> = without_dim.split('\n').map(drop_gray_suggestion).collect();
    ansi()
        .replace_all(&without_gray.join("\n"), "")
        .into_owned()
}

fn failed_send_path(tmp: &Path, pane: &str) -> std::path::PathBuf {
    lock_path(tmp, pane).with_extension("failed")
}

pub(crate) fn report_failed_send(
    tmp: &Path,
    pane: &str,
    reason: &str,
    notify: &mut dyn FnMut(&str),
) {
    let msg = format!("envio para o painel {pane} falhou: {reason}");
    if let Err(e) = std::fs::write(failed_send_path(tmp, pane), &msg) {
        eprintln!("aviso: não gravei a falha do envio: {e}");
    }
    notify(&msg);
}

pub(crate) fn take_failed_send(tmp: &Path, pane: &str) -> Option<String> {
    let path = failed_send_path(tmp, pane);
    let msg = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(path);
    Some(msg)
}

pub(crate) fn announce_failed_send(pane: &str, sent: Res<()>) -> Res<()> {
    sent.inspect_err(|e| {
        report_failed_send(&std::env::temp_dir(), pane, &e.0, &mut |msg| {
            let _ = Command::new("notify-send")
                .args(["--urgency=critical", "kf handoff", msg])
                .status();
        });
    })
}

pub(crate) fn scheduled_msg(what: &str) -> String {
    format!(
        "envio agendado para daqui a {SEND_DELAY:.0}s, ainda por confirmar: {what}. Se falhar há notificação e registo em {}",
        std::env::temp_dir().join("handoff-send.log").display()
    )
}

pub(crate) fn read_screen(io: &mut dyn Io, backend: &str, pane: &str) -> Res<String> {
    let argv = match backend {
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

pub(crate) fn screen_busy(screen: &str) -> bool {
    BUSY.iter().any(|m| screen.contains(m))
        || screen
            .lines()
            .rev()
            .filter(|l| !l.trim().is_empty())
            .take(DIALOG_FOOTER_LINES)
            .any(|l| l.to_lowercase().contains(DIALOG_FOOTER))
}

fn status_busy(io: &mut dyn Io, backend: &str, pane: &str) -> bool {
    if backend != "herdr" {
        return false;
    }
    let argv = [s("herdr"), s("pane"), s("get"), s(pane)];
    let Ok(out) = io.run(&argv, &[]) else {
        return false;
    };
    let Ok(reply) = serde_json::from_str::<serde_json::Value>(&out) else {
        return false;
    };
    matches!(
        reply["result"]["pane"]["agent_status"].as_str(),
        Some("working" | "blocked")
    )
}

pub(crate) fn pane_busy(io: &mut dyn Io, backend: &str, pane: &str) -> Res<bool> {
    let screen = read_screen(io, backend, pane)?;
    Ok(screen_busy(&screen) || status_busy(io, backend, pane))
}

pub(crate) fn wait_idle(io: &mut dyn Io, backend: &str, pane: &str, timeout: f64) -> Res<()> {
    let mut waited = 0.0;
    while waited < timeout {
        if !pane_busy(io, backend, pane)? {
            return Ok(());
        }
        io.sleep(PROMPT_STEP);
        waited += PROMPT_STEP;
    }
    err(format!(
        "o painel {pane} continua ocupado ao fim de {timeout}s: nada foi escrito"
    ))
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

pub(crate) struct Delivery<'a> {
    pub(crate) pane: &'a str,
    pub(crate) backend: &'a str,
    pub(crate) timing: &'a Timing,
    pub(crate) inspect: &'a Inspect,
    pub(crate) confirm: bool,
}

pub struct Caller<'a> {
    pub pane: Option<&'a str>,
    pub backend: Option<&'a str>,
    pub env: &'a HashMap<String, String>,
}

pub type Spawn<'a> = dyn FnMut(&[String], &[(String, String)]) -> Res<Vec<String>> + 'a;

pub struct Outlets<'a> {
    pub copy: &'a mut dyn FnMut(&str) -> std::io::Result<()>,
    pub spawn: &'a mut Spawn<'a>,
    pub out: &'a mut dyn FnMut(&str),
}

pub(crate) fn send_commands(io: &mut dyn Io, lines: &[String], to: &Delivery) -> Res<()> {
    let Delivery {
        pane,
        backend,
        timing: t,
        inspect,
        confirm,
    } = *to;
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
    if args.first().is_some_and(|a| a == NEW_PANE) {
        return open_new_pane(args);
    }
    let tmp = std::env::temp_dir();
    if let Some(i) = args.iter().position(|a| a == "--pane") {
        if let Some(pane) = args.get(i + 1) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            claim_lock(&tmp, pane, now)?;
            if let Some(previous) = take_failed_send(&tmp, pane) {
                eprintln!("aviso: o anterior {previous}");
            }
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

    #[test]
    fn gray_suggestion_is_not_typed_text() {
        for screen in [
            "❯\u{a0}\x1b[0m\x1b[38;2;95;95;95mreescreve o commit e faz push\x1b[0m\r",
            "❯\u{a0}\x1b[0m\x1b[38;2;153;153;153mrun the tests\x1b[0m",
            "❯\u{a0}\x1b[7mr\x1b[0m\x1b[38;2;95;95;95mun the tests\x1b[0m",
            "\x1b[0m\x1b[38;2;95;95;95m❯\u{a0}\x1b[0m\x1b[38;2;95;95;95mgh pr merge 765\x1b[0m",
        ] {
            assert!(!prompt_has_text(&strip_ghost(screen)), "{screen:?}");
        }
    }

    #[test]
    fn typed_text_is_kept() {
        for screen in [
            "❯\u{a0}ola mundo\r",
            "❯\u{a0}\x1b[0m\x1b[38;2;25;76;248m/michi \x1b[0msp.md",
            "\x1b[38;2;95;95;95m❯\u{a0}\x1b[0m\x1b[38;2;0;0;0mtexto enviado\x1b[0m",
            "❯\u{a0}ola\x1b[7m \x1b[0m",
        ] {
            assert!(prompt_has_text(&strip_ghost(screen)), "{screen:?}");
        }
        assert!(strip_ghost("\x1b[38;2;95;95;95moutput\x1b[0m").contains("output"));
    }

    #[test]
    fn failed_send_is_notified_and_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut notified = String::new();
        report_failed_send(dir.path(), "w1:p1", "boom", &mut |m| {
            notified = m.to_string()
        });
        assert!(notified.contains("w1:p1") && notified.contains("boom"));
        assert_eq!(take_failed_send(dir.path(), "w1:p1"), Some(notified));
        assert_eq!(take_failed_send(dir.path(), "w1:p1"), None);
    }

    #[test]
    fn remote_sessions_open_a_new_pane_only_without_an_explicit_backend() {
        let env = HashMap::from([
            (s("HERDR_PANE_ID"), s("h")),
            (s("CLAUDE_CODE_ENTRYPOINT"), s("sdk-cli")),
        ]);
        assert_eq!(remote_backend(&env, None), Some(s("herdr")));
        assert_eq!(remote_backend(&env, Some("herdr")), None);
        assert_eq!(remote_backend(&HashMap::new(), None), None);
        assert_eq!(
            new_pane_args("herdr", Some("m"), "p q"),
            ["--new-pane", "herdr", "claude", "--model", "m", "p q"]
        );
    }

    #[test]
    fn own_pane_is_ignored_when_the_session_is_not_the_pane_tui() {
        let env = |entry: &str| {
            HashMap::from([
                (s("HERDR_PANE_ID"), s("h")),
                (s("CLAUDE_CODE_ENTRYPOINT"), s(entry)),
            ])
        };
        assert_eq!(detect_own_pane(&env("sdk-cli")), (s("clipboard"), None));
        assert_eq!(detect_own_pane(&env("cli")), (s("herdr"), Some(s("h"))));
    }

    #[test]
    fn argv_per_backend() {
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
        assert_eq!(clear_argv("tmux", "%1").last().unwrap(), "C-u");
    }

    #[test]
    fn rejects_control_chars_and_unknown_backend() {
        assert!(tmux_send_argv("3", "a\x1bb").is_err());
        assert!(herdr_send_argv("3", "a\rb").is_err());
        assert!(text_argv("clipboard", "3", "x").is_err());
        assert!(key_argv("clipboard", "3").is_err());
    }

    #[test]
    fn detects_backend_in_priority_order() {
        assert_eq!(
            detect_backend(&env(&[("HERDR_PANE_ID", "h"), ("TMUX_PANE", "t")])),
            ("herdr".into(), Some("h".into()))
        );
        assert_eq!(
            detect_backend(&env(&[("TMUX_PANE", "t")])),
            ("tmux".into(), Some("t".into()))
        );
        assert_eq!(detect_backend(&env(&[])), ("clipboard".into(), None));
    }

    #[test]
    fn pane_id_errors_name_the_variable() {
        assert_eq!(pane_id(&env(&[("HERDR_PANE_ID", "7")]), None).unwrap(), "7");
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
        assert!(check_prompt(&mut ok, "1", "herdr", 30.0, false).is_ok());
        let mut wait = Fake::new(&["❯ draft", "❯ "]);
        assert!(check_prompt(&mut wait, "1", "herdr", 30.0, false).is_ok());
        assert_eq!(wait.sleeps, vec![PROMPT_STEP]);
        let mut stuck = Fake::new(&["❯ draft"]);
        let e = check_prompt(&mut stuck, "1", "herdr", 4.0, false).unwrap_err();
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
        send_confirmed(&mut f, "herdr", "1", "/clear", &Timing::default(), false).unwrap();
        let enters = f
            .calls
            .iter()
            .filter(|c| c.last().map(String::as_str) == Some("Enter"))
            .count();
        assert_eq!(enters, 2);
    }

    #[test]
    fn send_confirmed_fails_when_text_never_arrives() {
        let mut f = Fake::new(&["❯ "]);
        let e =
            send_confirmed(&mut f, "herdr", "1", "/clear", &Timing::default(), true).unwrap_err();
        assert!(e.0.contains("não chegou ao prompt"));
    }

    #[test]
    fn send_commands_unconfirmed_sends_text_then_enter_per_line() {
        let mut f = Fake::new(&[]);
        let lines = vec!["/clear".to_string(), "go".to_string()];
        send_commands(
            &mut f,
            &lines,
            &Delivery {
                pane: "9",
                backend: "herdr",
                timing: &Timing::default(),
                inspect: &Inspect::None,
                confirm: false,
            },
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
        wait_idle(&mut f, "herdr", "1", 10.0).unwrap();
        assert_eq!(f.sleeps, vec![PROMPT_STEP]);
    }

    const NARROW_BUSY: &str =
        "  ⎿  $ sleep 90 (33s)\n* Newspapering…\n──\n❯\n──\n  ⏵⏵ auto mode on ·";
    const NARROW_IDLE: &str = "● ok\n──\n❯\n──\n  ⏵⏵ auto mode on ·";
    const NARROW_DIALOG: &str = "  Do you like tea?\n  ❯ 1. Yes\n    2. No\n\n  esc to cancel\n\n";

    struct StatusFake {
        screen: &'static str,
        statuses: Vec<&'static str>,
        calls: Vec<Vec<String>>,
        sleeps: Vec<f64>,
    }

    impl StatusFake {
        fn new(screen: &'static str, statuses: &[&'static str]) -> StatusFake {
            StatusFake {
                screen,
                statuses: statuses.to_vec(),
                calls: vec![],
                sleeps: vec![],
            }
        }
    }

    impl Io for StatusFake {
        fn run(&mut self, argv: &[String], _env: &[(String, String)]) -> Res<String> {
            self.calls.push(argv.to_vec());
            match argv.get(2).map(String::as_str) {
                Some("read") => Ok(self.screen.to_string()),
                Some("get") => {
                    let status = if self.statuses.len() > 1 {
                        self.statuses.remove(0)
                    } else {
                        self.statuses[0]
                    };
                    Ok(format!(
                        r#"{{"result":{{"pane":{{"agent_status":"{status}"}}}}}}"#
                    ))
                }
                _ => Ok(String::new()),
            }
        }
        fn sleep(&mut self, secs: f64) {
            self.sleeps.push(secs);
        }
    }

    #[test]
    fn wait_idle_trusts_herdr_status_when_the_narrow_screen_hides_the_marker() {
        let mut f = StatusFake::new(NARROW_BUSY, &["working", "done"]);
        wait_idle(&mut f, "herdr", "1", 10.0).unwrap();
        assert_eq!(f.sleeps, vec![PROMPT_STEP]);
    }

    #[test]
    fn wait_idle_waits_on_a_narrow_dialog_reported_as_done() {
        let mut f = StatusFake::new(NARROW_DIALOG, &["done"]);
        assert!(wait_idle(&mut f, "herdr", "1", 4.0).is_err());
    }

    #[test]
    fn wait_idle_frees_a_narrow_idle_pane() {
        let mut f = StatusFake::new(NARROW_IDLE, &["done"]);
        wait_idle(&mut f, "herdr", "1", 10.0).unwrap();
        assert!(f.sleeps.is_empty());
    }

    #[test]
    fn send_commands_types_nothing_when_the_pane_stays_busy() {
        let mut f = StatusFake::new(NARROW_BUSY, &["working"]);
        let sent = send_commands(
            &mut f,
            &["/clear".to_string()],
            &Delivery {
                pane: "1",
                backend: "herdr",
                timing: &Timing::default(),
                inspect: &Inspect::None,
                confirm: true,
            },
        );
        assert!(sent.is_err());
        assert!(f.calls.iter().all(|c| !c.iter().any(|a| a == "send-text")));
    }

    #[test]
    fn cli_message_formatters() {
        let argv: Vec<String> = ["herdr", "pane", "read", "p1"].map(s).to_vec();
        assert_eq!(timeout_msg(&argv), "herdr pane read não respondeu em 10s");
        let t: Vec<String> = ["tmux", "list-panes", "-a", "-F", "x"].map(s).to_vec();
        assert_eq!(
            inaccessible_msg(&t, 1),
            "tmux inacessível (tmux list-panes -a -F, rc=1): abre a sessão nova à mão com o /michi impresso"
        );
        assert_eq!(failure_msg("sh", 127), "sh falhou (rc=127)");
    }

    #[test]
    fn read_screen_argv_and_ghost_stripping_per_backend() {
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

    #[test]
    fn consume_prints_then_deletes() {
        let dir = kf_test::scratch(&format!("kf-consume-{}", std::process::id()));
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
