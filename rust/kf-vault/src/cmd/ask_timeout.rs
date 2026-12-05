//! `kf ask-timeout pre|post|watch|guard|reset`: sem resposta em `ASK_TIMEOUT_S`, escolhe a opção recomendada.
//! Referência: `scripts/ask-timeout.py`. rc 0 sempre.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::json::{self, Json};
use crate::loops;

const DEFEITO_S: i64 = 60;
const AUTO_DEFAULT_S: i64 = 1;
const GUARD_MAX_S: u64 = 21600;
const INTERRUPT_MARKERS: &[&str] = &["Interrupted"];
const PASSO_S: i64 = 1;
const RODAPE: &[&str] = &["Enter to select", "Esc to cancel"];
const REVISAO: &[&str] = &["Review your answers", "Submit answers"];
const MOLDURA: &[char] = &['│', '┃', '|', '●', '❯', '›'];

fn marcas_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".claude").join("ask-timeout")
}

/// `prazo()`: `ASK_TIMEOUT_S` (defeito 60; 0 desliga).
fn prazo() -> i64 {
    std::env::var("ASK_TIMEOUT_S")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .map(|v| v.max(0))
        .unwrap_or(DEFEITO_S)
}

fn auto_seconds() -> i64 {
    std::env::var("ASK_AUTO_S")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .map(|v| v.max(0))
        .unwrap_or(AUTO_DEFAULT_S)
}

fn effective_deadline(base: i64, auto_on: bool, auto_s: i64) -> i64 {
    if base == 0 {
        0
    } else if auto_on {
        auto_s
    } else {
        base
    }
}

fn safe_name(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn auto_flag_path(dir: &std::path::Path, pane: &str) -> PathBuf {
    dir.join(format!("auto-{}", safe_name(pane)))
}

fn auto_flag_on(dir: &std::path::Path, pane: &str) -> bool {
    auto_flag_path(dir, pane).exists()
}

fn auto_flag_set(dir: &std::path::Path, pane: &str, on: bool) {
    let path = auto_flag_path(dir, pane);
    if on {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(path, "");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

fn interrupt_count(screen: &str) -> usize {
    INTERRUPT_MARKERS
        .iter()
        .map(|m| screen.matches(m).count())
        .sum()
}

enum Outcome {
    Elapsed,
    Answered,
    Escaped,
}

/// `(tipo, painel)` do terminal atual, ou `None`.
fn terminal() -> Option<(&'static str, String)> {
    for (tipo, var) in [
        ("herdr", "HERDR_PANE_ID"),
        ("wezterm", "WEZTERM_PANE"),
        ("tmux", "TMUX_PANE"),
    ] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                return Some((tipo, v));
            }
        }
    }
    None
}

