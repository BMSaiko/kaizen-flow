//! Auxiliares de JSON (`obj`, `s`) partilhados pelos hooks e o porte do `context-guard.py`.
//! O `kf context-guard` que corre é o de `kf_core::context_guard` (roteado em `kf/src/main.rs`);
//! o `run` deste módulo não está na dispatch e não é alcançável a partir do binário.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::cli;
use crate::json::{self, Json};
use crate::loops;
use crate::root::read_text_lf;

const DEFAULT_LIMIT: i64 = 100_000;
const WARN_RATIO: f64 = 0.85;
const HANDOFF_RATIO: f64 = 0.725;
const TAIL_SIZES: &[usize] = &[64 * 1024, 1024 * 1024, 16 * 1024 * 1024];
const USAGE_FIELDS: &[&str] = &[
    "input_tokens",
    "cache_read_input_tokens",
    "cache_creation_input_tokens",
];
const START_LIMIT: i64 = 40_000;
const LOOP_LIMIT: i64 = 100_000;

/// `re.sub(r"[^A-Za-z0-9_-]", "_", str(session_id))`.
fn seguro(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn marker_dir_padrao() -> PathBuf {
    std::env::temp_dir().join("claude-context-guard")
}

/// `marker_path`.
fn marker(marker_dir: &Path, session_id: &str, level: &str) -> PathBuf {
    marker_dir.join(format!("{}.{}", seguro(session_id), level))
}

/// `_claim`: True só na primeira chamada por sessão e nível.
fn claim(marker_dir: &Path, session_id: &str, level: &str) -> bool {
    let path = marker(marker_dir, session_id, level);
    if let Some(pai) = path.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .is_ok()
}

/// `(linhas do fim do ficheiro, janela cobre o ficheiro inteiro)`.
fn tail_lines(path: &Path, size: usize) -> std::io::Result<(Vec<Vec<u8>>, bool)> {
    let meta = std::fs::metadata(path)?;
    let total = meta.len();
    let start = total.saturating_sub(size as u64);
    let f = std::fs::File::open(path)?;
    use std::io::{Read, Seek, SeekFrom};
    let mut f = f;
    f.seek(SeekFrom::Start(start))?;
    let mut data = Vec::new();
    f.read_to_end(&mut data)?;
    let mut lines: Vec<Vec<u8>> = data.split(|b| *b == b'\n').map(|l| l.to_vec()).collect();
    if start > 0 {
        lines.remove(0); // a primeira linha da janela pode estar cortada
    }
    Ok((lines, start == 0))
}

/// `_last_usage`: tokens do último pedido do assistente (input + cache lida + cache escrita).
fn last_usage(lines: &[Vec<u8>]) -> Option<i64> {
    for raw in lines.iter().rev() {
        let Ok(v) = json::parse(&String::from_utf8_lossy(raw)) else {
            continue;
        };
        if v.get("type").and_then(Json::as_str) != Some("assistant") {
            continue;
        }
        if v.get("isSidechain")
            .is_some_and(|b| matches!(b, Json::Bool(true)))
        {
            continue;
        }
        let usage = v.get("message").and_then(|m| m.get("usage"))?;
        if usage.e_obj() {
            return Some(
                USAGE_FIELDS
                    .iter()
                    .map(|f| usage.get(f).and_then(Json::as_i64).unwrap_or(0))
                    .sum(),
            );
        }
    }
    None
}

/// `context_tokens`.
fn context_tokens(path: &Path) -> Option<i64> {
    for size in TAIL_SIZES {
        let (lines, whole) = tail_lines(path, *size).ok()?;
        let tokens = last_usage(&lines);
        if tokens.is_some() || whole {
            return tokens;
        }
    }
    None
}

/// `state`.
fn estado(tokens: i64, limit: i64) -> &'static str {
    if tokens >= limit {
        "limite"
    } else if (tokens as f64) >= limit as f64 * WARN_RATIO {
        "aviso"
    } else {
        "ok"
    }
}

