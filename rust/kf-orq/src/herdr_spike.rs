//! `kf herdr-spike-agent`: porte de `core/scripts/herdr-spike-agent.py` (mesmo stdout/rc).
//! Spike F1: ciclo start -> prompt -> wait -> list/get -> close de um agente herdr numa sessão isolada.
//! `--dry-run` imprime os comandos sem executar nada; o fluxo real fala com a CLI `herdr` por subprocesso
//! (fronteira de processo, sem PyO3/FFI). Backend injetável nos testes (`SpikeBackend`).
//! rc: 0 todos os passos ok, 1 algum falhou, 2 uso.

use serde_json::Value;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub const PROMPT_DEFEITO: &str = "Responde apenas: OK";

#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    pub dry_run: bool,
    pub session: String,
    pub kind: String,
    pub model: String,
    pub prompt: String,
    pub timeout_ms: i64,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            dry_run: false,
            session: format!("f1spike-{}", std::process::id()),
            kind: "claude".into(),
            model: String::new(),
            prompt: PROMPT_DEFEITO.into(),
            timeout_ms: 120_000,
        }
    }
}

/// Um passo do ciclo: `cmd` = argv depois de `herdr --session <s>`; `saida` = stdout JSON parseado
/// (ou o texto cru se não for JSON; `None` se vazio).
#[derive(Debug, Clone, PartialEq)]
pub struct Passo {
    pub cmd: Vec<String>,
    pub rc: i32,
    pub saida: Option<Value>,
    pub saida_crua: Option<String>,
    pub stderr: String,
}

/// Backend do spike: chamadas `herdr` capturadas, arranque do servidor e espera (injetável nos testes).
pub trait SpikeBackend {
    fn herdr(&self, sessao: &str, argv: &[String]) -> Passo;
    fn servidor_iniciar(&self, sessao: &str) -> Option<Box<dyn Servidor>>;
    fn esperar(&self, d: Duration);
}

pub trait Servidor {
    fn aguardar(&mut self, d: Duration) -> bool;
    fn matar(&mut self);
}

pub(crate) struct BackendReal;

struct ServidorReal(Child);

