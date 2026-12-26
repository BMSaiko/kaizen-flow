//! `kf context-guard`: porte de `core/scripts/context-guard.py` (mesmo stdout, rc e marcadores).
//!
//! Modo hook (sem argv) — perfil Claude Code: JSON no stdin, `systemMessage`/`additionalContext`/`block` no
//! stdout, rc 0 sempre (qualquer erro é engolido, como no `.py`). Aviso aos 285K, limite aos 300K
//! (`KF_CONTEXT_LIMIT` sobrepõe-se ao limite, com pelo menos `WARN_SLACK` de folga até ao aviso).
//! Modo CLI: `--transcript <p> [--limit N]` imprime `<tokens> <ok|aviso|limite>`; medição
//! `--tokens N [--limit N | --local] [--handoff]` — modelos locais, `--local` lê `local_limits.context` do
//! `modelos.json` e `--handoff` marca `handoff` a `local_limits.handoff` (tokens) ou, sem essa chave, a `HANDOFF_RATIO`
//! (72,5 %) desse contexto; `local_limits.warn` fixa o aviso, senão `max(80 %, limite-15K)`. Sem `local_limits` valem as
//! chaves antigas `pi.contexto_efetivo`, `pi.handoff` e `pi.aviso`. Com `KF_LOCAL=1` o hook usa os mesmos limites.
//! Fora do porte (o `.py` serve): `-h/--help` e a mensagem de erro do argparse (rc 2, só stderr).
//! A saída imita `json.dumps` (separadores `, ` e `: `, `ensure_ascii`).

use crate::pending_handoff;
use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Perfil Claude Code (hook): limite aos 300K (modelos com 1M de contexto).
const DEFAULT_LIMIT: i128 = 300_000;
/// Folga mínima entre o aviso e o limite: 285K de aviso para os 300K de limite.
const WARN_SLACK: i128 = 15_000;
/// Com um loop ativo o teto baixa para 115K, mesmo com `KF_CONTEXT_LIMIT` subido.
const LOOP_LIMIT: i128 = 115_000;
const SP_LOOP_LIMIT: i128 = 150_000;
const WARN_RATIO: f64 = 0.8;
/// Perfil pi (medição `--tokens --local`): aos 72,5 % do contexto efetivo o handoff é obrigatório.
const HANDOFF_RATIO: f64 = 0.725;
const LOCAL_HANDOFF: i128 = 200_000;
const LOCAL_LIMIT_KEYS: [(&str, &str); 3] = [
    ("context", "contexto_efetivo"),
    ("handoff", "handoff"),
    ("warn", "aviso"),
];
const TAIL_SIZES: [u64; 3] = [64 * 1024, 1024 * 1024, 16 * 1024 * 1024];
const USAGE_FIELDS: [&str; 3] = [
    "input_tokens",
    "cache_read_input_tokens",
    "cache_creation_input_tokens",
];

/// Qualquer exceção que o `.py` deixaria subir (e o `main` engole): sem saída, rc 0.
#[derive(Debug)]
pub(crate) struct Fatal;

impl From<io::Error> for Fatal {
    fn from(_: io::Error) -> Self {
        Fatal
    }
}

type R<T> = Result<T, Fatal>;

/// Contexto de execução (ambiente, relógio e diretórios), injetável nos testes.
pub struct Ctx {
    pub limit_env: Option<String>,
    pub local: bool,
    pub modelos_path: PathBuf,
    pub marker_dir: PathBuf,
    pub loops_dir: PathBuf,
    pub now: f64,
    pub pids: Box<dyn Fn() -> Vec<i64>>,
}

// ---------- utilitários com a semântica do Python ----------

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `int(x or 0)`; erro onde o Python levantaria.
fn py_int(v: Option<&Value>) -> R<i128> {
    let Some(v) = v else { return Ok(0) };
    if !py_truthy(v) {
        return Ok(0);
    }
    match v {
        Value::Bool(_) => Ok(1),
        Value::Number(n) => Ok(n
            .as_i64()
            .map(i128::from)
            .or_else(|| n.as_u64().map(i128::from))
            .unwrap_or_else(|| n.as_f64().unwrap_or(0.0).trunc() as i128)),
        Value::String(s) => py_parse_int(s).ok_or(Fatal),
        _ => Err(Fatal),
    }
}

fn py_parse_int(s: &str) -> Option<i128> {
    crate::pytext::strip(s).parse().ok()
}