fn inteiro_positivo(raw: &str, defeito: i64) -> i64 {
    raw.parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .unwrap_or(defeito)
}

/// `limit_from_env`.
fn limit_from_env(env: Option<&[(String, String)]>) -> i64 {
    match valor_env(env, "CLAUDE_CONTEXT_LIMIT") {
        Some(v) => inteiro_positivo(&v, DEFAULT_LIMIT),
        None => DEFAULT_LIMIT,
    }
}

fn valor_env(env: Option<&[(String, String)]>, chave: &str) -> Option<String> {
    match env {
        Some(pares) => pares
            .iter()
            .rev()
            .find(|(k, _)| k == chave)
            .map(|(_, v)| v.clone()),
        None => std::env::var(chave).ok(),
    }
}

/// `bind_sp`: liga a sessão ao SP quando o prompt é `/michi <caminho>.md`.
fn bind_sp(marker_dir: &Path, session_id: &str, prompt: &str) {
    let p = prompt.trim().trim_matches('"');
    if !p.to_lowercase().contains("/michi") {
        return;
    }
    let Some(caminho) = michi_sp(p) else { return };
    let path = marker(marker_dir, session_id, "sp");
    if let Some(pai) = path.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    let _ = std::fs::write(path, caminho);
}

/// `MICHI_PATTERN` (`^\s*/michi\s+(\S.*\.md)\s*$`, com IGNORECASE) sobre texto já com `strip('"')`.
fn michi_sp(prompt: &str) -> Option<String> {
    let p = prompt.trim();
    if p.len() < 6 || !p[..6].eq_ignore_ascii_case("/michi") {
        return None;
    }
    let resto = &p[6..];
    let sp = resto.trim_start();
    if sp.is_empty() || sp.starts_with(char::is_whitespace) {
        return None;
    }
    let head = sp.split('\n').next().unwrap_or(sp);
    if !sp[head.len()..].trim().is_empty() {
        return None; // `.*` não passa o newline e o resto tem de ser só espaço
    }
    let head = head.trim_end();
    if head.len() < 3 || !head.to_lowercase().ends_with(".md") {
        return None;
    }
    Some(head.trim_matches('"').to_string())
}

/// `_bound_sp_doing`.
fn bound_sp_doing(marker_dir: &Path, session_id: &str) -> Option<String> {
    let sp = std::fs::read_to_string(marker(marker_dir, session_id, "sp"))
        .ok()?
        .trim()
        .to_string();
    let head = read_text_lf(Path::new(&sp)).ok()?;
    let mut status = String::new();
    for line in head.split('\n').skip(1).take(39) {
        if line.trim() == "---" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k == "status" {
                status = v.trim().to_lowercase();
            }
        }
    }
    (status == "doing").then_some(sp)
}

fn k(n: i64) -> String {
    format!("{}K", n / 1000)
}

/// `MICHI_START` (`^\s*/michi(?:\s+(\S.*?))?\s*$`), com o argumento já com `strip`.
fn michi_start_alvo(prompt: &str) -> Option<Option<String>> {
    let p = prompt.trim();
    if p.len() < 6 || !p[..6].eq_ignore_ascii_case("/michi") {
        return None;
    }
    let resto = &p[6..];
    if resto.is_empty() {
        return Some(None);
    }
    if !resto.starts_with(char::is_whitespace) {
        return None;
    }
    Some(Some(resto.trim().to_string()))
}