impl Servidor for ServidorReal {
    fn aguardar(&mut self, d: Duration) -> bool {
        let inicio = std::time::Instant::now();
        loop {
            match self.0.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {
                    if inicio.elapsed() >= d {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return true,
            }
        }
    }
    fn matar(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl SpikeBackend for BackendReal {
    fn herdr(&self, sessao: &str, argv: &[String]) -> Passo {
        let full: Vec<String> = ["--session", sessao]
            .iter()
            .map(|s| s.to_string())
            .chain(argv.iter().cloned())
            .collect();
        let r = Command::new("herdr")
            .args(&full)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output();
        match r {
            Ok(o) => passo_de(
                argv,
                o.status.code().unwrap_or(1),
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
            ),
            Err(e) => Passo {
                cmd: argv.to_vec(),
                rc: 1,
                saida: None,
                saida_crua: None,
                stderr: e.to_string(),
            },
        }
    }
    fn servidor_iniciar(&self, sessao: &str) -> Option<Box<dyn Servidor>> {
        let c = Command::new("herdr")
            .args(["--session", sessao, "server"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        Some(Box::new(ServidorReal(c)))
    }
    fn esperar(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

fn passo_de(argv: &[String], rc: i32, stdout: &str, stderr: &str) -> Passo {
    let (saida, saida_crua) = if !stdout.trim().is_empty() {
        match serde_json::from_str::<Value>(stdout) {
            Ok(v) => (Some(v), None),
            Err(_) => (None, Some(stdout.to_string())),
        }
    } else {
        (None, None)
    };
    Passo {
        cmd: argv.to_vec(),
        rc,
        saida,
        saida_crua,
        stderr: stderr.trim().to_string(),
    }
}

/// `plano` do Python: os 8 comandos do ciclo (com `<PANE>`/`<TMP>` por preencher no fluxo real).
pub fn plano(o: &Opcoes) -> Vec<Vec<String>> {
    let mut ag = vec![
        "agent".to_string(),
        "start".into(),
        "spike".into(),
        "--kind".into(),
        o.kind.clone(),
        "--pane".into(),
        "<PANE>".into(),
        "--timeout".into(),
        o.timeout_ms.to_string(),
    ];
    if !o.model.is_empty() {
        ag.extend(["--".to_string(), "--model".into(), o.model.clone()]);
    }
    vec![
        vec![
            "workspace".into(),
            "create".into(),
            "--cwd".into(),
            "<TMP>".into(),
            "--label".into(),
            "spike".into(),
            "--no-focus".into(),
        ],
        ag,
        vec![
            "agent".into(),
            "prompt".into(),
            "spike".into(),
            o.prompt.clone(),
            "--wait".into(),
            "--timeout".into(),
            o.timeout_ms.to_string(),
        ],
        vec!["agent".into(), "list".into()],
        vec!["agent".into(), "get".into(), "spike".into()],
        vec!["pane".into(), "close".into(), "<PANE>".into()],
        vec!["server".into(), "stop".into()],
        vec!["session".into(), "delete".into(), o.session.clone()],
    ]
}

/// Saída de `--dry-run`: uma linha por comando (`herdr --session <s> <argv>`).
pub fn dry_run(o: &Opcoes) -> String {
    let mut out = String::new();
    for c in plano(o) {
        out.push_str(&format!("herdr --session {} {}\n", o.session, c.join(" ")));
    }
    out
}

fn pane_id(w: &Passo) -> Option<String> {
    w.saida
        .as_ref()?
        .get("result")?
        .get("root_pane")?
        .get("pane_id")?
        .as_str()
        .map(String::from)
}

/// Corre o ciclo completo (como o `correr` do Python): servidor, workspace, agente, prompt, list/get,
/// explain, read, close; por fim server stop + session delete (as sessões persistem).
pub fn correr<B: SpikeBackend + ?Sized>(b: &B, o: &Opcoes) -> Vec<Passo> {
    let s = o.session.as_str();
    let mut passos: Vec<Passo> = Vec::new();
    let mut srv = b.servidor_iniciar(s);
    for _ in 0..50 {
        let st = b.herdr(s, &["status".into(), "server".into()]);
        if st.rc == 0 {
            let texto = match (&st.saida, &st.saida_crua) {
                (Some(v), _) => v.to_string(),
                (None, Some(c)) => c.clone(),
                (None, None) => String::new(),
            };
            if texto.contains("running") {
                break;
            }
        }
        b.esperar(Duration::from_millis(200));
    }
    let tmp = std::env::temp_dir().join(format!("herdr-spike-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let w = b.herdr(
        s,
        &[
            "workspace".into(),
            "create".into(),
            "--cwd".into(),
            tmp.to_string_lossy().into_owned(),
            "--label".into(),
            "spike".into(),
            "--no-focus".into(),
        ],
    );
    let pane = pane_id(&w).unwrap_or_default();
    passos.push(w);
    let mut ag = vec![
        "agent".into(),
        "start".into(),
        "spike".into(),
        "--kind".into(),
        o.kind.clone(),
        "--pane".into(),
        pane.clone(),
        "--timeout".into(),
        o.timeout_ms.to_string(),
    ];
    if !o.model.is_empty() {
        ag.extend(["--".to_string(), "--model".into(), o.model.clone()]);
    }
    passos.push(b.herdr(s, &ag));
    passos.push(b.herdr(
        s,
        &[
            "agent".into(),
            "prompt".into(),
            "spike".into(),
            o.prompt.clone(),
            "--wait".into(),
            "--timeout".into(),
            o.timeout_ms.to_string(),
        ],
    ));
    passos.push(b.herdr(s, &["agent".into(), "list".into()]));
    passos.push(b.herdr(s, &["agent".into(), "get".into(), "spike".into()]));
    passos.push(b.herdr(
        s,
        &[
            "agent".into(),
            "explain".into(),
            "spike".into(),
            "--json".into(),
        ],
    ));
    passos.push(b.herdr(
        s,
        &[
            "pane".into(),
            "read".into(),
            pane.clone(),
            "--source".into(),
            "visible".into(),
            "--lines".into(),
            "30".into(),
        ],
    ));
    passos.push(b.herdr(s, &["pane".into(), "close".into(), pane]));
    passos.push(b.herdr(s, &["server".into(), "stop".into()]));
    if let Some(mut srv) = srv.take() {
        if !srv.aguardar(Duration::from_secs(10)) {
            srv.matar();
        }
    }
    passos.push(b.herdr(s, &["session".into(), "delete".into(), o.session.clone()]));
    let _ = std::fs::remove_dir_all(&tmp);
    passos
}

/// `json.dumps(passos, ensure_ascii=False, indent=1)` do Python.
pub fn dumps_indent1(passos: &[Passo]) -> String {
    let mut out = String::from("[\n");
    for (i, p) in passos.iter().enumerate() {
        out.push_str(" {\n");
        out.push_str(&format!(
            "  \"cmd\": {},\n",
            dumps_valor(
                &serde_json::Value::Array(p.cmd.iter().map(|x| Value::String(x.clone())).collect()),
                2
            )
        ));
        out.push_str(&format!("  \"rc\": {},\n", p.rc));
        match (&p.saida, &p.saida_crua) {
            (Some(v), _) => out.push_str(&format!("  \"saida\": {},\n", dumps_valor(v, 2))),
            (None, Some(c)) => out.push_str(&format!("  \"saida\": {},\n", dumps_string(c, 2))),
            (None, None) => out.push_str("  \"saida\": null,\n"),
        }
        out.push_str(&format!("  \"stderr\": {}\n", dumps_string(&p.stderr, 2)));
        out.push_str(if i + 1 < passos.len() {
            " },\n"
        } else {
            " }\n"
        });
    }
    out.push(']');
    out
}

fn dumps_valor(v: &Value, nivel: usize) -> String {
    let ind = " ".repeat(nivel);
    let ind2 = " ".repeat(nivel + 1);
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => dumps_string(s, nivel),
        Value::Array(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = format!("[\n{ind2}");
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(&format!(",\n{ind2}"));
                }
                out.push_str(&dumps_valor(x, nivel + 1));
            }
            out.push_str(&format!("\n{ind}]"));
            out
        }
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".into();
            }
            let mut out = format!("{{\n{ind2}");
            for (i, (k, x)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(&format!(",\n{ind2}"));
                }
                out.push_str(&format!(
                    "{}: {}",
                    dumps_string(k, nivel + 1),
                    dumps_valor(x, nivel + 1)
                ));
            }
            out.push_str(&format!("\n{ind}}}"));
            out
        }
    }
}

fn dumps_string(s: &str, _nivel: usize) -> String {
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
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn valor(args: &[String], i: &mut usize, k: &str) -> Result<String, (String, i32)> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or((format!("argument {k}: expected one argument"), 2))
}

pub fn parse(args: &[String]) -> Result<Opcoes, (String, i32)> {
    let mut o = Opcoes::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].clone();
        match a.as_str() {
            "--dry-run" => o.dry_run = true,
            "--session" | "--kind" | "--model" | "--prompt" | "--timeout-ms" => {
                let v = valor(args, &mut i, &a)?;
                match a.as_str() {
                    "--session" => o.session = v,
                    "--kind" => o.kind = v,
                    "--model" => o.model = v,
                    "--prompt" => o.prompt = v,
                    _ => {
                        o.timeout_ms = v.parse().map_err(|_| {
                            (
                                format!("argument --timeout-ms: invalid int value: '{v}'"),
                                2,
                            )
                        })?
                    }
                }
            }
            _ => return Err((format!("unrecognized arguments: {a}"), 2)),
        }
        i += 1;
    }
    Ok(o)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let o = match parse(args) {
        Ok(o) => o,
        Err((m, rc)) => return (String::new(), format!("error: {m}\n"), rc),
    };
    if o.dry_run {
        return (dry_run(&o), String::new(), 0);
    }
    let passos = correr(&BackendReal, &o);
    let todos_ok = passos.iter().all(|p| p.rc == 0);
    (
        dumps_indent1(&passos),
        String::new(),
        if todos_ok { 0 } else { 1 },
    )
}
