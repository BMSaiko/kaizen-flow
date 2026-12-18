use crate::pane_backend::{self, Backend, HerdrOptions, Runner, SystemRunner};
use kf_sp::{painel_estado, pane_names};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const TIMEOUT_S: u64 = 5;
pub const FIELDS: [&str; 8] = [
    "painel", "nome", "slug", "fila", "fase", "estado", "pergunta", "vivo",
];
const COLUMNS: [(&str, &str); 6] = [
    ("PAINEL", "painel"),
    ("NOME", "nome"),
    ("SP", "slug"),
    ("FASE", "fase"),
    ("ESTADO", "estado"),
    ("FILA", "fila"),
];

pub type Row = [Option<String>; 8];

fn display(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
    }
}

pub(crate) fn config_backend(repo: &Path) -> String {
    kf_config::painel_backend(&kf_config::ler(repo))
}

pub fn pick_backend(repo: &Path) -> (Option<Box<dyn Backend>>, Option<String>) {
    let config = config_backend(repo);
    let runner: Rc<dyn Runner> = Rc::new(SystemRunner::new(Duration::from_secs(TIMEOUT_S)));
    let env = |k: &str| std::env::var(k).ok();
    let b = pane_backend::choose(
        &config,
        &env,
        &pane_backend::which_path,
        runner,
        None,
        HerdrOptions::default(),
    );
    match b {
        Some(b) => (Some(b), None),
        None => (None, Some(pane_backend::missing(&config))),
    }
}

pub fn alive_ids(backend: Option<&dyn Backend>) -> (Option<Vec<String>>, Option<String>) {
    let Some(b) = backend else {
        return (None, None);
    };
    match b.list() {
        Ok(m) => (Some(m.keys().cloned().collect()), None),
        Err(e) => (None, Some(format!("backend {}: {}", b.name(), e.0))),
    }
}

fn line(sp: &Value, alive: Option<&BTreeSet<String>>, names: &BTreeMap<String, String>) -> Row {
    let pane = display(sp.get("pane")).filter(|p| !p.is_empty());
    let state = display(sp.get("estado"));
    let active = state.as_deref().is_some_and(painel_estado::is_active);
    let vivo = match alive {
        None => None,
        Some(set) if pane.as_ref().is_some_and(|p| set.contains(p)) => Some("vivo".to_string()),
        Some(_) => active.then(|| "morto".to_string()),
    };
    let name = pane.as_ref().and_then(|p| names.get(p).cloned());
    [
        pane,
        name,
        display(sp.get("slug")),
        display(sp.get("fila")),
        display(sp.get("fase")),
        state,
        display(sp.get("pergunta")),
        vivo,
    ]
}

pub fn rows(root: Option<&Path>, queue: Option<&str>, alive: Option<&[String]>) -> Vec<Row> {
    let entries = pane_names::list(alive, root).unwrap_or_default();
    let names: BTreeMap<String, String> = entries
        .iter()
        .filter_map(|e| Some((display(e.get("pane"))?, display(e.get("nome"))?)))
        .collect();
    let set: Option<BTreeSet<String>> = alive.map(|a| a.iter().cloned().collect());
    let mut out = Vec::new();
    for q in painel_estado::queues(root) {
        let qname = display(q.get("fila"));
        if queue.is_some() && qname.as_deref() != queue {
            continue;
        }
        if let Some(sps) = q.get("sps").and_then(Value::as_array) {
            out.extend(sps.iter().map(|sp| line(sp, set.as_ref(), &names)));
        }
    }
    if queue.is_none() && alive.is_some() {
        let main = pane_names::main_name();
        for e in &entries {
            if display(e.get("nome")).as_deref() == Some(main.as_str()) {
                out.push([
                    display(e.get("pane")),
                    display(e.get("nome")),
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some("vivo".to_string()),
                ]);
            }
        }
    }
    out
}

pub fn text(rows: &[Row]) -> String {
    if rows.is_empty() {
        return "sem SPs registados".to_string();
    }
    let idx = |k: &str| FIELDS.iter().position(|f| *f == k).unwrap();
    let mut table: Vec<Vec<String>> = vec![COLUMNS.iter().map(|(c, _)| c.to_string()).collect()];
    for r in rows {
        table.push(
            COLUMNS
                .iter()
                .map(|(_, k)| {
                    let cell = r[idx(k)].clone().unwrap_or_else(|| "-".to_string());
                    if *k == "estado" && r[idx("vivo")].as_deref() == Some("morto") {
                        format!(
                            "{} (morto)",
                            r[idx("estado")]
                                .clone()
                                .unwrap_or_else(|| "None".to_string())
                        )
                    } else {
                        cell
                    }
                })
                .collect(),
        );
    }
    let width: Vec<usize> = (0..COLUMNS.len())
        .map(|i| {
            table
                .iter()
                .map(|l| l[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    table
        .iter()
        .map(|l| {
            let cells: Vec<String> = l
                .iter()
                .enumerate()
                .map(|(i, c)| format!("{c:<w$}", w = width[i]))
                .collect();
            cells.join("  ").trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn json(rows: &[Row]) -> String {
    if rows.is_empty() {
        return "[]".to_string();
    }
    let items: Vec<String> = rows
        .iter()
        .map(|r| {
            let fields: Vec<String> = FIELDS
                .iter()
                .zip(r.iter())
                .map(|(k, v)| {
                    let val = v
                        .as_ref()
                        .map_or("null".to_string(), |s| Value::String(s.clone()).to_string());
                    format!("    \"{k}\": {val}")
                })
                .collect();
            format!("  {{\n{}\n  }}", fields.join(",\n"))
        })
        .collect();
    format!("[\n{}\n]", items.join(",\n"))
}

const USAGE: &str = "usage: kaizen term ls [-h] [--json] [--fila FILA]\n";

pub fn run_with(
    args: &[String],
    root: Option<&Path>,
    backend: Option<Option<Box<dyn Backend>>>,
    warning: Option<String>,
) -> (String, String, i32) {
    let mut as_json = false;
    let mut queue: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--fila" if i + 1 < args.len() => {
                i += 1;
                queue = Some(args[i].clone());
            }
            a if a.starts_with("--fila=") => queue = Some(a["--fila=".len()..].to_string()),
            "-h" | "--help" => {
                return (
                    format!("{USAGE}\nPainéis com SP, fase, estado e fila (só leitura).\n"),
                    String::new(),
                    0,
                );
            }
            other => {
                return (
                    String::new(),
                    format!("{USAGE}kaizen term ls: error: unrecognized arguments: {other}\n"),
                    2,
                )
            }
        }
        i += 1;
    }
    let (backend, warning) = match backend {
        Some(b) => (b, warning),
        None => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            pick_backend(&cwd)
        }
    };
    let (alive, mut err) = alive_ids(backend.as_deref());
    if backend.is_none() {
        err = Some(warning.unwrap_or_else(|| "sem backend de painéis".to_string()));
    }
    let mut stderr = String::new();
    if let Some(e) = err {
        stderr = format!("aviso: {e}; estado dos painéis não verificado\n");
    }
    let rs = rows(root, queue.as_deref(), alive.as_deref());
    let body = if as_json { json(&rs) } else { text(&rs) };
    (format!("{body}\n"), stderr, 0)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    run_with(args, None, None, None)
}