fn michi_arranque(
    marker_dir: &Path,
    session_id: &str,
    payload: &Json,
    tokens: i64,
    env: Option<&[(String, String)]>,
) -> Option<Json> {
    if payload.get("hook_event_name").and_then(Json::as_str) != Some("UserPromptSubmit") {
        return None;
    }
    let prompt = payload.get("prompt").and_then(Json::as_str)?;
    let alvo = michi_start_alvo(prompt)?;
    if alvo
        .as_deref()
        .is_some_and(|a| matches!(a.to_lowercase().as_str(), "help" | "--help" | "-h" | "?"))
    {
        return None;
    }
    let limit = match valor_env(env, "CLAUDE_MICHI_START_LIMIT") {
        Some(v) => inteiro_positivo(&v, START_LIMIT),
        None => START_LIMIT,
    };
    if tokens < limit || !claim(marker_dir, session_id, "arranque") {
        return None;
    }
    let target = alvo.unwrap_or_else(|| "o SP indicado".to_string());
    let text = format!(
        "[context-guard] /michi arrancou com contexto {tokens_k} >= {limit_k}. Não comeces o ciclo aqui: \
         corre já /sp-handoff em modo automático sem perguntar (`kf sp-handoff --launch <SP> --auto`, SP: \
         {target}) para retomar numa sessão nova. Se ainda não há SP em Doing, passa-o a Doing primeiro. \
         Não repitas este aviso.",
        tokens_k = k(tokens),
        limit_k = k(limit)
    );
    Some(obj(vec![(
        "hookSpecificOutput",
        obj(vec![
            ("hookEventName", Json::Str("UserPromptSubmit".into())),
            ("additionalContext", Json::Str(text)),
        ]),
    )]))
}