fn cmd_ler(tipo: &str, painel: &str) -> Vec<String> {
    match tipo {
        "herdr" => vec!["herdr", "pane", "read", painel, "--source", "visible"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>(),
        "wezterm" => vec!["wezterm", "cli", "get-text", "--pane-id", painel]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>(),
        _ => vec!["tmux", "capture-pane", "-p", "-t", painel]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>(),
    }
}

fn cmd_enter(tipo: &str, painel: &str) -> Vec<String> {
    match tipo {
        "herdr" => vec!["herdr", "pane", "send-keys", painel, "enter"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>(),
        "wezterm" => vec![
            "wezterm",
            "cli",
            "send-text",
            "--no-paste",
            "--pane-id",
            painel,
            "\r",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>(),
        _ => vec!["tmux", "send-keys", "-t", painel, "Enter"]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>(),
    }
}

/// `cmd_titulo`: nome do agente no herdr com o contador; `None` = limpar / outro terminal.
fn cmd_titulo(tipo: &str, painel: &str, texto: Option<&str>) -> Option<Vec<String>> {
    if tipo != "herdr" {
        return None;
    }
    let mut base: Vec<String> = [
        "herdr",
        "pane",
        "report-metadata",
        painel,
        "--source",
        "ask-timeout",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    match texto {
        Some(t) => {
            base.push("--display-agent".into());
            base.push(t.to_string());
        }
        None => base.push("--clear-display-agent".into()),
    }
    Some(base)
}

/// `marca(tool_use_id)`.
fn marca(tool_use_id: &str) -> PathBuf {
    marcas_dir().join(format!("{}.done", safe_name(tool_use_id)))
}

/// Corre um comando sem janela; `None` se falha.
fn correr(argv: &[String]) -> Option<String> {
    let out = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

struct Plano {
    id: String,
    tipo: &'static str,
    painel: String,
    prazo: i64,
    textos: Vec<String>,
    rec: String,
    enters: usize,
    auto: bool,
}

impl Plano {
    fn json(&self) -> Json {
        crate::cmd::context_guard::obj(vec![
            ("id", Json::Str(self.id.clone())),
            ("tipo", Json::Str(self.tipo.into())),
            ("painel", Json::Str(self.painel.clone())),
            ("prazo", Json::Int(self.prazo)),
            (
                "textos",
                Json::Arr(self.textos.iter().map(|t| Json::Str(t.clone())).collect()),
            ),
            ("rec", Json::Str(self.rec.clone())),
            ("enters", Json::Int(self.enters as i64)),
            ("auto", Json::Bool(self.auto)),
        ])
    }
}

/// `plano()`: o pedido do vigia, ou `None` se esta pergunta não deve ter timeout.
fn plano(payload: &Json) -> Option<Plano> {
    let perguntas = payload
        .get("tool_input")
        .and_then(|i| i.get("questions"))
        .and_then(Json::as_arr)?;
    let tid = payload
        .get("tool_use_id")
        .and_then(Json::as_str)
        .unwrap_or("");
    let (tipo, painel) = terminal()?;
    let base = prazo();
    if perguntas.is_empty() || tid.is_empty() || base == 0 {
        return None;
    }
    let auto = auto_flag_on(&marcas_dir(), &painel);
    let prazo = effective_deadline(base, auto, auto_seconds());
    if perguntas.iter().any(|q| {
        q.get("multiSelect")
            .is_some_and(|b| matches!(b, Json::Bool(true)))
    }) {
        return None;
    }
    let sid = payload.get("session_id").and_then(Json::as_str);
    if !loops::ativos(None, sid).is_empty() {
        return None;
    }
    let textos = perguntas
        .iter()
        .map(|q| {
            q.get("question")
                .and_then(Json::as_str)
                .unwrap_or("")
                .chars()
                .take(40)
                .collect()
        })
        .collect();
    let rec = perguntas
        .first()
        .and_then(|q| q.get("options"))
        .and_then(Json::as_arr)
        .and_then(|o| o.first())
        .and_then(|o| o.get("label"))
        .and_then(Json::as_str)
        .unwrap_or("1.ª opção")
        .to_string();
    let enters = perguntas.len() + usize::from(perguntas.len() > 1);
    Some(Plano {
        id: tid.to_string(),
        tipo,
        painel,
        prazo,
        textos,
        rec,
        enters,
        auto,
    })
}

/// `no_ecra()`.
fn no_ecra(ecra: &str, textos: &[String]) -> bool {
    let limpo: String = ecra
        .chars()
        .map(|c| if MOLDURA.contains(&c) { ' ' } else { c })
        .collect();
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    let dialogo =
        RODAPE.iter().any(|r| limpo.contains(r)) || REVISAO.iter().all(|r| limpo.contains(r));
    dialogo
        && textos.iter().any(|t| {
            let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
            !t.is_empty() && limpo.contains(&t.chars().take(30).collect::<String>())
        })
}

/// `com_contador()`: cópia do input com «⏱ N s → <recomendada>» no fim de cada pergunta.
fn com_contador(tool_input: &Json, prazo_s: i64, auto: bool) -> Json {
    let mut novo = match tool_input.clone() {
        Json::Obj(p) => p,
        _ => Vec::new(),
    };
    novo.retain(|(k, _)| k != "questions");
    let perguntas = tool_input
        .get("questions")
        .and_then(Json::as_arr)
        .map(|a| a.to_vec())
        .unwrap_or_default();
    let novas: Vec<Json> = perguntas
        .iter()
        .map(|q| {
            let rec = q
                .get("options")
                .and_then(Json::as_arr)
                .and_then(|o| o.first())
                .and_then(|o| o.get("label"))
                .and_then(Json::as_str)
                .unwrap_or("1.ª opção");
            let tag = if auto {
                format!("⚡ auto → {rec}")
            } else {
                format!("⏱ {prazo_s} s → {rec}")
            };
            let texto = format!(
                "{} {tag}",
                q.get("question").and_then(Json::as_str).unwrap_or("")
            );
            let mut campos = match q.clone() {
                Json::Obj(p) => p,
                _ => Vec::new(),
            };
            match campos.iter_mut().find(|(k, _)| k == "question") {
                Some(par) => par.1 = Json::Str(texto), // `dict(q, question=...)` mantém a posição
                None => campos.push(("question".to_string(), Json::Str(texto))),
            }
            Json::Obj(campos)
        })
        .collect();
    novo.push(("questions".to_string(), Json::Arr(novas)));
    Json::Obj(novo)
}

/// `contar()`: espera o prazo a atualizar o título; para cedo se a pergunta for respondida.
fn contar(p: &Plano) -> Outcome {
    let mut resta = p.prazo;
    let mut visto = false;
    while resta > 0 {
        if marca(&p.id).exists() {
            return Outcome::Answered;
        }
        if let Some(ecra) = correr(&cmd_ler(p.tipo, &p.painel)) {
            if no_ecra(&ecra, &p.textos) {
                visto = true;
            } else if visto {
                return Outcome::Escaped;
            }
        }
        let label = if p.auto {
            format!("⚡ auto → {}", p.rec)
        } else {
            format!("⏱ {resta} s → {}", p.rec)
        };
        if let Some(cmd) = cmd_titulo(p.tipo, &p.painel, Some(&label)) {
            let _ = correr(&cmd);
        }
        let passo = PASSO_S.min(resta);
        std::thread::sleep(Duration::from_secs(passo as u64));
        resta -= passo;
    }
    Outcome::Elapsed
}

fn enviar_teclas(p: &Plano) -> i32 {
    let mut enviados = 0;
    for _ in 0..p.enters {
        if marca(&p.id).exists() {
            break;
        }
        let ecra = correr(&cmd_ler(p.tipo, &p.painel)).unwrap_or_default();
        if !no_ecra(&ecra, &p.textos) {
            break;
        }
        let _ = correr(&cmd_enter(p.tipo, &p.painel));
        enviados += 1;
        std::thread::sleep(Duration::from_secs(1));
    }
    enviados
}

fn vigiar(p: &Plano) {
    let dir = marcas_dir();
    match contar(p) {
        Outcome::Elapsed => {
            if !p.auto {
                auto_flag_set(&dir, &p.painel, true);
                launch(
                    "guard",
                    &json::dumps(
                        &crate::cmd::context_guard::obj(vec![
                            ("tipo", Json::Str(p.tipo.into())),
                            ("painel", Json::Str(p.painel.clone())),
                        ]),
                        false,
                    ),
                );
            }
            let _ = enviar_teclas(p);
        }
        Outcome::Escaped => auto_flag_set(&dir, &p.painel, false),
        Outcome::Answered => {}
    }
    if let Some(cmd) = cmd_titulo(p.tipo, &p.painel, None) {
        let _ = correr(&cmd);
    }
    let _ = std::fs::remove_file(marca(&p.id));
}

fn ler_stdin() -> Json {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let texto = String::from_utf8_lossy(&bytes).into_owned();
    json::parse(if texto.trim().is_empty() {
        "{}"
    } else {
        &texto
    })
    .unwrap_or(Json::Obj(Vec::new()))
}

fn guard(tipo: &str, painel: &str) {
    let dir = marcas_dir();
    let read = |t: &str, p: &str| correr(&cmd_ler(t, p));
    let mut baseline = read(tipo, painel).map(|s| interrupt_count(&s)).unwrap_or(0);
    let started = std::time::Instant::now();
    while auto_flag_on(&dir, painel) {
        if started.elapsed().as_secs() > GUARD_MAX_S {
            auto_flag_set(&dir, painel, false);
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
        match read(tipo, painel) {
            None => {
                auto_flag_set(&dir, painel, false);
                return;
            }
            Some(screen) => {
                let n = interrupt_count(&screen);
                if n > baseline {
                    auto_flag_set(&dir, painel, false);
                    return;
                }
                baseline = n;
            }
        }
    }
}

/// Lança um modo destacado (sobrevive ao hook); `setsid` no Unix, spawn direto no resto.
fn launch(mode: &str, json: &str) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let args = ["ask-timeout", mode, json];
    let base = || {
        let mut c = Command::new(&exe);
        c.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    #[cfg(not(windows))]
    {
        if Command::new("setsid")
            .arg(&exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_err()
        {
            let _ = base().spawn();
        }
    }
    #[cfg(windows)]
    {
        let _ = base().spawn();
    }
}

pub fn run(args: &[String]) -> u8 {
    let modo = args.first().map(String::as_str).unwrap_or("");
    if modo == "watch" {
        if let Some(p) = args.get(1).and_then(|j| json::parse(j).ok()) {
            let plano = Plano {
                id: p.get("id").and_then(Json::as_str).unwrap_or("").to_string(),
                tipo: match p.get("tipo").and_then(Json::as_str) {
                    Some("wezterm") => "wezterm",
                    Some("tmux") => "tmux",
                    _ => "herdr",
                },
                painel: p
                    .get("painel")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                prazo: p.get("prazo").and_then(Json::as_i64).unwrap_or(0),
                textos: p
                    .get("textos")
                    .and_then(Json::as_arr)
                    .map(|a| {
                        a.iter()
                            .filter_map(Json::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default(),
                rec: p
                    .get("rec")
                    .and_then(Json::as_str)
                    .unwrap_or("1.ª opção")
                    .to_string(),
                enters: p.get("enters").and_then(Json::as_i64).unwrap_or(0) as usize,
                auto: matches!(p.get("auto"), Some(Json::Bool(true))),
            };
            vigiar(&plano);
        }
        return 0;
    }
    if modo == "guard" {
        if let Some(p) = args.get(1).and_then(|j| json::parse(j).ok()) {
            let tipo = p.get("tipo").and_then(Json::as_str).unwrap_or("herdr");
            let painel = p.get("painel").and_then(Json::as_str).unwrap_or("");
            if !painel.is_empty() {
                guard(tipo, painel);
            }
        }
        return 0;
    }
    if modo == "reset" {
        if let Some((_, painel)) = terminal() {
            auto_flag_set(&marcas_dir(), &painel, false);
        }
        return 0;
    }
    let payload = ler_stdin();
    if modo == "post" {
        if let Some(tid) = payload.get("tool_use_id").and_then(Json::as_str) {
            if !tid.is_empty() {
                let _ = std::fs::create_dir_all(marcas_dir());
                let _ = std::fs::write(marca(tid), "");
            }
        }
        return 0;
    }
    if modo == "pre" {
        if let Some(p) = plano(&payload) {
            launch("watch", &json::dumps(&p.json(), false));
            let novo = com_contador(
                payload.get("tool_input").unwrap_or(&Json::Obj(Vec::new())),
                p.prazo,
                p.auto,
            );
            let out = crate::cmd::context_guard::obj(vec![(
                "hookSpecificOutput",
                crate::cmd::context_guard::obj(vec![
                    ("hookEventName", Json::Str("PreToolUse".into())),
                    ("permissionDecision", Json::Str("ask".into())),
                    ("updatedInput", novo),
                ]),
            )]);
            let _ = writeln!(std::io::stdout(), "{}", json::dumps(&out, false));
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ask-timeout-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn deadline_uses_auto_seconds_when_flag_on() {
        assert_eq!(effective_deadline(60, false, 1), 60);
        assert_eq!(effective_deadline(60, true, 1), 1);
        assert_eq!(effective_deadline(60, true, 0), 0);
    }

    #[test]
    fn deadline_zero_disables_everything() {
        assert_eq!(effective_deadline(0, true, 1), 0);
        assert_eq!(effective_deadline(0, false, 1), 0);
    }

    #[test]
    fn flag_roundtrip_and_pane_isolation() {
        let dir = temp_dir("flag");
        assert!(!auto_flag_on(&dir, "p1"));
        auto_flag_set(&dir, "p1", true);
        assert!(auto_flag_on(&dir, "p1"));
        assert!(!auto_flag_on(&dir, "p2"));
        auto_flag_set(&dir, "p1", false);
        assert!(!auto_flag_on(&dir, "p1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flag_path_sanitizes_pane_id() {
        let dir = PathBuf::from("/x");
        assert_eq!(auto_flag_path(&dir, "%12"), PathBuf::from("/x/auto-_12"));
    }

    #[test]
    fn interrupt_count_counts_markers() {
        assert_eq!(interrupt_count("nothing here"), 0);
        assert_eq!(
            interrupt_count("Interrupted · What should Claude do instead?\n... Interrupted"),
            2
        );
    }

    #[test]
    fn counter_label_switches_in_auto_mode() {
        let input = json::parse(
            r#"{"questions":[{"question":"Q?","options":[{"label":"Yes"},{"label":"No"}]}]}"#,
        )
        .unwrap();
        let normal = json::dumps(&com_contador(&input, 60, false), false);
        let auto = json::dumps(&com_contador(&input, 1, true), false);
        assert!(normal.contains("⏱ 60 s → Yes"));
        assert!(auto.contains("⚡ auto → Yes"));
        assert!(!auto.contains("⏱"));
    }
}
