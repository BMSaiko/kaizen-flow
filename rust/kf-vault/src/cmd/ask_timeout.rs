//! `kf ask-timeout pre|post|watch`: sem resposta em `ASK_TIMEOUT_S`, escolhe a opção recomendada.
//! Referência: `scripts/ask-timeout.py`. rc 0 sempre.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::json::{self, Json};
use crate::loops;

const DEFEITO_S: i64 = 60;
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
    let safe: String = tool_use_id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    marcas_dir().join(format!("{safe}.done"))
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
    let prazo = prazo();
    if perguntas.is_empty() || tid.is_empty() || prazo == 0 {
        return None;
    }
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
fn com_contador(tool_input: &Json, prazo_s: i64) -> Json {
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
            let texto = format!(
                "{} ⏱ {prazo_s} s → {rec}",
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
fn contar(p: &Plano) -> bool {
    let mut resta = p.prazo;
    let mut visto = false;
    while resta > 0 {
        if marca(&p.id).exists() {
            return false;
        }
        if let Some(ecra) = correr(&cmd_ler(p.tipo, &p.painel)) {
            if no_ecra(&ecra, &p.textos) {
                visto = true;
            } else if visto {
                return false; // Esc no diálogo não dispara o `post`
            }
        }
        if let Some(cmd) = cmd_titulo(p.tipo, &p.painel, Some(&format!("⏱ {resta} s → {}", p.rec)))
        {
            let _ = correr(&cmd);
        }
        let passo = PASSO_S.min(resta);
        std::thread::sleep(Duration::from_secs(passo as u64));
        resta -= passo;
    }
    true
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
    if contar(p) {
        let _ = enviar_teclas(p);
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

/// Lança o vigia destacado (sobrevive ao hook); `setsid` no Unix, spawn direto no resto.
fn lancar_vigia(json: &str) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let args = ["ask-timeout", "watch", json];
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
            };
            vigiar(&plano);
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
            lancar_vigia(&json::dumps(&p.json(), false));
            let novo = com_contador(
                payload.get("tool_input").unwrap_or(&Json::Obj(Vec::new())),
                p.prazo,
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