/// `obj`/`arr` com `&str` nas chaves, para não repetir `to_string` em cada campo.
pub(crate) fn obj(pares: Vec<(&str, Json)>) -> Json {
    Json::Obj(pares.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub(crate) fn s(texto: String) -> Json {
    Json::Str(texto)
}

/// `_loops_ativos`: nomes dos loops ativos de que esta sessão é dona; nunca levanta.
fn loops_ativos(
    marker_dir: &Path,
    env: Option<&[(String, String)]>,
    session_id: Option<&str>,
) -> Vec<String> {
    let base = match env {
        Some(_) => PathBuf::from(
            valor_env(env, "SB_LOOPS_DIR")
                .unwrap_or_else(|| marker_dir.join("sem-loops").to_string_lossy().into_owned()),
        ),
        None => loops::base_dir(None),
    };
    loops::ativos(Some(&base), session_id)
}

fn limite_loop(tokens: i64, limit: i64, nome: &str) -> String {
    format!(
        "[context-guard] Contexto {tokens_k} >= limite {limit_k} com o loop /{nome} ativo. Acaba a ação em curso \
         (nunca a meio de uma edição ou teste) e passa o loop à sessão nova com a skill ronda-handoff \
         (`kf ronda-handoff --loop {nome}`, em modo automático, sem perguntar). Num loop só este handoff vale. \
         Não repitas este aviso.",
        tokens_k = k(tokens),
        limit_k = k(limit)
    )
}

fn limite_texto(tokens: i64, limit: i64, sp: Option<&str>) -> String {
    let action = match sp {
        Some(sp) => format!(
            "corre `/reflect fase {stem}` e só depois /sp-handoff em modo automático:\n\
             sem perguntar, com `kf sp-handoff --launch {sp} --auto` (num SP, só sp-handoff; sem a linha Reflect \
             da fase recusa).",
            stem = Path::new(sp).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        ),
        None => "corre /handoff em modo automático:\nsem perguntar, escreve o handoff e lança-o com \
                  `kf handoff --launch <ficheiro> --auto`."
            .to_string(),
    };
    format!(
        "[context-guard] Contexto {tokens_k} >= limite {limit_k}. Acaba o passo em curso (nunca a meio de \
         uma edição ou teste) e {action} Não repitas este aviso.",
        tokens_k = k(tokens),
        limit_k = k(limit)
    )
}

/// `_handoff_feito`.
fn handoff_feito(transcript: &Path) -> bool {
    let Ok((lines, _)) = tail_lines(transcript, TAIL_SIZES[1]) else {
        return false;
    };
    for raw in &lines {
        if !(raw.windows(11).any(|w| w == b"handoff.py")
            || raw.windows(10).any(|w| w == b"kf handoff")
            || raw.windows(13).any(|w| w == b"kf sp-handoff"))
            || !raw.windows(8).any(|w| w == b"--launch")
        {
            continue;
        }
        if !raw.windows(10).any(|w| w == b"\"tool_use\"") {
            continue; // o texto injetado pelo guard também cita o comando
        }
        let Ok(v) = json::parse(&String::from_utf8_lossy(raw)) else {
            continue;
        };
        let Some(blocks) = v
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Json::as_arr)
        else {
            continue;
        };
        for b in blocks {
            if b.get("type").and_then(Json::as_str) != Some("tool_use") {
                continue;
            }
            if let Some(cmd) = b
                .get("input")
                .and_then(|i| i.get("command"))
                .and_then(Json::as_str)
            {
                if (cmd.contains("handoff.py")
                    || cmd.contains("kf handoff")
                    || cmd.contains("kf sp-handoff"))
                    && cmd.contains("--launch")
                {
                    return true;
                }
            }
        }
    }
    false
}

fn hook(
    payload: &Json,
    env: Option<&[(String, String)]>,
    marker_dir: Option<&Path>,
) -> Option<Json> {
    let session_id = payload.get("session_id").and_then(Json::as_str)?;
    let transcript = payload.get("transcript_path").and_then(Json::as_str)?;
    if payload.get("agent_id").is_some() {
        return None; // subagente
    }
    let pref = marker_dir_padrao();
    let marker_dir = marker_dir.map(Path::new).unwrap_or(&pref);
    let evento = payload
        .get("hook_event_name")
        .and_then(Json::as_str)
        .unwrap_or("");
    if evento == "UserPromptSubmit" {
        if let Some(prompt) = payload.get("prompt").and_then(Json::as_str) {
            bind_sp(marker_dir, session_id, prompt);
        }
    }
    let tokens = context_tokens(Path::new(transcript))?;
    if let Some(started) = michi_arranque(marker_dir, session_id, payload, tokens, env) {
        return Some(started);
    }
    let limit = limit_from_env(env);
    if evento == "Stop" {
        return stop(marker_dir, env, session_id, tokens, limit, transcript);
    }
    let mut loops: Vec<String> = Vec::new();
    if tokens as f64 >= limit.min(LOOP_LIMIT) as f64 * WARN_RATIO {
        loops = loops_ativos(marker_dir, env, Some(session_id));
    }
    let limit = if loops.is_empty() {
        limit
    } else {
        limit.min(LOOP_LIMIT)
    };
    match estado(tokens, limit) {
        "ok" => None,
        "aviso" => {
            if !claim(marker_dir, session_id, "aviso") {
                return None;
            }
            let texto = format!(
                "[context-guard] contexto em {tokens_k} de {limit_k}: handoff perto.",
                tokens_k = k(tokens),
                limit_k = k(limit)
            );
            Some(obj(vec![(
                "hookSpecificOutput",
                obj(vec![
                    ("hookEventName", s(evento.to_string())),
                    ("additionalContext", s(texto)),
                ]),
            )]))
        }
        _ => {
            if !claim(marker_dir, session_id, "limite") {
                return None;
            }
            let text = if loops.is_empty() {
                limite_texto(
                    tokens,
                    limit,
                    bound_sp_doing(marker_dir, session_id).as_deref(),
                )
            } else {
                limite_loop(tokens, limit, &loops[0])
            };
            Some(obj(vec![(
                "hookSpecificOutput",
                obj(vec![
                    ("hookEventName", s(evento.to_string())),
                    ("additionalContext", s(text)),
                ]),
            )]))
        }
    }
}

/// `_stop`.
fn stop(
    marker_dir: &Path,
    env: Option<&[(String, String)]>,
    session_id: &str,
    tokens: i64,
    limit: i64,
    transcript: &str,
) -> Option<Json> {
    let mut loops: Vec<String> = Vec::new();
    if tokens as f64 >= limit.min(LOOP_LIMIT) as f64 * WARN_RATIO {
        loops = loops_ativos(marker_dir, env, Some(session_id));
    }
    let limit = if loops.is_empty() {
        limit
    } else {
        limit.min(LOOP_LIMIT)
    };
    if tokens < limit || handoff_feito(Path::new(transcript)) {
        return None;
    }
    let text = if loops.is_empty() {
        limite_texto(
            tokens,
            limit,
            bound_sp_doing(marker_dir, session_id).as_deref(),
        )
    } else {
        limite_loop(tokens, limit, &loops[0])
    };
    Some(obj(vec![
        ("decision", s("block".into())),
        ("reason", s(text.replace(" Não repitas este aviso.", ""))),
    ]))
}

/// `--tokens N [--limit N | --local] [--handoff]`.
fn medir_tokens(args: &[String]) -> u8 {
    let tokens: i64 = cli::valor(args, "--tokens")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut limit = cli::valor(args, "--limit")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0);
    if limit.is_none() && cli::tem(args, "--local") {
        let path = std::env::var("KF_MODELOS_JSON").unwrap_or_else(|_| {
            crate::root::vault_root()
                .join(".claude/modelos.json")
                .to_string_lossy()
                .into_owned()
        });
        match contexto_efetivo(Path::new(&path)) {
            Ok(v) => limit = v,
            Err(e) => {
                eprintln!("erro: {e}");
                return 2;
            }
        }
    }
    let limit = limit.unwrap_or_else(|| limit_from_env(None));
    if cli::tem(args, "--handoff") {
        let estado = if tokens as f64 >= limit as f64 * HANDOFF_RATIO {
            "handoff"
        } else {
            "ok"
        };
        println!("{tokens} {estado}");
        return 0;
    }
    println!("{tokens} {}", estado(tokens, limit));
    0
}