/// `json.dumps` de uma string (ensure_ascii).
fn dumps_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e && (c as u32) != 0x7f => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `json.dumps` de um valor qualquer (chaves de objeto por ordem alfabética).
fn dumps(v: &Value) -> String {
    match v {
        Value::String(s) => dumps_str(s),
        Value::Array(a) => format!("[{}]", a.iter().map(dumps).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", dumps_str(k), dumps(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

use crate::pytext::splitlines;

/// `Path.read_text`: `Ok(None)` se não se lê (OSError), `Err` se não é UTF-8 (o Python levanta).
fn read_text(path: &str) -> R<Option<String>> {
    if path.contains('\0') {
        return Err(Fatal);
    }
    match fs::read(path) {
        Ok(bytes) => {
            let s = String::from_utf8(bytes).map_err(|_| Fatal)?;
            Ok(Some(s.replace("\r\n", "\n").replace('\r', "\n")))
        }
        Err(_) => Ok(None),
    }
}

// ---------- medição ----------

fn tail_lines(path: &str, size: u64) -> io::Result<(Vec<Vec<u8>>, bool)> {
    let mut fh = File::open(path)?;
    let total = fh.seek(SeekFrom::End(0))?;
    let start = total.saturating_sub(size);
    fh.seek(SeekFrom::Start(start))?;
    let mut data = Vec::new();
    fh.read_to_end(&mut data)?;
    let mut lines: Vec<Vec<u8>> = data.split(|&b| b == b'\n').map(<[u8]>::to_vec).collect();
    if start > 0 {
        lines.remove(0); // a primeira linha da janela pode estar cortada
    }
    Ok((lines, start == 0))
}

fn last_usage(lines: &[Vec<u8>]) -> R<Option<i128>> {
    for raw in lines.iter().rev() {
        let Ok(v) = serde_json::from_slice::<Value>(raw) else {
            continue;
        };
        let Some(d) = v.as_object() else { continue };
        if d.get("type").and_then(Value::as_str) != Some("assistant")
            || d.get("isSidechain").is_some_and(py_truthy)
        {
            continue;
        }
        let usage = d
            .get("message")
            .and_then(Value::as_object)
            .and_then(|m| m.get("usage"))
            .and_then(Value::as_object);
        if let Some(u) = usage {
            let mut sum = 0;
            for f in USAGE_FIELDS {
                sum += py_int(u.get(f))?;
            }
            return Ok(Some(sum));
        }
    }
    Ok(None)
}

/// Tokens de contexto do último pedido do assistente (input + cache lida + cache escrita).
pub(crate) fn context_tokens(path: &str) -> R<Option<i128>> {
    for size in TAIL_SIZES {
        let Ok((lines, whole)) = tail_lines(path, size) else {
            return Ok(None);
        };
        let tokens = last_usage(&lines)?;
        if tokens.is_some() || whole {
            return Ok(tokens);
        }
    }
    Ok(None)
}

/// Limiar do aviso: 80 % do limite ou a `WARN_SLACK` tokens do limite, o que ficar mais perto dele.
fn warn_de(limit: i128) -> f64 {
    let folga = limit.saturating_sub(WARN_SLACK);
    (limit as f64 * WARN_RATIO)
        .max(folga as f64)
        .min(limit as f64)
}

pub fn state(tokens: i128, limit: i128) -> &'static str {
    if tokens >= limit {
        "limite"
    } else if tokens as f64 >= warn_de(limit) {
        "aviso"
    } else {
        "ok"
    }
}

fn limit_of(raw: &Option<String>, default: i128) -> i128 {
    match raw.as_deref().and_then(py_parse_int) {
        Some(v) if v > 0 => v,
        _ => default,
    }
}

fn k(n: i128) -> String {
    format!("{}K", n.div_euclid(1000))
}

// ---------- marcadores ----------

pub(crate) fn marker_path(dir: &Path, session: &str, level: &str) -> PathBuf {
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{safe}.{level}"))
}

/// `true` só na primeira chamada por sessão e nível.
fn claim(dir: &Path, session: &str, level: &str) -> R<bool> {
    fs::create_dir_all(dir)?;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(marker_path(dir, session, level))
    {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(prefix))
}

/// `^\s*/michi\s+(\S.*\.md)\s*$` (ignore-case) sobre `prompt.strip().strip('"')`: o caminho, se casa.
fn michi_md(prompt: &str) -> Option<String> {
    let s = crate::pytext::strip(prompt)
        .trim_matches('"')
        .trim_start_matches(crate::pytext::is_space);
    if !starts_with_ci(s, "/michi") {
        return None;
    }
    let rest = &s["/michi".len()..];
    let after = rest.trim_start_matches(crate::pytext::is_space);
    if after.len() == rest.len() {
        return None; // falta o `\s+`
    }
    let group = after.trim_end_matches(crate::pytext::is_space);
    let n = group.chars().count();
    if n < 4
        || group.contains('\n')
        || !group
            .get(group.len().saturating_sub(3)..)
            .is_some_and(|t| t.eq_ignore_ascii_case(".md"))
    {
        return None;
    }
    Some(group.to_string())
}

/// Liga a sessão ao SP quando o prompt é `/michi <caminho>.md` (marcador `<session>.sp`).
pub(crate) fn bind_sp(dir: &Path, session: &str, prompt: &Value) -> R<()> {
    let Some(prompt) = prompt.as_str() else {
        return Ok(());
    };
    let Some(path) = michi_md(prompt) else {
        return Ok(());
    };
    fs::create_dir_all(dir)?;
    fs::write(marker_path(dir, session, "sp"), path.trim_matches('"'))?;
    Ok(())
}

/// Caminho do SP desta sessão se o marcador existe e o SP continua em Doing.
fn bound_sp_doing(dir: &Path, session: &str) -> R<Option<String>> {
    let Some(raw) = read_text(&marker_path(dir, session, "sp").to_string_lossy())? else {
        return Ok(None);
    };
    let sp = crate::pytext::strip(&raw).to_string();
    let Some(head) = read_text(&sp)? else {
        return Ok(None);
    };
    let mut status = String::new();
    for line in splitlines(&head).into_iter().skip(1).take(39) {
        if crate::pytext::strip(line) == "---" {
            break;
        }
        if let Some(v) = line.strip_prefix("status:") {
            status = crate::pytext::strip(v).to_lowercase();
        }
    }
    Ok((status == "doing").then_some(sp))
}

// ---------- loops ----------

fn skill_ok(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// PIDs do processo atual e dos ancestrais (`/proc`), como `loop_estado._pids_ancestrais`.
pub fn pids_ancestrais() -> Vec<i64> {
    let mut pids = Vec::new();
    let mut atual = i64::from(std::process::id());
    for _ in 0..64 {
        pids.push(atual);
        let ppid = fs::read_to_string(format!("/proc/{atual}/stat"))
            .ok()
            .and_then(|s| {
                s.rsplit_once(')')
                    .and_then(|(_, r)| r.split_whitespace().nth(1).and_then(|x| x.parse().ok()))
            });
        match ppid {
            Some(p) if p > 1 => atual = p,
            Some(_) => break,
            None => break,
        }
    }
    pids
}

fn state_active(path: &Path, now: f64) -> Option<Value> {
    let dados: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let fim = match dados.as_object()?.get("fim")? {
        Value::Bool(b) => i128::from(*b),
        Value::String(s) => py_parse_int(s)?,
        n @ Value::Number(_) => py_int(Some(n)).ok()?,
        _ => return None,
    };
    ((fim as f64) > now).then_some(dados)
}

fn e_dono(dados: &Value, session: &Value, pids: &dyn Fn() -> Vec<i64>) -> bool {
    if let Some(s) = dados.get("sessao") {
        if py_truthy(s) && py_truthy(session) && py_str(session) == py_str(s) {
            return true;
        }
    }
    let pid = match dados.get("pid") {
        None => 0,
        Some(v) if !py_truthy(v) => 0,
        Some(Value::Bool(_)) => 1,
        Some(v @ (Value::Number(_) | Value::String(_))) => match py_int(Some(v)) {
            Ok(p) => p,
            Err(_) => return false,
        },
        Some(_) => return false,
    };
    pid > 1 && pids().iter().any(|p| i128::from(*p) == pid)
}

/// Nomes dos loops ativos de que a sessão é dona; nunca falha (`[]` em qualquer erro).
fn loops_ativos(ctx: &Ctx, session: &Value) -> Vec<String> {
    let Ok(rd) = fs::read_dir(&ctx.loops_dir) else {
        return vec![];
    };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        if !skill_ok(&name[..name.len() - 5]) {
            continue;
        }
        let Some(dados) = state_active(&ctx.loops_dir.join(&name), ctx.now) else {
            continue;
        };
        if !e_dono(&dados, session, &*ctx.pids) {
            continue;
        }
        match dados.get("skill") {
            Some(s) => out.push(py_str(s)),
            None => return vec![], // KeyError no `.py`: engolido, sem loops
        }
    }
    out
}

// ---------- textos ----------

fn limite_loop(tokens: i128, limit: i128, nome: &str) -> String {
    format!(
        "[context-guard] Contexto {} >= limite {} com o loop /{nome} ativo. Acaba a ação em curso (nunca a meio de uma edição ou teste) e passa o loop à sessão nova com a skill loop-handoff (`kf loop-handoff --loop {nome}`, em modo automático, sem perguntar). Num loop só este handoff vale. Não repitas este aviso.",
        k(tokens),
        k(limit)
    )
}

fn limite_texto(tokens: i128, limit: i128, sp: Option<&str>) -> String {
    let action = match sp {
        Some(sp) => format!("corre /sp-handoff em modo automático:\nsem perguntar, com `kf sp-handoff --launch {sp} --auto` (num SP, só sp-handoff)."),
        None => "corre /handoff em modo automático:\nsem perguntar, escreve o handoff e lança-o com `kf handoff --launch <ficheiro> --auto`.".to_string(),
    };
    format!("[context-guard] Contexto {} >= limite {}. Acaba o passo em curso (nunca a meio de uma edição ou teste) e {action} Não repitas este aviso.", k(tokens), k(limit))
}

fn context_out(event: &str, text: &str) -> String {
    format!(
        "{{\"hookSpecificOutput\": {{\"hookEventName\": {event}, \"additionalContext\": {}}}}}",
        dumps_str(text)
    )
}

// ---------- hook ----------

/// True se o fim do transcript já tem o lançamento do handoff numa chamada de ferramenta.
fn handoff_feito(transcript: &str) -> R<bool> {
    let Ok((lines, _)) = tail_lines(transcript, TAIL_SIZES[1]) else {
        return Ok(false);
    };
    let has = |raw: &[u8], needle: &[u8]| raw.windows(needle.len()).any(|w| w == needle);
    for raw in &lines {
        if !(has(raw, b"handoff") && has(raw, b"--launch") && has(raw, b"\"tool_use\"")) {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(raw) else {
            continue;
        };
        let Some(obj) = v.as_object() else { continue };
        let content = match obj.get("message") {
            None => continue,
            Some(m) => match m.as_object() {
                Some(m) => m.get("content"),
                None => continue,
            },
        };
        let Some(Value::Array(blocks)) = content else {
            continue;
        };
        for block in blocks {
            let Some(b) = block
                .as_object()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
            else {
                continue;
            };
            let input = match b.get("input") {
                None => None,
                Some(i) if !py_truthy(i) => None,
                Some(Value::Object(o)) => Some(o),
                Some(_) => return Err(Fatal), // `.get` num não-dict: AttributeError no `.py`
            };
            if let Some(cmd) = input.and_then(|o| o.get("command")).and_then(Value::as_str) {
                if cmd.contains("handoff") && cmd.contains("--launch") {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn loop_limit(name: &str) -> i128 {
    if name == "sp-loop" || name.starts_with("sp-loop-") {
        SP_LOOP_LIMIT
    } else {
        LOOP_LIMIT
    }
}

fn effective_limit(ctx: &Ctx, tokens: i128, limit: i128, session: &Value) -> (i128, Vec<String>) {
    if tokens as f64 >= limit.min(LOOP_LIMIT) as f64 * WARN_RATIO {
        let loops = loops_ativos(ctx, session);
        if let Some(ceiling) = loops.iter().map(|name| loop_limit(name)).min() {
            return (limit.min(ceiling), loops);
        }
    }
    (limit, vec![])
}

fn stop(
    ctx: &Ctx,
    session: &Value,
    sid: &str,
    tokens: i128,
    limit: i128,
    transcript: &str,
) -> R<Option<String>> {
    let (limit, loops) = effective_limit(ctx, tokens, limit, session);
    if tokens < limit || handoff_feito(transcript)? {
        return Ok(None);
    }
    let mut expired = false;
    for nome in &loops {
        match pending_handoff::status(&ctx.loops_dir, nome, ctx.now) {
            pending_handoff::Status::Recent(_) => return Ok(None),
            pending_handoff::Status::Expired(_) => {
                pending_handoff::clear(&ctx.loops_dir, nome);
                expired = true;
            }
            pending_handoff::Status::Unreadable(_) | pending_handoff::Status::Future(_) => {
                pending_handoff::clear(&ctx.loops_dir, nome);
                expired = true;
            }
            pending_handoff::Status::None => {}
        }
    }
    let text = match loops.first() {
        Some(nome) => limite_loop(tokens, limit, nome),
        None => limite_texto(
            tokens,
            limit,
            bound_sp_doing(&ctx.marker_dir, sid)?.as_deref(),
        ),
    };
    let text = if expired {
        format!("handoff não consumido: {text}")
    } else {
        text
    };
    let reason = text.replace(" Não repitas este aviso.", "");
    Ok(Some(format!(
        "{{\"decision\": \"block\", \"reason\": {}}}",
        dumps_str(&reason)
    )))
}

/// Saída do hook (JSON de uma linha, sem `\n`) ou `None`.
pub(crate) fn hook(ctx: &Ctx, payload: &Value) -> R<Option<String>> {
    let obj = payload.as_object().ok_or(Fatal)?;
    let truthy = |key: &str| obj.get(key).filter(|v| py_truthy(v));
    let (Some(session), Some(transcript)) = (truthy("session_id"), truthy("transcript_path"))
    else {
        return Ok(None);
    };
    if truthy("agent_id").is_some() {
        return Ok(None); // subagente: partilha o `session_id` do principal
    }
    let sid = py_str(session);
    let event = obj.get("hook_event_name");
    if event.and_then(Value::as_str) == Some("UserPromptSubmit") {
        bind_sp(
            &ctx.marker_dir,
            &sid,
            obj.get("prompt").unwrap_or(&Value::Null),
        )?;
    }
    let tokens = match context_tokens(transcript.as_str().ok_or(Fatal)?)? {
        Some(t) => t,
        None => return Ok(None),
    };
    let (limit, local_warn) = if ctx.local {
        local_session_limits(&ctx.modelos_path)
    } else {
        (default_limit(ctx), None)
    };
    if event.and_then(Value::as_str) == Some("Stop") {
        return stop(
            ctx,
            session,
            &sid,
            tokens,
            limit,
            transcript.as_str().ok_or(Fatal)?,
        );
    }
    let (limit, loops) = effective_limit(ctx, tokens, limit, session);
    let level = match state(tokens, limit) {
        "limite" => "limite",
        _ if ctx.local && loops.is_empty() => match local_warn {
            Some(w) if tokens >= w => "aviso",
            _ => "ok",
        },
        other => other,
    };
    match level {
        "ok" => Ok(None),
        "aviso" => {
            if !claim(&ctx.marker_dir, &sid, "aviso")? {
                return Ok(None);
            }
            let msg = format!(
                "[context-guard] contexto em {} de {}: handoff perto.",
                k(tokens),
                k(limit)
            );
            let event = event
                .filter(|v| py_truthy(v))
                .map_or_else(|| "\"UserPromptSubmit\"".to_string(), dumps);
            Ok(Some(context_out(&event, &msg)))
        }
        _ => {
            if !claim(&ctx.marker_dir, &sid, "limite")? {
                return Ok(None);
            }
            let event = event
                .filter(|v| py_truthy(v))
                .map_or_else(|| "\"UserPromptSubmit\"".to_string(), dumps);
            let text = match loops.first() {
                Some(nome) => limite_loop(tokens, limit, nome),
                None => limite_texto(
                    tokens,
                    limit,
                    bound_sp_doing(&ctx.marker_dir, &sid)?.as_deref(),
                ),
            };
            Ok(Some(context_out(&event, &text)))
        }
    }
}

// ---------- CLI ----------

fn is_negative_number(s: &str) -> bool {
    s.strip_prefix('-').is_some_and(|r| {
        !r.is_empty()
            && r.chars().all(|c| c.is_ascii_digit() || c == '.')
            && r.chars().any(|c| c.is_ascii_digit())
    })
}

/// Opções do modo CLI; `--tokens` liga a medição directa (sem transcript).
#[derive(Default)]
struct Opcoes {
    transcript: Option<String>,
    limit: Option<i128>,
    tokens: Option<i128>,
    local: bool,
    handoff: bool,
    json: bool,
    stdin_json: bool,
    estimar: bool,
    ficheiros: Vec<String>,
}

/// `--transcript P [--limit N]` e `--tokens N [--limit N | --local] [--handoff]`
/// (prefixos únicos e `=` aceites, como o argparse); `Err` = uso inválido.
fn parse_args(args: &[String]) -> Result<Opcoes, String> {
    const OPTS: [(&str, bool); 10] = [
        ("--transcript", true),
        ("--limit", true),
        ("--tokens", true),
        ("--local", false),
        ("--handoff", false),
        ("--json", false),
        ("--limite", true),
        ("--stdin-json", false),
        ("--estimar", false),
        ("--ficheiro", true),
    ];
    let mut o = Opcoes::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if !a.starts_with("--") || a.len() == 2 {
            return Err(format!("argumento não suportado: {a}"));
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (a.as_str(), None),
        };
        let cands: Vec<(&str, bool)> = OPTS
            .iter()
            .copied()
            .filter(|(o, _)| *o == name)
            .chain(
                OPTS.iter()
                    .copied()
                    .filter(|(o, _)| o.starts_with(name) && *o != name)
                    .take(2),
            )
            .collect();
        let (opt, com_valor) = match cands.as_slice() {
            [one] => *one,
            [(exact, p), ..] if *exact == name => (name, *p),
            _ => return Err(format!("opção não suportada: {name}")),
        };
        if !com_valor {
            if inline.is_some() {
                return Err(format!("{opt}: não leva valor"));
            }
            match opt {
                "--local" => o.local = true,
                "--json" => o.json = true,
                "--stdin-json" => o.stdin_json = true,
                "--estimar" => o.estimar = true,
                _ => o.handoff = true,
            }
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => match args.get(i) {
                Some(v) if !v.starts_with('-') || is_negative_number(v) => {
                    i += 1;
                    v.clone()
                }
                _ => return Err(format!("{opt}: falta o valor")),
            },
        };
        match opt {
            "--transcript" => o.transcript = Some(value),
            "--limit" | "--limite" => {
                o.limit = Some(
                    py_parse_int(&value)
                        .ok_or_else(|| format!("{opt}: valor inválido: {value}"))?,
                )
            }
            "--ficheiro" => o.ficheiros.push(value),
            _ => {
                o.tokens = Some(
                    py_parse_int(&value)
                        .ok_or_else(|| format!("--tokens: valor inválido: {value}"))?,
                )
            }
        }
    }
    Ok(o)
}

fn local_tokens(path: &Path, key: &str) -> Result<Option<i128>, String> {
    let raw = fs::read(path).map_err(|_| "config não encontrada".to_string())?;
    let data: Value = serde_json::from_slice(&raw).map_err(|e| format!("config inválida: {e}"))?;
    let (section, name) = match data.get("local_limits").filter(|l| l.is_object()) {
        Some(_) => ("local_limits", key),
        None => (
            "pi",
            LOCAL_LIMIT_KEYS
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(key, |(_, old)| *old),
        ),
    };
    match data.get(section).and_then(|s| s.get(name)) {
        None => Ok(None),
        Some(v) => match v.as_i64() {
            Some(n) if n > 0 => Ok(Some(n as i128)),
            _ => Err(format!(
                "{section}.{name} tem de ser um inteiro > 0 (tokens), não {v}"
            )),
        },
    }
}

fn local_thresholds(path: &Path, limite: i128) -> Result<(Option<i128>, Option<i128>), String> {
    let warn = local_tokens(path, "warn")?;
    let handoff = local_tokens(path, "handoff")?;
    if let Some(h) = handoff.filter(|h| *h > limite) {
        return Err(format!(
            "limite local de handoff ({h}) acima do contexto ({limite})"
        ));
    }
    let ceiling = handoff.unwrap_or(limite);
    if let Some(w) = warn.filter(|w| *w >= ceiling) {
        return Err(format!(
            "aviso local ({w}) tem de ser menor que o handoff ou o contexto ({ceiling})"
        ));
    }
    Ok((warn, handoff))
}

fn local_session_limits(path: &Path) -> (i128, Option<i128>) {
    let read = || -> Result<Option<(i128, Option<i128>)>, String> {
        let Some(context) = local_tokens(path, "context")? else {
            return Ok(None);
        };
        let (warn, handoff) = local_thresholds(path, context)?;
        let handoff = handoff.unwrap_or((context as f64 * HANDOFF_RATIO) as i128);
        Ok(Some((handoff, warn)))
    };
    read().ok().flatten().unwrap_or((LOCAL_HANDOFF, None))
}

const BYTES_PER_TOKEN: u64 = 4;

fn configured_limit(path: &Path) -> Option<i128> {
    let data: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    data.get("context")?
        .get("limit")?
        .as_i64()
        .filter(|n| *n > 0)
        .map(i128::from)
}

fn default_limit(ctx: &Ctx) -> i128 {
    limit_of(
        &ctx.limit_env,
        configured_limit(&ctx.modelos_path).unwrap_or(DEFAULT_LIMIT),
    )
}

/// Limite do modo de medição: flag, `--local` (`local_limits.context`), ambiente, `context.limit`, defeito.
fn limite_medicao(o: &Opcoes, ctx: &Ctx) -> Result<i128, String> {
    if let Some(l) = o.limit.filter(|l| *l > 0) {
        return Ok(l);
    }
    if o.local {
        if let Some(v) = local_tokens(&ctx.modelos_path, "context")? {
            return Ok(v);
        }
    }
    Ok(default_limit(ctx))
}

fn stdin_tokens(raw: &[u8]) -> Result<i128, String> {
    serde_json::from_slice::<Value>(raw)
        .ok()
        .and_then(|v| v.get("tokens").and_then(Value::as_u64))
        .map(i128::from)
        .ok_or_else(|| "--stdin-json: esperado {\"tokens\": <inteiro >= 0>}".to_string())
}

fn estimate_tokens(files: &[String]) -> Option<i128> {
    let bytes: u64 = files
        .iter()
        .filter_map(|f| fs::metadata(f).ok())
        .filter(fs::Metadata::is_file)
        .map(|m| m.len())
        .sum();
    (bytes > 0).then(|| i128::from(bytes.div_ceil(BYTES_PER_TOKEN)))
}

/// Executa o comando. Devolve `(stdout, stderr, rc)`; `stdin` só se lê em modo hook.
pub fn run(args: &[String], ctx: &Ctx, stdin: impl FnOnce() -> Vec<u8>) -> (String, String, i32) {
    let parsed = if args.is_empty() {
        Ok(Opcoes::default())
    } else {
        parse_args(args)
    };
    let o = match parsed {
        Ok(p) => p,
        Err(e) => return (String::new(), format!("kf context-guard: {e}\n"), 2),
    };
    let mut stdin = Some(stdin);
    let mut measured = o.tokens;
    let mut suffix = "";
    if measured.is_none() && o.stdin_json {
        match stdin_tokens(&stdin.take().map(|f| f()).unwrap_or_default()) {
            Ok(t) => measured = Some(t),
            Err(e) => return (String::new(), format!("kf context-guard: {e}\n"), 2),
        }
    }
    let has_transcript = o.transcript.as_ref().is_some_and(|t| !t.is_empty());
    if measured.is_none() && o.estimar && !has_transcript {
        let Some(t) = estimate_tokens(&o.ficheiros) else {
            return (String::new(), "sem dados para estimar\n".into(), 1);
        };
        measured = Some(t);
        suffix = " estimado";
    }
    if let Some(tokens) = measured {
        return match limite_medicao(&o, ctx) {
            Ok(limite) => {
                let (aviso, handoff) = if o.local && o.limit.filter(|l| *l > 0).is_none() {
                    match local_thresholds(&ctx.modelos_path, limite) {
                        Ok(v) => v,
                        Err(e) => return (String::new(), format!("erro: {e}\n"), 2),
                    }
                } else {
                    (None, None)
                };
                let estado = if o.handoff {
                    let alvo = handoff.map_or(limite as f64 * HANDOFF_RATIO, |h| h as f64);
                    if tokens as f64 >= alvo {
                        "handoff"
                    } else {
                        "ok"
                    }
                } else if let Some(a) = aviso {
                    if tokens >= limite {
                        "limite"
                    } else if tokens >= a {
                        "aviso"
                    } else {
                        "ok"
                    }
                } else {
                    state(tokens, limite)
                };
                if o.json {
                    let saida = crate::agent_out::AgentOut::new(
                        estado == "ok",
                        format!("contexto em {tokens} de {limite} ({estado}){suffix}"),
                        if estado == "ok" {
                            "continua"
                        } else {
                            "handoff agora"
                        },
                    );
                    return (format!("{}\n", saida.json()), String::new(), 0);
                }
                (format!("{tokens} {estado}{suffix}\n"), String::new(), 0)
            }
            Err(e) => (String::new(), format!("erro: {e}\n"), 2),
        };
    }
    if let Some(t) = o.transcript.as_ref().filter(|t| !t.is_empty()) {
        return match context_tokens(t) {
            Ok(Some(tokens)) => {
                let limit = match limite_medicao(&o, ctx) {
                    Ok(l) => l,
                    Err(e) => return (String::new(), format!("erro: {e}\n"), 2),
                };
                let estado = state(tokens, limit);
                if o.json {
                    let saida = crate::agent_out::AgentOut::new(
                        estado == "ok",
                        format!("contexto em {tokens} de {limit} ({estado})"),
                        if estado == "ok" {
                            "continua"
                        } else {
                            "handoff agora"
                        },
                    );
                    return (format!("{}\n", saida.json()), String::new(), 0);
                }
                (format!("{tokens} {estado}\n"), String::new(), 0)
            }
            Ok(None) => (String::new(), "sem usage no transcript\n".into(), 1),
            Err(_) => (String::new(), "erro a ler o transcript\n".into(), 1),
        };
    }
    if o.json {
        let saida =
            crate::agent_out::AgentOut::new(true, "sem medição", "usa --transcript ou --tokens");
        return (format!("{}\n", saida.json()), String::new(), 0);
    }
    let out = stdin
        .take()
        .and_then(|f| String::from_utf8(f()).ok())
        .and_then(|s| serde_json::from_str::<Value>(if s.is_empty() { "{}" } else { &s }).ok())
        .and_then(|p| hook(ctx, &p).ok().flatten());
    (
        out.map(|o| format!("{o}\n")).unwrap_or_default(),
        String::new(),
        0,
    )
}

/// `Ctx` do processo real: variáveis de ambiente, `tempfile.gettempdir()` e `~/.claude/loops`.
pub fn ctx_from_env(env: impl Fn(&str) -> Option<String>) -> Ctx {
    let loops_dir = env("SB_LOOPS_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env("HOME").unwrap_or_default())
                .join(".claude")
                .join("loops")
        });
    Ctx {
        limit_env: crate::session::first(&env, &crate::session::CONTEXT_LIMIT_VARS),
        local: env("KF_LOCAL").is_some_and(|v| v == "1"),
        modelos_path: env("KF_MODELOS_JSON")
            .filter(|s| !s.is_empty())
            .map_or_else(PathBuf::new, PathBuf::from),
        marker_dir: gettempdir(&env).join("claude-context-guard"),
        loops_dir,
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64()),
        pids: Box::new(pids_ancestrais),
    }
}

/// Como `tempfile.gettempdir()`: `TMPDIR`/`TEMP`/`TMP`, depois `/tmp`, `/var/tmp`, `/usr/tmp`, o cwd; o 1.º onde se escreve.
fn gettempdir(env: &impl Fn(&str) -> Option<String>) -> PathBuf {
    let mut cands: Vec<PathBuf> = ["TMPDIR", "TEMP", "TMP"]
        .iter()
        .filter_map(|v| env(v))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    cands.extend(["/tmp", "/var/tmp", "/usr/tmp"].map(PathBuf::from));
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd);
    }
    let probe = format!("kf-probe-{}", std::process::id());
    cands
        .into_iter()
        .find(|d| {
            let f = d.join(&probe);
            let ok = d.is_dir()
                && OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&f)
                    .is_ok();
            let _ = fs::remove_file(&f);
            ok
        })
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);

    fn tmp() -> PathBuf {
        kf_test::scratch(&format!("cg-{}", N.fetch_add(1, Ordering::SeqCst)))
    }

    fn ctx(root: &Path) -> Ctx {
        Ctx {
            limit_env: Some("115000".into()),
            local: false,
            modelos_path: root.join("modelos.json"),
            marker_dir: root.join("m"),
            loops_dir: root.join("loops"),
            now: 1_000.0,
            pids: Box::new(|| vec![42, 7]),
        }
    }

    fn usage(tokens: i64) -> String {
        format!("{{\"type\": \"assistant\", \"message\": {{\"usage\": {{\"input_tokens\": {tokens}}}}}}}\n")
    }

    fn payload(root: &Path, tokens: i64, event: &str, extra: &str) -> Value {
        let t = root.join("t.jsonl");
        fs::write(&t, usage(tokens)).unwrap();
        serde_json::from_str(&format!("{{\"session_id\": \"s1\", \"transcript_path\": {}, \"hook_event_name\": \"{event}\"{extra}}}", dumps_str(&t.to_string_lossy()))).unwrap()
    }

    #[test]
    fn replay_de_sessao_longa_forca_handoff_ate_ao_lancamento() {
        const LIMITE: i64 = DEFAULT_LIMIT as i64;
        let r = tmp();
        let mut c = ctx(&r);
        c.limit_env = None;
        let t = r.join("t.jsonl");
        let mut body = String::new();
        let mut first_warning = None;
        let mut blocks = 0;
        for tokens in (10..=335).step_by(5).map(|k| k * 1000) {
            body.push_str(&usage(tokens));
            body.push_str("{\"type\": \"user\", \"message\": {\"content\": \"continua\"}}\n");
            fs::write(&t, &body).unwrap();
            let mk = |event: &str, extra: &str| -> Value {
                serde_json::from_str(&format!("{{\"session_id\": \"s1\", \"transcript_path\": {}, \"hook_event_name\": \"{event}\"{extra}}}", dumps_str(&t.to_string_lossy()))).unwrap()
            };
            if let Some(out) = hook(&c, &mk("PostToolUse", "")).unwrap() {
                if tokens < LIMITE {
                    assert!(out.contains("additionalContext") && !out.contains("systemMessage"));
                    first_warning.get_or_insert(tokens);
                }
            }
            let stop = hook(&c, &mk("Stop", ", \"stop_hook_active\": true")).unwrap();
            if tokens < LIMITE {
                assert_eq!(stop, None, "{tokens}");
            } else {
                assert!(
                    stop.unwrap().contains("\"decision\": \"block\""),
                    "{tokens}"
                );
                blocks += 1;
            }
        }
        assert_eq!(first_warning, Some(285_000));
        assert_eq!(blocks, 8);
        let call = "{\"type\": \"assistant\", \"message\": {\"content\": [{\"type\": \"tool_use\", \"input\": {\"command\": \"kf sp-handoff --launch x.md --auto\"}}]}}\n";
        body.push_str(call);
        body.push_str(&usage(LIMITE + 35_000));
        fs::write(&t, &body).unwrap();
        let p: Value = serde_json::from_str(&format!(
            "{{\"session_id\": \"s1\", \"transcript_path\": {}, \"hook_event_name\": \"Stop\"}}",
            dumps_str(&t.to_string_lossy())
        ))
        .unwrap();
        assert_eq!(hook(&c, &p).unwrap(), None);
    }

    #[test]
    fn tokens_somam_os_tres_campos_e_ignoram_sidechain() {
        let r = tmp();
        let t = r.join("t.jsonl");
        let side = "{\"type\": \"assistant\", \"isSidechain\": true, \"message\": {\"usage\": {\"input_tokens\": 9999}}}";
        fs::write(&t, format!("{}{side}\nnão é json\n[1]\n", usage(500))).unwrap();
        assert_eq!(context_tokens(t.to_str().unwrap()).unwrap(), Some(500));
        fs::write(&t, "{\"type\": \"assistant\", \"message\": {\"usage\": {\"input_tokens\": 1, \"cache_read_input_tokens\": 20, \"cache_creation_input_tokens\": 300}}}\n").unwrap();
        assert_eq!(context_tokens(t.to_str().unwrap()).unwrap(), Some(321));
        assert_eq!(context_tokens("/nao/existe").unwrap(), None);
    }

    #[test]
    fn tokens_crescem_a_janela_em_ficheiros_grandes() {
        let r = tmp();
        let t = r.join("t.jsonl");
        fs::write(&t, format!("{}{}\n", usage(777), "x".repeat(200_000))).unwrap();
        assert_eq!(context_tokens(t.to_str().unwrap()).unwrap(), Some(777));
    }

    #[test]
    fn perfis_pi_e_claude_code_tem_valores_diferentes() {
        assert_eq!((DEFAULT_LIMIT, LOOP_LIMIT), (300_000, 115_000));
        assert_eq!(warn_de(DEFAULT_LIMIT) as i128, 285_000);
        assert_eq!(
            (state(284_999, DEFAULT_LIMIT), state(285_000, DEFAULT_LIMIT)),
            ("ok", "aviso")
        );
        let efetivo = 100_000;
        assert_eq!(state(99_999, efetivo), "aviso");
        assert_eq!(state(efetivo, efetivo), "limite");
        assert_eq!((efetivo as f64 * HANDOFF_RATIO) as i128, 72_500);
        assert_eq!(warn_de(200_000) as i128, 185_000);
        assert_eq!(warn_de(20_000) as i128, 16_000);
    }

    #[test]
    fn sp_loop_has_a_higher_ceiling_than_other_loops() {
        assert_eq!(loop_limit("sp-loop"), 150_000);
        assert_eq!(loop_limit("sp-loop-foodlister"), 150_000);
        assert_eq!(loop_limit("ronda"), 115_000);
        assert_eq!(loop_limit("manutencao"), 115_000);
        assert_eq!(warn_de(SP_LOOP_LIMIT) as i128, 135_000);
    }

    #[test]
    fn limiares_e_env() {
        for (t, e) in [
            (0, "ok"),
            (284_999, "ok"),
            (285_000, "aviso"),
            (299_999, "aviso"),
            (300_000, "limite"),
        ] {
            assert_eq!(state(t, DEFAULT_LIMIT), e);
        }
        for (raw, e) in [
            (None, 300_000),
            (Some(""), 300_000),
            (Some("abc"), 300_000),
            (Some("0"), 300_000),
            (Some("-5"), 300_000),
            (Some("50000"), 50_000),
            (Some(" 7 "), 7),
        ] {
            assert_eq!(limit_of(&raw.map(String::from), DEFAULT_LIMIT), e);
        }
    }

    #[test]
    fn marker_sanitiza_o_session_id() {
        assert_eq!(
            marker_path(Path::new("/m"), "a/b c", "aviso"),
            PathBuf::from("/m/a_b_c.aviso")
        );
    }

    #[test]
    fn aviso_e_limite_uma_vez_por_sessao() {
        let r = tmp();
        let c = ctx(&r);
        assert_eq!(
            hook(&c, &payload(&r, 1000, "PostToolUse", "")).unwrap(),
            None
        );
        let out = hook(&c, &payload(&r, 110_000, "PostToolUse", ""))
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "{\"hookSpecificOutput\": {\"hookEventName\": \"PostToolUse\", \"additionalContext\": \"[context-guard] contexto em 110K de 115K: handoff perto.\"}}"
        );
        assert_eq!(
            hook(&c, &payload(&r, 110_000, "PostToolUse", "")).unwrap(),
            None
        );
        let out = hook(&c, &payload(&r, 130_000, "PostToolUse", ""))
            .unwrap()
            .unwrap();
        assert!(
            out.contains("\"hookEventName\": \"PostToolUse\"")
                && out.contains("Contexto 130K >= limite 115K")
                && out.contains("N\\u00e3o repitas")
        );
        assert!(out.contains("/handoff") && !out.contains("sp-handoff"));
        assert_eq!(
            hook(&c, &payload(&r, 130_000, "PostToolUse", "")).unwrap(),
            None
        );
    }

    #[test]
    fn sp_em_doing_manda_sp_handoff_e_fora_de_doing_cai_para_handoff() {
        let r = tmp();
        let c = ctx(&r);
        let sp = r.join("meu-sp.md");
        fs::write(&sp, "---\nstatus: Doing\n---\n# x").unwrap();
        let extra = format!(
            ", \"prompt\": {}",
            dumps_str(&format!("/michi {}", sp.display()))
        );
        hook(&c, &payload(&r, 1000, "UserPromptSubmit", &extra)).unwrap();
        assert_eq!(
            fs::read_to_string(c.marker_dir.join("s1.sp")).unwrap(),
            sp.to_string_lossy()
        );
        let out = hook(&c, &payload(&r, 130_000, "PostToolUse", ""))
            .unwrap()
            .unwrap();
        let esc = dumps_str(&sp.display().to_string());
        let esc = &esc[1..esc.len() - 1];
        assert!(
            !out.contains("/reflect fase")
                && out.contains(&format!("kf sp-handoff --launch {} --auto", esc))
        );
        let r2 = tmp();
        let c2 = ctx(&r2);
        let sp2 = r2.join("meu-sp.md");
        fs::write(&sp2, "---\nstatus: Done\n---\n").unwrap();
        bind_sp(
            &c2.marker_dir,
            "s1",
            &Value::String(format!("/michi {}", sp2.display())),
        )
        .unwrap();
        let out = hook(&c2, &payload(&r2, 130_000, "PostToolUse", ""))
            .unwrap()
            .unwrap();
        assert!(!out.contains("sp-handoff") && out.contains("/handoff"));
    }

    #[test]
    fn bind_sp_so_aceita_michi_com_md() {
        let r = tmp();
        let m = r.join("m");
        for p in [
            Value::String("/michi sem-extensao".into()),
            Value::String("outra coisa".into()),
            Value::Null,
            Value::String("/michi .md".into()),
        ] {
            bind_sp(&m, "s", &p).unwrap();
        }
        assert!(!m.exists());
        bind_sp(&m, "s", &Value::String("  \"/michi /x/y z.md\"  ".into())).unwrap();
        assert_eq!(fs::read_to_string(m.join("s.sp")).unwrap(), "/x/y z.md");
    }

    #[test]
    fn payload_incompleto_subagente_e_transcript_inexistente() {
        let r = tmp();
        let c = ctx(&r);
        for falta in ["session_id", "transcript_path"] {
            let mut p = payload(&r, 130_000, "PostToolUse", "");
            p.as_object_mut().unwrap().remove(falta);
            assert_eq!(hook(&c, &p).unwrap(), None);
        }
        assert_eq!(
            hook(
                &c,
                &payload(&r, 130_000, "PostToolUse", ", \"agent_id\": \"a1\"")
            )
            .unwrap(),
            None
        );
        assert!(!c.marker_dir.exists());
        let mut p = payload(&r, 1, "PostToolUse", "");
        p["transcript_path"] = Value::String("/nao/existe".into());
        assert_eq!(hook(&c, &p).unwrap(), None);
        assert!(hook(&c, &Value::Array(vec![])).is_err());
    }

    #[test]
    fn loop_ativo_baixa_o_teto_para_o_limite_do_claude_code() {
        let r = tmp();
        let mut c = ctx(&r);
        c.limit_env = Some("300000".into());
        fs::create_dir_all(&c.loops_dir).unwrap();
        fs::write(
            c.loops_dir.join("ronda.json"),
            "{\"skill\": \"ronda\", \"fim\": 9999999999, \"sessao\": \"s1\"}",
        )
        .unwrap();
        fs::write(
            c.loops_dir.join("outra.json"),
            "{\"skill\": \"outra\", \"fim\": 9999999999, \"sessao\": \"s2\"}",
        )
        .unwrap();
        fs::write(
            c.loops_dir.join("velha.json"),
            "{\"skill\": \"velha\", \"fim\": 5, \"sessao\": \"s1\"}",
        )
        .unwrap();
        let out = hook(&c, &payload(&r, 150_000, "PostToolUse", ""))
            .unwrap()
            .unwrap();
        assert!(
            out.contains("loop /ronda ativo") && out.contains("kf loop-handoff --loop ronda"),
            "{out}"
        );
    }

    #[test]
    fn dono_por_pid_ancestral_e_skill_em_falta() {
        let r = tmp();
        let c = ctx(&r);
        fs::create_dir_all(&c.loops_dir).unwrap();
        fs::write(
            c.loops_dir.join("a.json"),
            "{\"skill\": \"a\", \"fim\": 9999999999, \"pid\": 42}",
        )
        .unwrap();
        assert_eq!(loops_ativos(&c, &Value::String("x".into())), vec!["a"]);
        fs::write(
            c.loops_dir.join("b.json"),
            "{\"fim\": 9999999999, \"pid\": 7}",
        )
        .unwrap();
        assert!(loops_ativos(&c, &Value::String("x".into())).is_empty());
        assert!(pids_ancestrais().contains(&i64::from(std::process::id())));
    }

    #[test]
    fn arranque_do_michi_nao_forca_handoff_abaixo_do_aviso() {
        let r = tmp();
        let mut c = ctx(&r);
        c.limit_env = None;
        let p = payload(
            &r,
            200_000,
            "UserPromptSubmit",
            ", \"prompt\": \"/michi meu-sp\"",
        );
        assert_eq!(hook(&c, &p).unwrap(), None);
    }

    #[test]
    fn stop_bloqueia_so_acima_do_limite_e_sem_handoff() {
        let r = tmp();
        let c = ctx(&r);
        assert_eq!(hook(&c, &payload(&r, 1000, "Stop", "")).unwrap(), None);
        for extra in ["", ", \"stop_hook_active\": true"] {
            for _ in 0..3 {
                let out = hook(&c, &payload(&r, 130_000, "Stop", extra))
                    .unwrap()
                    .unwrap();
                assert!(out.starts_with("{\"decision\": \"block\""));
            }
        }
        let out = hook(&c, &payload(&r, 130_000, "Stop", ""))
            .unwrap()
            .unwrap();
        assert!(
            out.starts_with("{\"decision\": \"block\", \"reason\": ")
                && out.contains("Contexto 130K")
                && !out.contains("repitas")
        );
        let t = r.join("t.jsonl");
        let call = "{\"type\": \"assistant\", \"message\": {\"content\": [{\"type\": \"tool_use\", \"input\": {\"command\": \"python -I scripts/sp-handoff.py --launch x.md --auto\"}}]}}\n";
        fs::write(&t, format!("{call}{}", usage(130_000))).unwrap();
        let p: Value = serde_json::from_str(&format!(
            "{{\"session_id\": \"s1\", \"transcript_path\": {}, \"hook_event_name\": \"Stop\"}}",
            dumps_str(&t.to_string_lossy())
        ))
        .unwrap();
        assert_eq!(hook(&c, &p).unwrap(), None);
        fs::write(
            &t,
            "{\"type\": \"user\", \"message\": \"corre handoff.py --launch\"}\n",
        )
        .unwrap();
        assert!(!handoff_feito(t.to_str().unwrap()).unwrap());
    }

    #[test]
    fn dumps_imita_o_python() {
        assert_eq!(
            dumps_str("Não \"é\"\n😀\u{7f}"),
            "\"N\\u00e3o \\\"é\\\"\\n\\ud83d\\ude00\u{7f}\"".replace("é", "\\u00e9")
        );
    }

    #[test]
    fn pi_aviso_e_handoff_absolutos() {
        let r = tmp();
        let c = ctx(&r);
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        fs::write(
            &c.modelos_path,
            "{\"pi\": {\"contexto_efetivo\": 125000, \"aviso\": 90000, \"handoff\": 115000}}",
        )
        .unwrap();
        for (t, aviso, handoff) in [
            ("89999", "ok", "ok"),
            ("90000", "aviso", "ok"),
            ("114999", "aviso", "ok"),
            ("115000", "aviso", "handoff"),
            ("125000", "limite", "handoff"),
        ] {
            let m = run(&a(&["--tokens", t, "--local"]), &c, Vec::new).0;
            assert_eq!(m, format!("{t} {aviso}\n"));
            let h = run(&a(&["--tokens", t, "--local", "--handoff"]), &c, Vec::new).0;
            assert_eq!(h, format!("{t} {handoff}\n"));
        }
        fs::write(
            &c.modelos_path,
            "{\"pi\": {\"contexto_efetivo\": 125000, \"aviso\": 120000, \"handoff\": 115000}}",
        )
        .unwrap();
        assert_eq!(run(&a(&["--tokens", "1", "--local"]), &c, Vec::new).2, 2);
        fs::write(
            &c.modelos_path,
            "{\"pi\": {\"contexto_efetivo\": 100000, \"handoff\": 115000}}",
        )
        .unwrap();
        assert_eq!(run(&a(&["--tokens", "1", "--local"]), &c, Vec::new).2, 2);
    }

    #[test]
    fn local_limits_replace_the_old_pi_keys() {
        let r = tmp();
        let c = ctx(&r);
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        fs::write(
            &c.modelos_path,
            r#"{"local_limits": {"context": 262144, "handoff": 200000}, "pi": {"contexto_efetivo": 1000, "handoff": 500}}"#,
        )
        .unwrap();
        for (t, want) in [("199999", "ok"), ("200000", "handoff")] {
            let got = run(&a(&["--tokens", t, "--local", "--handoff"]), &c, Vec::new).0;
            assert_eq!(got, format!("{t} {want}\n"));
        }
        fs::write(&c.modelos_path, r#"{"local_limits": {"context": 0}}"#).unwrap();
        let (_, e, rc) = run(&a(&["--tokens", "1", "--local"]), &c, Vec::new);
        assert_eq!(rc, 2);
        assert!(e.contains("local_limits.context tem de ser"), "{e}");
    }

    #[test]
    fn local_session_hands_off_at_the_local_limit_without_warnings() {
        let r = tmp();
        let mut c = ctx(&r);
        c.local = true;
        c.limit_env = Some("300000".into());
        let check = |config: &str| {
            fs::write(&c.modelos_path, config).unwrap();
            let _ = fs::remove_dir_all(&c.marker_dir);
            for event in ["UserPromptSubmit", "Stop"] {
                assert_eq!(hook(&c, &payload(&r, 199_999, event, "")).unwrap(), None);
                let out = hook(&c, &payload(&r, 200_000, event, "")).unwrap().unwrap();
                assert!(out.contains("handoff"), "{out}");
            }
        };
        check(r#"{"local_limits": {"context": 262144, "handoff": 200000}}"#);
        check(r#"{"pi": {"contexto_efetivo": 262144, "handoff": 200000}}"#);
        check("{}");
        check("broken");
        fs::write(
            &c.modelos_path,
            r#"{"local_limits": {"context": 262144, "handoff": 200000, "warn": 150000}}"#,
        )
        .unwrap();
        let out = hook(&c, &payload(&r, 150_000, "UserPromptSubmit", ""));
        assert!(out.unwrap().unwrap().contains("handoff perto"));
    }

    #[test]
    fn cli_transcript_limit_e_erros() {
        let r = tmp();
        let c = ctx(&r);
        let t = r.join("t.jsonl");
        fs::write(&t, usage(110_000)).unwrap();
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let tp = t.to_string_lossy().to_string();
        assert_eq!(
            run(
                &a(&["--transcript", &tp, "--limit", "125000"]),
                &c,
                Vec::new
            ),
            ("110000 aviso\n".into(), String::new(), 0)
        );
        assert_eq!(
            run(&a(&["--trans", &tp, "--limit=0"]), &c, Vec::new).0,
            "110000 aviso\n"
        );
        let mut c2 = ctx(&r);
        c2.limit_env = Some("1000".into());
        assert_eq!(
            run(&a(&["--transcript", &tp, "--limit", "0"]), &c2, Vec::new).0,
            "110000 limite\n"
        );
        fs::write(&t, "{}\n").unwrap();
        let (o, e, rc) = run(&a(&["--transcript", &tp]), &c, Vec::new);
        assert!((o.as_str(), rc) == ("", 1) && e.contains("sem usage no transcript"));
        assert_eq!(run(&a(&["--nope"]), &c, Vec::new).2, 2);
        assert_eq!(
            run(&[], &c, || b"{n\xc3\xa3o json".to_vec()),
            (String::new(), String::new(), 0)
        );
        assert_eq!(run(&[], &c, Vec::new).2, 0);
    }

    #[test]
    fn cli_json_esquema_estavel() {
        let r = tmp();
        let c = ctx(&r);
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let esquema = |out: &str| -> Value { serde_json::from_str(out.trim()).unwrap() };

        let (out, _, rc) = run(
            &a(&["--json", "--tokens", "50000", "--limit", "115000"]),
            &c,
            Vec::new,
        );
        assert_eq!(rc, 0);
        let v = esquema(&out);
        assert_eq!(v["ok"], serde_json::json!(true));
        assert!(v["reason"].as_str().unwrap().contains("50000"));
        assert_eq!(v["next"], serde_json::json!("continua"));

        let (out, _, rc) = run(
            &a(&["--json", "--tokens", "110000", "--limit", "115000"]),
            &c,
            Vec::new,
        );
        assert_eq!(rc, 0);
        let v = esquema(&out);
        assert_eq!(v["ok"], serde_json::json!(false));
        assert_eq!(v["next"], serde_json::json!("handoff agora"));

        let (out, _, rc) = run(&a(&["--json", "--limit", "1000000"]), &c, Vec::new);
        assert_eq!(rc, 0);
        let v = esquema(&out);
        assert_eq!(v["ok"], serde_json::json!(true));
        assert!(!out.trim().contains('\n'));

        let t = r.join("t.jsonl");
        fs::write(&t, usage(110_000)).unwrap();
        let tp = t.to_string_lossy().to_string();
        let (out, _, rc) = run(
            &a(&["--json", "--transcript", &tp, "--limit", "125000"]),
            &c,
            Vec::new,
        );
        assert_eq!(rc, 0);
        let v = esquema(&out);
        assert_eq!(v["ok"], serde_json::json!(false));
        assert!(v["reason"].as_str().unwrap().contains("110000"));

        let (out, _, rc) = run(&a(&["--json", "--transcript", &tp]), &c, Vec::new);
        assert_eq!(rc, 0);
        assert!(esquema(&out)["next"].as_str().is_some());
    }

    #[test]
    fn cli_tokens_medicao_local_handoff_e_limites() {
        let r = tmp();
        let mut c = ctx(&r);
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mede = |args: &[&str], c: &Ctx| run(&a(args), c, Vec::new);
        fs::write(&c.modelos_path, "{\"pi\": {\"contexto_efetivo\": 100000}}").unwrap();
        assert_eq!(
            mede(&["--tokens", "72000", "--local", "--handoff"], &c),
            ("72000 ok\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "73000", "--local", "--handoff"], &c),
            ("73000 handoff\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "80000", "--local"], &c),
            ("80000 ok\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "85000", "--local"], &c),
            ("85000 aviso\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "100000", "--local"], &c),
            ("100000 limite\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "90000", "--limit", "100000"], &c),
            ("90000 aviso\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tok=50000", "--local"], &c),
            ("50000 ok\n".into(), String::new(), 0)
        );
        fs::write(&c.modelos_path, "{}").unwrap();
        assert_eq!(
            mede(&["--tokens", "100000", "--local"], &c),
            ("100000 aviso\n".into(), String::new(), 0)
        );
        assert_eq!(
            mede(&["--tokens", "115000", "--local"], &c),
            ("115000 limite\n".into(), String::new(), 0)
        );
        fs::write(&c.modelos_path, "{\"pi\": {\"contexto_efetivo\": 0}}").unwrap();
        let (o, e, rc) = mede(&["--tokens", "1", "--local"], &c);
        assert_eq!((o.as_str(), rc), ("", 2));
        assert!(
            e.contains("pi.contexto_efetivo tem de ser um inteiro > 0"),
            "{e}"
        );
        c.modelos_path = r.join("inexistente.json");
        let (o, e, rc) = mede(&["--tokens", "90000", "--local"], &c);
        assert_eq!((o.as_str(), rc), ("", 2));
        assert!(e.contains("config não encontrada"), "{e}");
        assert_eq!(mede(&["--tokens", "90000", "--local", "x"], &c).2, 2);
        assert_eq!(mede(&["--tokens", "90000", "--local=1"], &c).2, 2);
        assert_eq!(mede(&["--tokens"], &c).2, 2);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::state;

    #[kani::proof]
    #[kani::unwind(8)]
    fn state_limit_dominates() {
        let limit: i128 = kani::any();
        let tokens: i128 = kani::any();
        kani::assume(limit > 0);
        kani::assume(tokens >= limit);
        assert!(state(tokens, limit) == "limite");
    }
}
