use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::pydump::dumps;
use crate::sp_report::git_out;
use jiff::Timestamp;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const EVENTS: [&str; 4] = ["inicio", "fim", "revertido", "skip"];

type StepKey = (String, String);
type StepMap = HashMap<StepKey, (String, String)>;

static CURRENT: Mutex<Option<StepMap>> = Mutex::new(None);

fn remember(root: &Path, slug: &str, phase: &str, step: &str) {
    let key = (
        absolute(root).to_string_lossy().into_owned(),
        slug.to_string(),
    );
    if let Ok(mut guard) = CURRENT.lock() {
        guard
            .get_or_insert_with(HashMap::new)
            .insert(key, (phase.to_string(), step.to_string()));
    }
}

fn recall(root: &Path, slug: &str) -> (Option<String>, Option<String>) {
    let key = (
        absolute(root).to_string_lossy().into_owned(),
        slug.to_string(),
    );
    let found = CURRENT
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.get(&key).cloned()));
    match found {
        Some((p, s)) => (Some(p), Some(s)),
        None => (None, None),
    }
}

pub(crate) fn on_interrupt(root: &Path, slug: &str) -> bool {
    let (phase, step) = recall(root, slug);
    let mut extra = Map::new();
    extra.insert("interrompido".into(), json!(true));
    if write_checkpoint(root, slug, phase.as_deref(), step.as_deref(), Some(&extra)).is_err() {
        return false;
    }
    let _ = kf_disco::libertar(root, slug, Some(kf_disco::pid_proprio()), None);
    true
}

pub const USAGE: &str = "usage: kf sp-journal [-h] [--slug SLUG] [--raiz RAIZ] [--commit-dir DIR] [--fase FASE] [--passo PASSO] [--motivo MOTIVO] [--nao-idempotente] [--painel PAINEL] [--sp SP] [--legacy] [--aplicar] [--cmd CMD] [--rc N] [--ref REF] [--evidencia E] [-n N] {passo,fim,estado,lista,ver,limpar,revertido,skip,done,evidencia} [nome]\nnota: --slug é inferido do SP em Doing da worktree; em skip, --passo é opcional (por omissão igual a --fase) e --motivo é obrigatório.\nexemplos:\n  kf sp-journal passo da/p1      abre o passo e fecha o anterior\n  kf sp-journal fim              fecha o passo aberto\n  kf sp-journal estado           JSON fixo; correr retomar.comando\n  kf sp-journal done --fase F --evidencia E   regista fase sem comando provador\n  kf sp-journal evidencia --fase F --cmd C --rc N --ref R   regista a prova de uma fase\n  kf sp-journal lista | ver -n 5 | limpar [--aplicar]\nquando usar: revertido = depois de desfazer um passo não idempotente.\nrc: 0 ok, 2 uso, 3 não encontrado.\n";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub phase: Option<String>,
    pub step: Option<String>,
    pub interrupted_steps: Vec<String>,
    pub action: String,
    pub warning: Option<String>,
    pub rebuilt: bool,
    pub origin: Option<Value>,
    pub interrupted: bool,
}

impl State {
    fn new() -> State {
        State {
            action: "nada".into(),
            ..State::default()
        }
    }