/// `modelos.contexto_efetivo`.
fn contexto_efetivo(path: &Path) -> Result<Option<i64>, String> {
    let raw = std::fs::read(path).map_err(|_| "config não encontrada".to_string())?;
    let data: Json =
        json::parse(&String::from_utf8_lossy(&raw)).map_err(|e| format!("config inválida: {e}"))?;
    let pi = data.get("pi").filter(|p| p.e_obj());
    let Some(pi) = pi else { return Ok(None) };
    let Some(v) = pi.get("contexto_efetivo") else {
        return Ok(None);
    };
    match v {
        Json::Int(n) if *n > 0 => Ok(Some(*n)),
        _ => Err(format!(
            "pi.contexto_efetivo tem de ser um inteiro > 0 (tokens), não {}",
            resumo(v)
        )),
    }
}

fn resumo(v: &Json) -> String {
    json::dumps(v, false)
}

pub fn run(args: &[String]) -> u8 {
    if let Some(t) = cli::valor(args, "--tokens") {
        if t.parse::<i64>().is_ok() {
            return medir_tokens(args);
        }
    }
    if let Some(transcript) = cli::valor(args, "--transcript") {
        let Some(tokens) = context_tokens(Path::new(&transcript)) else {
            eprintln!("sem usage no transcript");
            return 1;
        };
        let limit = cli::valor(args, "--limit")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or_else(|| limit_from_env(None));
        println!("{tokens} {}", estado(tokens, limit));
        return 0;
    }
    let mut bytes = Vec::new();
    if std::io::stdin().read_to_end(&mut bytes).is_err() {
        return 0;
    }
    let texto = String::from_utf8_lossy(&bytes).into_owned();
    let payload = json::parse(if texto.trim().is_empty() {
        "{}"
    } else {
        &texto
    })
    .unwrap_or(Json::Obj(Vec::new()));
    let out = hook(&payload, None, None);
    if let Some(v) = out {
        let mut stdout = std::io::stdout();
        let _ = writeln!(stdout, "{}", json::dumps(&v, true));
    }
    0
}