    pub fn to_json(&self) -> Value {
        let opt = |o: &Option<String>| o.clone().map_or(Value::Null, Value::String);
        json!({
            "fase": opt(&self.phase),
            "passo": opt(&self.step),
            "interrompidos": self.interrupted_steps,
            "acao": self.action,
            "aviso": opt(&self.warning),
            "reconstruido": self.rebuilt,
            "origem": self.origin.clone().unwrap_or(Value::Null),
            "interrompido": self.interrupted,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Ok(State),
    Corrupt { quarantine: PathBuf, rebuilt: State },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Event {
    pub phase: String,
    pub step: String,
    pub event: String,
    pub idempotent: bool,
    pub motivo: Option<String>,
}

pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn paths(root: &Path, slug: &str) -> (PathBuf, PathBuf) {
    let global = kf_disco::state_dir(root);
    let legado = kf_disco::state_local(root);
    let usa_legado = global != legado
        && !global.join(format!("{slug}.json")).exists()
        && !global.join(format!("{slug}.journal.jsonl")).exists()
        && (legado.join(format!("{slug}.json")).exists()
            || legado.join(format!("{slug}.journal.jsonl")).exists());
    let base = absolute(if usa_legado { &legado } else { &global });
    (
        base.join(format!("{slug}.json")),
        base.join(format!("{slug}.journal.jsonl")),
    )
}

fn now_iso() -> String {
    Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%S%.3f+00:00")
        .to_string()
}

fn quarantine_target(path: &Path) -> PathBuf {
    let stamp = Timestamp::now().strftime("%Y%m%dT%H%M%S%6f").to_string();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut target = path.with_file_name(format!("{name}.corrupt-{stamp}"));
    let mut n = 0;
    while target.exists() {
        n += 1;
        target = path.with_file_name(format!("{name}.corrupt-{stamp}-{n}"));
    }
    target
}

fn quarantine(path: &Path) -> Result<PathBuf, String> {
    let target = quarantine_target(path);
    std::fs::rename(path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

pub(crate) fn write_checkpoint(
    root: &Path,
    slug: &str,
    phase: Option<&str>,
    step: Option<&str>,
    extra: Option<&Map<String, Value>>,
) -> Result<PathBuf, String> {
    let state_path = paths(root, slug).0;
    if let Some(dir) = state_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut data = Map::new();
    data.insert("slug".into(), json!(slug));
    data.insert("fase".into(), json!(phase));
    data.insert("passo".into(), json!(step));
    data.insert("ts".into(), json!(now_iso()));
    data.insert("pid".into(), json!(kf_disco::pid_proprio()));
    data.insert("interrompido".into(), json!(false));
    if let Some(extra) = extra {
        for (k, v) in extra {
            data.insert(k.clone(), v.clone());
        }
    }
    kf_disco::guardar(&state_path, &Value::Object(data))?;
    Ok(state_path)
}

fn parse_event(line: &[u8]) -> Option<Event> {
    let text = std::str::from_utf8(line).ok()?;
    let Value::Object(map) = serde_json::from_str::<Value>(text).ok()? else {
        return None;
    };
    let event = map.get("evento")?.as_str()?;
    if !EVENTS.contains(&event) {
        return None;
    }
    Some(Event {
        phase: map.get("fase")?.as_str()?.to_string(),
        step: map.get("passo")?.as_str()?.to_string(),
        event: event.to_string(),
        idempotent: map.get("idempotente").is_none_or(|v| match v {
            Value::Bool(b) => *b,
            Value::Null => false,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
        }),
        motivo: map
            .get("motivo")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    })
}

fn repair_tail(path: &Path) -> Result<(), String> {
    let Ok(data) = std::fs::read(path) else {
        return Ok(());
    };
    if data.is_empty() || data.ends_with(b"\n") {
        return Ok(());
    }
    let cut = data.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    if parse_event(&data[cut..]).is_some() {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        return f.write_all(b"\n").map_err(|e| e.to_string());
    }
    let target = quarantine_target(path);
    std::fs::write(&target, &data[cut..]).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|f| f.set_len(cut as u64))
        .map_err(|e| e.to_string())
}

fn append(
    root: &Path,
    slug: &str,
    phase: &str,
    step: &str,
    event: &str,
    idempotent: bool,
    motivo: Option<&str>,
) -> Result<(), String> {
    let journal = paths(root, slug).1;
    if let Some(dir) = journal.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    repair_tail(&journal)?;
    let mut line = json!({
        "ts": now_iso(),
        "pid": kf_disco::pid_proprio(),
        "fase": phase,
        "passo": step,
        "evento": event,
        "idempotente": idempotent,
    });
    if let Some(motivo) = motivo {
        line["motivo"] = json!(motivo);
    }
    let mut text = dumps(&line, true);
    text.push('\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&journal)
        .map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    let _ = kf_disco::renovar(root, slug, kf_disco::pid_proprio());
    Ok(())
}

pub fn begin(
    root: &Path,
    slug: &str,
    phase: &str,
    step: &str,
    idempotent: bool,
) -> Result<(), String> {
    begin_com(root, slug, phase, step, idempotent, None, None)
}

fn cuts_gate(root: &Path, slug: &str, sp: Option<&Path>) -> Result<(), String> {
    let path = match sp {
        Some(p) => Some(p.to_path_buf()),
        None => crate::sp_resolve::central_sps()
            .into_iter()
            .find(|s| s.slug == slug)
            .map(|s| s.path),
    };
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Ok(());
    };
    let modo = crate::plan_cuts::modo_of(&text);
    if modo != "auto" && modo != "manual" {
        return Ok(());
    }
    let dirs = crate::plan_cuts::plan_dirs_for(root, slug);
    match crate::plan_cuts::cuts_gap(&text, &dirs, slug) {
        Some(gap) if gap.blocking && modo == "auto" => Err(gap.detailed()),
        Some(gap) => {
            eprintln!("aviso: {}", gap.detailed());
            Ok(())
        }
        None => Ok(()),
    }
}

pub(crate) fn begin_com(
    root: &Path,
    slug: &str,
    phase: &str,
    step: &str,
    idempotent: bool,
    sp: Option<&Path>,
    commit_dir: Option<&Path>,
) -> Result<(), String> {
    let phase = crate::phases::normalise_phase(phase);
    if let Some(msg) = crate::phases::order_error(root, commit_dir, slug, &phase) {
        return Err(msg);
    }
    if crate::phases::canonical_of(&phase) == Some("fazer") {
        cuts_gate(root, slug, sp)?;
    }
    append(root, slug, &phase, step, "inicio", idempotent, None)?;
    remember(root, slug, &phase, step);
    write_checkpoint(root, slug, Some(&phase), Some(step), None).map(|_| ())
}

pub fn append_event(
    root: &Path,
    slug: &str,
    phase: &str,
    step: &str,
    event: &str,
) -> Result<(), String> {
    if !EVENTS.contains(&event) {
        return Err(format!("unknown journal event '{event}'"));
    }
    let phase = crate::phases::normalise_phase(phase);
    append(root, slug, &phase, step, event, true, None)
}

fn default_root() -> PathBuf {
    kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from("."))
}

pub fn auto_root(slug: &str) -> Option<PathBuf> {
    match kf_wt::sb_worktree::worktree_for_slug(Path::new("."), slug) {
        Ok(Some(p)) => Some(p),
        _ => None,
    }
}

pub fn scoped_step<T>(
    slug: Option<&str>,
    phase: &str,
    step: &str,
    warnings: &mut String,
    run: impl FnOnce() -> T,
) -> T {
    let Some(slug) = slug.filter(|s| !s.is_empty()) else {
        return run();
    };
    let Some(root) = auto_root(slug) else {
        return run();
    };
    if let Err(e) = append_event(&root, slug, phase, step, "inicio") {
        warnings.push_str(&format!("aviso: journal inicio falhou: {e}\n"));
    }
    let out = run();
    if let Err(e) = append_event(&root, slug, phase, step, "fim") {
        warnings.push_str(&format!("aviso: journal fim falhou: {e}\n"));
    }
    out
}

pub fn frontmatter_slug(sp_path: &Path) -> Option<String> {
    let bytes = std::fs::read(sp_path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let head = kf_core::rx!(r"(?s)^\x{feff}?---\r?\n(.*?)\r?\n---");
    let block = head.captures(&text)?.get(1)?.as_str().to_string();
    let slug = kf_core::rx!(r"(?m)^slug:\s*(\S+)");
    slug.captures(&block).map(|c| c[1].to_string())
}

pub fn finish(root: &Path, slug: &str, phase: &str, step: &str) -> Result<(), String> {
    let phase = crate::phases::normalise_phase(phase);
    append(root, slug, &phase, step, "fim", true, None)?;
    write_checkpoint(root, slug, Some(&phase), Some(step), None).map(|_| ())
}

pub fn reverted(root: &Path, slug: &str, phase: &str, step: &str) -> Result<(), String> {
    let phase = crate::phases::normalise_phase(phase);
    append(root, slug, &phase, step, "revertido", true, None)?;
    write_checkpoint(root, slug, Some(&phase), Some(step), None).map(|_| ())
}

pub fn skip(root: &Path, slug: &str, phase: &str, step: &str, motivo: &str) -> Result<(), String> {
    let phase = crate::phases::normalise_phase(phase);
    if crate::phases::canonical_of(&phase).is_none() {
        return Err(format!(
            "fase '{phase}' não é canónica; fases válidas: {}",
            crate::phases::CANONICAL.join(", ")
        ));
    }
    append(root, slug, &phase, step, "skip", true, Some(motivo))?;
    write_checkpoint(root, slug, Some(&phase), Some(step), None).map(|_| ())
}

pub fn evidence(
    root: &Path,
    slug: &str,
    phase: &str,
    command: &str,
    rc: i32,
    reference: &str,
) -> Result<(), String> {
    evidence_step(root, slug, (phase, None), command, rc, reference)
}

pub fn evidence_step(
    root: &Path,
    slug: &str,
    (phase, step): (&str, Option<&str>),
    command: &str,
    rc: i32,
    reference: &str,
) -> Result<(), String> {
    let phase = crate::phases::normalise_phase(phase);
    let step = step.unwrap_or(&phase);
    if crate::phases::canonical_of(&phase).is_none() {
        return Err(format!(
            "fase '{phase}' não é canónica; fases válidas: {}",
            crate::phases::CANONICAL.join(", ")
        ));
    }
    if command.trim().is_empty() || reference.trim().is_empty() {
        return Err("evidência exige --cmd e --ref não vazios".to_string());
    }
    if rc != 0 {
        return Err(format!(
            "evidência recusada: rc={rc} (só rc=0 prova a fase)"
        ));
    }
    let motivo = format!("auto-evidencia: cmd={command} rc={rc} ref={reference}");
    append(root, slug, &phase, step, "fim", true, Some(&motivo))?;
    write_checkpoint(root, slug, Some(&phase), Some(step), None).map(|_| ())
}

pub(crate) fn read_journal(path: &Path) -> Option<(Vec<Event>, Option<String>)> {
    let data = std::fs::read(path).ok()?;
    if data.is_empty() {
        return Some((Vec::new(), None));
    }
    let terminated = data.ends_with(b"\n");
    let mut parts: Vec<&[u8]> = data.split(|b| *b == b'\n').collect();
    if terminated {
        parts.pop();
    }
    let mut events = Vec::new();
    let mut warning = None;
    let last = parts.len().saturating_sub(1);
    for (i, part) in parts.iter().enumerate() {
        match parse_event(part) {
            Some(e) => events.push(e),
            None if !terminated && i == last => {
                warning = Some("última linha do journal truncada: ignorada".to_string());
            }
            None => return None,
        }
    }
    Some((events, warning))
}

pub(crate) fn open_steps(events: &[Event]) -> Vec<(String, String, bool)> {
    let mut open: Vec<(String, String, bool)> = Vec::new();
    for e in events {
        open.retain(|(p, s, _)| !(*p == e.phase && *s == e.step));
        if e.event == "inicio" {
            open.push((e.phase.clone(), e.step.clone(), e.idempotent));
        }
    }
    open
}

fn state_from_events(events: &[Event], warning: Option<String>, interrupted: bool) -> State {
    let open = open_steps(events);
    let action = if open.is_empty() {
        "nada"
    } else if open.iter().all(|(_, _, i)| *i) {
        "repetir"
    } else {
        "reverter"
    };
    let last = events.last();
    State {
        phase: last.map(|e| e.phase.clone()),
        step: last.map(|e| e.step.clone()),
        interrupted_steps: open.into_iter().map(|(_, s, _)| s).collect(),
        action: action.into(),
        warning,
        rebuilt: false,
        origin: None,
        interrupted,
    }
}

fn frontmatter_phase(sp_path: &Path) -> Option<String> {
    let bytes = std::fs::read(sp_path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let head = kf_core::rx!(r"(?s)^\x{feff}?---\r?\n(.*?)\r?\n---");
    let block = head.captures(&text)?.get(1)?.as_str().to_string();
    let phase = kf_core::rx!(r"(?m)^phase:\s*(\S+)");
    phase.captures(&block).map(|c| c[1].to_string())
}

fn git_value(root: &Path, args: &[&str]) -> Value {
    git_out(root, args)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map_or(Value::Null, Value::String)
}

pub(crate) fn rebuild(root: &Path, sp_path: Option<&Path>) -> State {
    let origin = json!({
        "branch": git_value(root, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "commit": git_value(root, &["log", "-1", "--format=%s"]),
    });
    State {
        phase: sp_path.and_then(frontmatter_phase),
        rebuilt: true,
        origin: Some(origin),
        warning: Some("estado reconstruído do git e do frontmatter do SP".into()),
        ..State::new()
    }
}

pub fn state(root: &Path, slug: &str, sp_path: Option<&Path>) -> Result<Status, String> {
    let (state_path, journal) = paths(root, slug);
    let mut events = Vec::new();
    let mut warning = None;
    if journal.exists() {
        match read_journal(&journal) {
            None => {
                let q = quarantine(&journal)?;
                return Ok(Status::Corrupt {
                    quarantine: q,
                    rebuilt: rebuild(root, sp_path),
                });
            }
            Some((e, w)) => {
                events = e;
                warning = w;
            }
        }
    }
    let mut interrupted = false;
    if state_path.exists() {
        let parsed = std::fs::read(&state_path)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        match parsed {
            Some(Value::Object(m)) => {
                interrupted = m.get("interrompido").is_some_and(|v| match v {
                    Value::Bool(b) => *b,
                    Value::Null => false,
                    Value::Number(n) => n.as_f64() != Some(0.0),
                    Value::String(s) => !s.is_empty(),
                    Value::Array(a) => !a.is_empty(),
                    Value::Object(o) => !o.is_empty(),
                });
            }
            _ => {
                let q = quarantine(&state_path)?;
                let rebuilt = if events.is_empty() {
                    rebuild(root, sp_path)
                } else {
                    state_from_events(&events, warning, false)
                };
                return Ok(Status::Corrupt {
                    quarantine: q,
                    rebuilt,
                });
            }
        }
    }
    Ok(Status::Ok(state_from_events(&events, warning, interrupted)))
}

fn status_json(status: &Status) -> Value {
    match status {
        Status::Ok(s) => s.to_json(),
        Status::Corrupt {
            quarantine,
            rebuilt,
        } => json!({
            "corrompido": true,
            "quarentena": quarantine.to_string_lossy(),
            "reconstruido": rebuilt.to_json(),
        }),
    }
}

fn hold(root: &Path, slug: &str, a: &crate::pyargs::Args) -> (String, String, i32) {
    let phase = a.get("fase").unwrap_or("da");
    let step = a.get("passo").unwrap_or("p1");
    if let Err(e) = begin(root, slug, phase, step, true) {
        return (String::new(), format!("{e}\n"), 1);
    }
    if let Err(e) = kf_disco::tomar(root, slug, a.get("painel"), Some(kf_disco::pid_proprio())) {
        return (String::new(), format!("{e}\n"), 1);
    }
    if !crate::journal_signals::install(root, slug) {
        return (String::new(), "signals not installed\n".into(), 1);
    }
    println!("pronto");
    let _ = std::io::stdout().flush();
    std::thread::sleep(std::time::Duration::from_secs(60));
    (String::new(), String::new(), 0)
}

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-journal: error: {msg}\nuse: kf sp-journal --help\n"),
        2,
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("sp-journal", args, run_inner(args))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "slug",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "legacy",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "aplicar",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "n",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "raiz",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "fase",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "passo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "motivo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "nao-idempotente",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "sp",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "painel",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "commit-dir",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "cmd",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "rc",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "ref",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "evidencia",
            valor: true,
            obrigatoria: false,
        },
    ];
    let args: Vec<String> = args
        .iter()
        .map(|x| {
            if x == "-n" {
                "--n".to_string()
            } else {
                x.clone()
            }
        })
        .collect();
    let args = &args[..];
    if args.iter().any(|x| x == "-h" || x == "--help") {
        if let Some(h) = args
            .iter()
            .find_map(|x| crate::sp_journal_agent::command_help(x))
        {
            return (h.to_string(), String::new(), 0);
        }
    }
    let a = match parse_args(args, &opts, &["comando", "nome"], 1, 2) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return usage_error(&e),
    };
    let command = a.posicionais[0].as_str();
    let pointer = match command {
        "inicio" => Some("use passo <fase>/<passo>"),
        "show" => Some("use ver or estado"),
        "status" | "resume" => Some("use estado"),
        _ => None,
    };
    if let Some(hint) = pointer {
        return usage_error(&format!(
            "argument comando: unknown command '{command}'; {hint}"
        ));
    }
    if ![
        "estado",
        "passo",
        "fim",
        "revertido",
        "skip",
        "evidencia",
        "done",
        "hold",
        "lista",
        "ver",
        "limpar",
    ]
    .contains(&command)
    {
        return usage_error(&format!(
            "argument comando: invalid choice: '{command}' (choose from 'passo', 'fim', 'estado', 'lista', 'ver', 'limpar', 'revertido', 'skip', 'evidencia', 'done')"
        ));
    }
    let name = a.posicionais.get(1).map(String::as_str);
    if command == "estado" {
        if let Some(extra) = name {
            return usage_error(&format!(
                "estado takes no positional argument; use: kf sp-journal estado --slug {extra}"
            ));
        }
    }
    let sp = a.get("sp").map(PathBuf::from);
    let cwd_root = || match a.get("raiz") {
        Some(r) => PathBuf::from(r),
        None => default_root(),
    };
    if command == "lista" {
        return crate::sp_journal_agent::lista(&cwd_root());
    }
    if command == "limpar" {
        return crate::sp_journal_agent::limpar(&cwd_root(), a.flag("aplicar"));
    }
    let slug_owned = match a.get("slug").filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => match crate::sp_journal_agent::infer_slug(
            &a.get("raiz").map(PathBuf::from).unwrap_or_else(cwd_root),
        ) {
            Ok(s) => s,
            Err(reply) => return reply,
        },
    };
    let slug = slug_owned.as_str();
    let (root, raiz_aviso) = match a.get("raiz") {
        Some(r) => (PathBuf::from(r), String::new()),
        None => match kf_wt::sb_worktree::worktree_for_slug(Path::new("."), slug) {
            Ok(Some(p)) => (p, String::new()),
            Ok(None) => (default_root(), String::new()),
            Err(e) => (
                default_root(),
                format!(
                    "aviso: falha ao resolver a worktree de '{slug}': {e}; a usar a raiz do repo\n"
                ),
            ),
        },
    };
    let with_warning = |(o, e, rc): (String, String, i32)| (o, format!("{raiz_aviso}{e}"), rc);
    if command == "hold" {
        let (o, e, rc) = hold(&root, slug, &a);
        return (o, format!("{raiz_aviso}{e}"), rc);
    }
    if command == "ver" {
        return with_warning(crate::sp_journal_agent::ver(
            &root,
            slug,
            a.get("n").unwrap_or("10"),
        ));
    }
    let commit_dir = a.get("commit-dir").map(PathBuf::from);
    if command == "passo" {
        let given = name.or_else(|| a.get("passo")).unwrap_or("");
        return with_warning(crate::sp_journal_agent::passo(
            &root,
            slug,
            given,
            a.get("fase"),
            !a.flag("nao-idempotente"),
            sp.as_deref(),
            commit_dir.as_deref(),
        ));
    }
    if command == "fim" && a.get("fase").is_none() && a.get("passo").is_none() {
        return with_warning(crate::sp_journal_agent::fim(&root, slug));
    }
    if command == "done" {
        let (Some(phase), Some(evidence)) = (a.get("fase"), a.get("evidencia")) else {
            return usage_error("done exige --fase e --evidencia");
        };
        return match crate::phase_proof::done(&root, slug, phase, evidence) {
            Ok(()) => (String::new(), raiz_aviso, 0),
            Err(e) => (String::new(), format!("{e}\n{raiz_aviso}"), 1),
        };
    }
    if command == "evidencia" {
        let (Some(phase), Some(cmd), Some(rc), Some(reference)) = (
            a.get("fase"),
            a.get("cmd"),
            a.get("rc").and_then(|v| v.parse::<i32>().ok()),
            a.get("ref"),
        ) else {
            return usage_error("evidencia exige --fase, --cmd, --rc (inteiro) e --ref");
        };
        let step = a.get("passo").filter(|s| !s.is_empty());
        return match evidence_step(&root, slug, (phase, step), cmd, rc, reference) {
            Ok(()) => (String::new(), raiz_aviso, 0),
            Err(e) => (String::new(), format!("{e}\n{raiz_aviso}"), 1),
        };
    }
    if ["fim", "revertido", "skip"].contains(&command) {
        let phase = match a.get("fase").filter(|s| !s.is_empty()) {
            Some(p) => p,
            None => return usage_error("--fase e --passo são obrigatórios"),
        };
        let step = match a.get("passo").filter(|s| !s.is_empty()) {
            Some(p) => p,
            None if command == "skip" => phase,
            None => return usage_error("--fase e --passo são obrigatórios"),
        };
        if command == "skip" && a.get("motivo").unwrap_or("").is_empty() {
            return usage_error("--motivo é obrigatório em skip");
        }
        if command == "skip" {
            let optional = crate::phases::canonical_of(&crate::phases::normalise_phase(phase))
                .filter(|p| !crate::phases::REQUIRED.contains(p));
            if let Some(name) = optional {
                let warning = format!(
                    "aviso: phase '{name}' is optional, nothing recorded; if one of its steps is open, run kf sp-journal fim\n"
                );
                return (String::new(), format!("{warning}{raiz_aviso}"), 0);
            }
        }
        let result = match command {
            "fim" => finish(&root, slug, phase, step),
            "skip" => skip(&root, slug, phase, step, a.get("motivo").unwrap_or("")),
            _ => reverted(&root, slug, phase, step),
        };
        return match result {
            Ok(()) => (String::new(), raiz_aviso, 0),
            Err(e) => (String::new(), format!("{e}\n{raiz_aviso}"), 1),
        };
    }
    if command == "estado" && !a.flag("legacy") {
        return with_warning(crate::sp_journal_agent::estado(&root, slug, sp.as_deref()));
    }
    let status = match state(&root, slug, sp.as_deref()) {
        Ok(s) => s,
        Err(e) => return (String::new(), format!("{e}\n"), 1),
    };
    let mut err = String::new();
    if let Status::Corrupt { quarantine, .. } = &status {
        err = format!(
            "aviso: estado corrompido em quarentena: {}\n",
            quarantine.display()
        );
    }
    err = format!("{raiz_aviso}{err}");
    (format!("{}\n", dumps(&status_json(&status), false)), err, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl std::ops::Deref for Tmp {
        type Target = PathBuf;
        fn deref(&self) -> &PathBuf {
            &self.0
        }
    }

    impl AsRef<std::path::Path> for Tmp {
        fn as_ref(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp(tag: &str) -> Tmp {
        let d = kf_test::scratch(&format!("kf-sp-journal-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        crate::sp_resolve::set_root_override(Some(&d.join("central")));
        Tmp(d)
    }

    fn ok(status: Status) -> State {
        match status {
            Status::Ok(s) => s,
            other => panic!("expected Ok, got {other:?}"),
        }
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn skip_prior(d: &Tmp, slug: &str, fase: &str) {
        let target = crate::phases::canonical_of(fase).unwrap();
        let idx = crate::phases::CANONICAL
            .iter()
            .position(|p| *p == target)
            .unwrap();
        for p in crate::phases::REQUIRED {
            if crate::phases::CANONICAL
                .iter()
                .position(|q| *q == p)
                .unwrap()
                < idx
            {
                skip(d, slug, p, "p0", "teste").unwrap();
            }
        }
    }

    #[test]
    fn checkpoint_write_is_atomic_and_never_partial() {
        let t = tmp("atomico-checkpoint");
        for i in 0..10 {
            write_checkpoint(&t, "sp-a", Some("da"), Some(&i.to_string()), None).unwrap();
            let (state, _journal) = paths(&t, "sp-a");
            let v = kf_disco::read_json(&state).expect("checkpoint sempre JSON válido");
            assert_eq!(v["fase"], json!("da"));
            assert_eq!(v["interrompido"], json!(false));
            let dir = state.parent().unwrap();
            for e in std::fs::read_dir(dir).unwrap() {
                let nome = e.unwrap().file_name().to_string_lossy().into_owned();
                assert!(!nome.ends_with(".tmp"), "tmp por limpar: {nome}");
            }
        }
        assert_eq!(
            std::fs::read_dir(t.join(".kaizen").join("estado"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn begin_writes_checkpoint_with_phase_step_and_false_interrupted() {
        let t = tmp("begin-checkpoint");
        skip_prior(&t, "sp-b", "gates");
        begin(&t, "sp-b", "gates", "g1", false).unwrap();
        let (state, journal) = paths(&t, "sp-b");
        assert!(journal.exists());
        let v = kf_disco::read_json(&state).unwrap();
        assert_eq!(v["fase"], json!("gates"));
        assert_eq!(v["passo"], json!("g1"));
        assert_eq!(v["interrompido"], json!(false));
    }

    #[test]
    fn begin_without_finish_is_interrupted() {
        let d = tmp("interrupted");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        begin(&d, "s", "da", "p2", true).unwrap();
        finish(&d, "s", "da", "p1").unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert_eq!(s.interrupted_steps, strs(&["p2"]));
        assert_eq!(s.action, "repetir");
        assert_eq!(s.phase.as_deref(), Some("da"));
        assert_eq!(s.step.as_deref(), Some("p1"));
    }

    #[test]
    fn no_interruption_means_nothing_to_do() {
        let d = tmp("nothing");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        finish(&d, "s", "da", "p1").unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert!(s.interrupted_steps.is_empty());
        assert_eq!(s.action, "nada");
    }

    #[test]
    fn state_without_files_is_empty() {
        let d = tmp("empty");
        let s = ok(state(&d, "s", None).unwrap());
        assert_eq!(s, State::new());
    }

    #[test]
    fn non_idempotent_step_reverts() {
        let d = tmp("revert");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", false).unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert_eq!(s.action, "reverter");
    }

    #[test]
    fn reverted_closes_the_step() {
        let d = tmp("reverted");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", false).unwrap();
        reverted(&d, "s", "da", "p1").unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert!(s.interrupted_steps.is_empty());
        assert_eq!(s.action, "nada");
    }

    #[test]
    fn repeated_step_closes_with_the_last_finish() {
        let d = tmp("repeat");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        begin(&d, "s", "da", "p1", true).unwrap();
        finish(&d, "s", "da", "p1").unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert!(s.interrupted_steps.is_empty());
    }

    #[test]
    fn same_step_in_another_phase_stays_open() {
        let d = tmp("phases");
        skip_prior(&d, "s", "dp");
        begin(&d, "s", "dp", "1", true).unwrap();
        finish(&d, "s", "dp", "1").unwrap();
        begin(&d, "s", "da", "1", true).unwrap();
        let events = read_journal(&paths(&d, "s").1).unwrap().0;
        let open = open_steps(&events);
        assert_eq!(open, vec![("da".to_string(), "1".to_string(), true)]);
    }

    #[test]
    fn checkpoint_is_written_with_the_contract_fields() {
        let d = tmp("checkpoint");
        skip_prior(&d, "s", "dp");
        begin(&d, "s", "dp", "x", true).unwrap();
        let cp = kf_disco::read_json(&paths(&d, "s").0).unwrap();
        assert_eq!(cp["slug"], "s");
        assert_eq!(cp["fase"], "dp");
        assert_eq!(cp["passo"], "x");
        assert_eq!(cp["interrompido"], false);
        assert!(cp["ts"].as_str().unwrap().ends_with("+00:00"));
    }

    #[test]
    fn event_line_has_the_contract_fields_and_is_ascii() {
        let d = tmp("event");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "ação", false).unwrap();
        let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
        assert!(raw.is_ascii() && raw.ends_with('\n'));
        let line: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
        let keys: Vec<&str> = line
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["ts", "pid", "fase", "passo", "evento", "idempotente"]
        );
        assert_eq!(line["passo"], "ação");
        assert_eq!(line["idempotente"], false);
    }

    #[test]
    fn truncated_last_line_is_tolerated() {
        let d = tmp("truncated");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let jp = paths(&d, "s").1;
        let mut f = std::fs::OpenOptions::new().append(true).open(&jp).unwrap();
        f.write_all(br#"{"ts": "x", "fase": "da", "pa"#).unwrap();
        let s = ok(state(&d, "s", None).unwrap());
        assert_eq!(s.interrupted_steps, strs(&["p1"]));
        assert_eq!(
            s.warning.as_deref(),
            Some("última linha do journal truncada: ignorada")
        );
    }

    #[test]
    fn append_after_truncated_tail_does_not_glue_lines() {
        let d = tmp("glue");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let jp = paths(&d, "s").1;
        let mut f = std::fs::OpenOptions::new().append(true).open(&jp).unwrap();
        f.write_all(br#"{"fase": "da", "pa"#).unwrap();
        drop(f);
        finish(&d, "s", "da", "p1").unwrap();
        let (events, warning) = read_journal(&jp).unwrap();
        assert_eq!(events.len(), 2);
        assert!(warning.is_none());
        let quarantined = std::fs::read_dir(jp.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains(".journal.jsonl.corrupt-")
            });
        assert!(quarantined);
    }

    #[test]
    fn valid_tail_without_newline_is_closed_without_quarantine() {
        let d = tmp("valid-tail");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let jp = paths(&d, "s").1;
        let text = std::fs::read_to_string(&jp).unwrap();
        std::fs::write(&jp, text.trim_end()).unwrap();
        finish(&d, "s", "da", "p1").unwrap();
        let (events, _) = read_journal(&jp).unwrap();
        assert_eq!(events.len(), 2);
        let count = std::fs::read_dir(jp.parent().unwrap()).unwrap().count();
        assert_eq!(count, 2);
    }

    #[test]
    fn invalid_middle_line_goes_to_quarantine_and_rebuilds() {
        let d = tmp("middle");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let jp = paths(&d, "s").1;
        let text = std::fs::read_to_string(&jp).unwrap();
        std::fs::write(&jp, format!("lixo\n{text}")).unwrap();
        match state(&d, "s", None).unwrap() {
            Status::Corrupt {
                quarantine,
                rebuilt,
            } => {
                assert!(quarantine.exists());
                assert!(!jp.exists());
                assert!(rebuilt.rebuilt);
            }
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn wrong_shaped_events_are_rejected() {
        for line in [
            "[]",
            "{}",
            r#"{"evento": "inicio"}"#,
            r#"{"evento": "x", "fase": "a", "passo": "b"}"#,
            r#"{"evento": "inicio", "fase": 1, "passo": "b"}"#,
            "not json",
        ] {
            assert!(parse_event(line.as_bytes()).is_none(), "{line}");
        }
        assert!(parse_event(br#"{"evento": "fim", "fase": "a", "passo": "b"}"#).is_some());
    }

    #[test]
    fn corrupt_checkpoint_is_quarantined_and_rebuilt_from_the_journal() {
        let d = tmp("cp-corrupt");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let cp = paths(&d, "s").0;
        std::fs::write(&cp, "{nao é json").unwrap();
        match state(&d, "s", None).unwrap() {
            Status::Corrupt {
                quarantine,
                rebuilt,
            } => {
                assert!(quarantine.exists());
                assert_eq!(rebuilt.interrupted_steps, strs(&["p1"]));
            }
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn non_object_checkpoint_is_corrupt() {
        let d = tmp("cp-list");
        std::fs::create_dir_all(d.join(".kaizen/estado")).unwrap();
        std::fs::write(paths(&d, "s").0, "[1]").unwrap();
        assert!(matches!(
            state(&d, "s", None).unwrap(),
            Status::Corrupt { .. }
        ));
    }

    #[test]
    fn interrupted_flag_comes_from_the_checkpoint() {
        let d = tmp("flag");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let mut extra = Map::new();
        extra.insert("interrompido".into(), json!(true));
        write_checkpoint(&d, "s", Some("da"), Some("p1"), Some(&extra)).unwrap();
        assert!(ok(state(&d, "s", None).unwrap()).interrupted);
    }

    #[test]
    fn rebuild_reads_the_sp_frontmatter_phase() {
        let d = tmp("rebuild");
        let sp = d.join("sp.md");
        std::fs::write(&sp, "---\nslug: x\nphase: DA\n---\n# t\n").unwrap();
        let s = rebuild(&d, Some(&sp));
        assert_eq!(s.phase.as_deref(), Some("DA"));
        assert!(s.rebuilt);
        assert_eq!(
            s.warning.as_deref(),
            Some("estado reconstruído do git e do frontmatter do SP")
        );
    }

    #[test]
    fn rebuild_without_git_or_sp_does_not_fail() {
        let d = tmp("rebuild-none");
        let s = rebuild(&d.join("nao-existe"), Some(&d.join("nao.md")));
        assert!(s.rebuilt);
        assert_eq!(s.phase, None);
    }

    #[test]
    fn rebuild_accepts_bom_and_crlf() {
        let d = tmp("bom");
        let sp = d.join("sp.md");
        std::fs::write(&sp, "\u{feff}---\r\nphase: DR\r\n---\r\n").unwrap();
        assert_eq!(rebuild(&d, Some(&sp)).phase.as_deref(), Some("DR"));
    }

    #[test]
    fn quarantine_never_overwrites() {
        let d = tmp("never");
        let f = d.join("x.json");
        let mut seen = std::collections::HashSet::new();
        for _ in 0..5 {
            std::fs::write(&f, "a").unwrap();
            assert!(seen.insert(quarantine(&f).unwrap()));
        }
    }

    #[test]
    fn path_with_spaces_and_accents_works() {
        let d = tmp("espaços ção");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        assert_eq!(
            ok(state(&d, "s", None).unwrap()).interrupted_steps,
            strs(&["p1"])
        );
    }

    #[test]
    fn crlf_in_a_journal_line_is_preserved_and_parsed() {
        let d = tmp("crlf");
        let jp = paths(&d, "s").1;
        std::fs::create_dir_all(jp.parent().unwrap()).unwrap();
        std::fs::write(
            &jp,
            "{\"fase\": \"da\", \"passo\": \"a\\r\\nb\", \"evento\": \"inicio\"}\n",
        )
        .unwrap();
        let (events, _) = read_journal(&jp).unwrap();
        assert_eq!(events[0].step, "a\r\nb");
    }

    #[test]
    fn every_truncation_leaves_a_readable_state() {
        let d = tmp("truncation");
        skip_prior(&d, "s", "da");
        for i in 0..4 {
            begin(&d, "s", "da", &format!("p{i}"), i % 2 == 0).unwrap();
            finish(&d, "s", "da", &format!("p{i}")).unwrap();
        }
        begin(&d, "s", "da", "last", true).unwrap();
        let jp = paths(&d, "s").1;
        let full = std::fs::read(&jp).unwrap();
        for cut in 0..=full.len() {
            std::fs::write(&jp, &full[..cut]).unwrap();
            let s = state(&d, "s", None).unwrap();
            assert!(matches!(s, Status::Ok(_)), "cut {cut}");
        }
    }

    #[test]
    fn begin_renews_a_live_lock_without_pid() {
        let d = tmp("lock");
        skip_prior(&d, "s", "da");
        kf_disco::tomar(&d, "s", Some("p"), None).unwrap();
        let before = kf_disco::read_json(&kf_disco::caminho_lock_sp(&d, "s")).unwrap()["hb"]
            .as_f64()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        begin(&d, "s", "da", "p1", true).unwrap();
        let after = kf_disco::read_json(&kf_disco::caminho_lock_sp(&d, "s")).unwrap()["hb"]
            .as_f64()
            .unwrap();
        assert!(after > before);
    }

    fn noise(seed: &mut u64, max: usize) -> Vec<u8> {
        let mut next = || {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed
        };
        let len = (next() as usize) % (max + 1);
        (0..len).map(|_| next() as u8).collect()
    }

    #[test]
    fn arbitrary_checkpoint_bytes_never_fail_and_are_never_lost() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        for i in 0..80 {
            let d = tmp(&format!("noise-cp-{i}"));
            skip_prior(&d, "s", "da");
            begin(&d, "s", "da", "p1", true).unwrap();
            let cp = paths(&d, "s").0;
            let junk = noise(&mut seed, 300);
            std::fs::write(&cp, &junk).unwrap();
            let valid = std::str::from_utf8(&junk)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(t).ok())
                .is_some_and(|v| v.is_object());
            match state(&d, "s", None).unwrap() {
                Status::Ok(s) => {
                    assert!(valid);
                    assert_eq!(s.interrupted_steps, strs(&["p1"]));
                }
                Status::Corrupt {
                    quarantine,
                    rebuilt,
                } => {
                    assert!(!valid);
                    assert_eq!(std::fs::read(&quarantine).unwrap(), junk);
                    assert!(!cp.exists());
                    assert_eq!(rebuilt.interrupted_steps, strs(&["p1"]));
                }
            }
        }
    }

    #[test]
    fn arbitrary_journal_bytes_never_fail_and_writing_afterwards_works() {
        let mut seed = 0x2545f4914f6cdd1du64;
        let (mut corrupt, mut readable) = (0, 0);
        for i in 0..48 {
            let d = tmp(&format!("noise-jl-{i}"));
            skip_prior(&d, "s", "da");
            for k in 0..(i % 4) {
                begin(&d, "s", "da", &format!("p{k}"), true).unwrap();
            }
            let jp = paths(&d, "s").1;
            std::fs::create_dir_all(jp.parent().unwrap()).unwrap();
            let mut before = std::fs::read(&jp).unwrap_or_default();
            let junk = noise(&mut seed, 300);
            before.extend_from_slice(&junk);
            std::fs::write(&jp, &before).unwrap();
            match state(&d, "s", None).unwrap() {
                Status::Corrupt { quarantine, .. } => {
                    corrupt += 1;
                    assert_eq!(std::fs::read(&quarantine).unwrap(), before);
                    assert!(!jp.exists());
                }
                Status::Ok(s) => {
                    readable += 1;
                    assert!(["repetir", "reverter", "nada"].contains(&s.action.as_str()))
                }
            }
            skip_prior(&d, "s", "da");
            begin(&d, "s", "da", "depois", true).unwrap();
            let after = ok(state(&d, "s", None).unwrap());
            assert!(after.interrupted_steps.contains(&"depois".to_string()));
        }
        assert!(
            corrupt > 0 && readable > 0,
            "{corrupt} corrupt, {readable} readable"
        );
    }

    #[test]
    fn checkpoint_median_is_under_200_ms() {
        let d = tmp("perf");
        skip_prior(&d, "perf", "da");
        begin(&d, "perf", "da", "0", true).unwrap();
        let mut times: Vec<f64> = (0..5)
            .map(|i| {
                let started = std::time::Instant::now();
                let mut extra = Map::new();
                extra.insert("i".into(), json!(i));
                write_checkpoint(&d, "perf", Some("da"), Some(&i.to_string()), Some(&extra))
                    .unwrap();
                started.elapsed().as_secs_f64()
            })
            .collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(times[2] < 0.2);
        assert_eq!(
            ok(state(&d, "perf", None).unwrap()).phase.as_deref(),
            Some("da")
        );
    }

    #[test]
    fn begin_remembers_the_current_step_and_interrupt_records_it() {
        let d = tmp("interrupt");
        skip_prior(&d, "s", "gates");
        begin(&d, "s", "gates", "g1", true).unwrap();
        kf_disco::tomar(&d, "s", Some("p"), Some(kf_disco::pid_proprio())).unwrap();
        assert!(on_interrupt(&d, "s"));
        let cp = kf_disco::read_json(&paths(&d, "s").0).unwrap();
        assert_eq!(cp["interrompido"], true);
        assert_eq!(cp["fase"], "gates");
        assert_eq!(cp["passo"], "g1");
        assert_eq!(kf_disco::dono(&d, "s", None)["estado"], "livre");
    }

    #[test]
    fn interrupt_with_a_failing_disk_returns_false() {
        let d = tmp("interrupt-fail");
        std::fs::write(d.join(".kaizen"), "ficheiro").unwrap();
        assert!(!on_interrupt(&d, "s"));
    }

    fn call(args: &[&str]) -> (String, String, i32) {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run_inner(&v)
    }

    #[test]
    fn estado_rejects_a_positional_slug_instead_of_answering_for_another_sp() {
        let (out, err, rc) = call(&["estado", "other", "--slug", "s"]);
        assert_eq!(rc, 2);
        assert!(out.is_empty());
        assert!(err.contains("kf sp-journal estado --slug other"), "{err}");
    }

    #[test]
    fn evidence_records_phase_and_rejects_bad_proof() {
        let d = tmp("evidence");
        let root = d.to_string_lossy().into_owned();
        let base = ["--slug", "s", "--raiz", root.as_str()];
        let run = |extra: &[&str]| {
            let mut a: Vec<&str> = vec!["evidencia"];
            a.extend_from_slice(&base);
            a.extend_from_slice(extra);
            call(&a)
        };
        assert_eq!(
            run(&[
                "--fase",
                "gates",
                "--cmd",
                "kf gate --full",
                "--rc",
                "0",
                "--ref",
                "pr#1"
            ])
            .2,
            0
        );
        assert_eq!(
            run(&[
                "--fase",
                "gates",
                "--cmd",
                "kf gate --full",
                "--rc",
                "1",
                "--ref",
                "pr#1"
            ])
            .2,
            1
        );
        assert_eq!(
            run(&[
                "--fase",
                "gates",
                "--cmd",
                "kf gate --full",
                "--rc",
                "0",
                "--ref",
                " "
            ])
            .2,
            1
        );
        assert_eq!(
            run(&["--fase", "nope", "--cmd", "x", "--rc", "0", "--ref", "r"]).2,
            1
        );
        assert_eq!(run(&["--fase", "gates"]).2, 2);
        let text = std::fs::read_to_string(paths(&d, "s").1).unwrap();
        assert!(
            text.contains("auto-evidencia: cmd=kf gate --full rc=0 ref=pr#1"),
            "{text}"
        );
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn cli_begin_finish_and_state() {
        let d = tmp("cli");
        skip_prior(&d, "s", "da");
        let root = d.to_string_lossy().into_owned();
        let base = ["--slug", "s", "--raiz", root.as_str()];
        let with = |cmd: &'static str, extra: &[&'static str]| {
            let mut a: Vec<&str> = vec![cmd];
            a.extend_from_slice(&base);
            a.extend_from_slice(extra);
            call(&a)
        };
        assert_eq!(with("passo", &["--fase", "da", "--passo", "p1"]).2, 0);
        let (out, _, rc) = with("estado", &["--legacy"]);
        assert_eq!(rc, 0);
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["interrompidos"], json!(["p1"]));
        assert_eq!(v["acao"], "repetir");
        assert!(out.contains("\"acao\": \"repetir\", \"aviso\": null"));
        assert_eq!(with("fim", &["--fase", "da", "--passo", "p1"]).2, 0);
        let (out, _, _) = with("estado", &["--legacy"]);
        assert!(out.contains("\"interrompidos\": []"));
    }

    #[test]
    fn cli_without_phase_or_step_is_a_usage_error() {
        let d = tmp("cli-usage");
        let root = d.to_string_lossy().into_owned();
        let (_, err, rc) = call(&["revertido", "--slug", "s", "--raiz", root.as_str()]);
        assert_eq!(rc, 2);
        assert!(err.contains("--fase e --passo são obrigatórios"));
    }

    #[test]
    fn cli_requires_slug_and_a_valid_command() {
        let d = tmp("cli-no-slug");
        let root = d.to_string_lossy().into_owned();
        std::env::set_var("KF_SP_ROOT", d.join("central"));
        assert_eq!(call(&["estado", "--raiz", root.as_str()]).2, 2);
        let (_, err, rc) = call(&["nada", "--slug", "s"]);
        assert_eq!(rc, 2);
        assert!(err.contains("invalid choice"));
        assert_eq!(call(&["--help"]).2, 0);
    }

    #[test]
    fn cli_corrupt_state_warns_and_prints_json() {
        let d = tmp("cli-corrupt");
        skip_prior(&d, "s", "da");
        let root = d.to_string_lossy().into_owned();
        begin(&d, "s", "da", "p1", true).unwrap();
        std::fs::write(paths(&d, "s").0, "{").unwrap();
        let (out, err, rc) = call(&["estado", "--legacy", "--slug", "s", "--raiz", root.as_str()]);
        assert_eq!(rc, 0);
        assert!(err.starts_with("aviso: estado corrompido em quarentena: "));
        let v: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(v["corrompido"], true);
        assert_eq!(v["reconstruido"]["interrompidos"], json!(["p1"]));
    }

    #[test]
    fn cli_estado_recovers_a_corrupt_journal_by_itself() {
        let d = tmp("cli-recover");
        skip_prior(&d, "s", "da");
        begin(&d, "s", "da", "p1", true).unwrap();
        let journal = paths(&d, "s").1;
        std::fs::write(&journal, "{\n{}\n").unwrap();
        let root = d.to_string_lossy().into_owned();
        let args = ["estado", "--slug", "s", "--raiz", root.as_str()];
        let (out, err, rc) = call(&args);
        assert_eq!(rc, 0, "{err}");
        assert!(err.contains("corrupt state moved to"), "{err}");
        assert!(serde_json::from_str::<Value>(out.trim()).unwrap()["slug"] == "s");
        let (_, err, rc) = call(&args);
        assert_eq!((rc, err.contains("corrupt")), (0, false), "{err}");
        for gone in ["reconstruir", "inicio", "show", "status", "resume"] {
            let (_, err, rc) = call(&[gone, "--slug", "s", "--raiz", root.as_str()]);
            assert_eq!(rc, 2, "{gone}: {err}");
        }
    }
}
