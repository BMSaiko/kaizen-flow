mod model;
mod render;
mod runner;

pub use model::{measure, problems, refs, NOT_COVERED};
pub use render::{render_edge_cases, render_use_cases};
pub use runner::{evaluate_junit, run_tests};

use serde_json::Value;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: kf catalog [-h] [--check] [--json] [--no-run] [--file FILE] [--root ROOT] [{report,render}]\n";

struct Args {
    action: String,
    check: bool,
    json: bool,
    no_run: bool,
    file: Option<String>,
    root: String,
}

fn parse(args: &[String]) -> Result<Args, (String, i32)> {
    let mut parsed = Args {
        action: "report".into(),
        check: false,
        json: false,
        no_run: false,
        file: None,
        root: ".".into(),
    };
    let mut positional = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg, None),
        };
        match flag {
            "-h" | "--help" => return Err((USAGE.to_string(), 0)),
            "--check" => parsed.check = true,
            "--json" => parsed.json = true,
            "--no-run" => parsed.no_run = true,
            "--file" | "--root" => {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        match args.get(i) {
                            Some(v) => v.clone(),
                            None => {
                                return Err((
                                    format!("{USAGE}kf catalog: error: argument {flag}: expected one argument\n"),
                                    2,
                                ))
                            }
                        }
                    }
                };
                if flag == "--file" {
                    parsed.file = Some(value);
                } else {
                    parsed.root = value;
                }
            }
            "report" | "render" if !positional => {
                parsed.action = flag.to_string();
                positional = true;
            }
            _ => {
                return Err((
                    format!("{USAGE}kf catalog: error: unrecognized arguments: {arg}\n"),
                    2,
                ))
            }
        }
        i += 1;
    }
    Ok(parsed)
}

fn load(file: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(file)
        .map_err(|_| format!("erro: catálogo não encontrado: {}\n", file.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| format!("erro: catálogo ilegível ({}): {e}\n", file.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("erro: catálogo ilegível ({}): {e}\n", file.display()))
}

fn targets(file: &Path, cat: &Value) -> Vec<(PathBuf, String)> {
    let docs = file.parent().map(Path::to_path_buf).unwrap_or_default();
    vec![
        (docs.join("edge-cases.md"), render_edge_cases(cat)),
        (docs.join("use-cases.md"), render_use_cases(cat)),
    ]
}

fn read_md(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|t| t.replace("\r\n", "\n"))
}

fn count(cat: &Value, section: &str) -> usize {
    cat.get(section)
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0)
}

fn check(cat: &Value, file: &Path, root: &Path) -> (String, i32) {
    let mut probs = problems(cat, root);
    if probs.is_empty() {
        for (path, expected) in targets(file, cat) {
            if read_md(&path).as_deref() != Some(expected.as_str()) {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                probs.push(format!(
                    "{name}: desatualizado face ao catálogo (correr: kf catalog render)"
                ));
            }
        }
    }
    let mut out = String::new();
    for p in &probs {
        out.push_str(&format!("- {p}\n"));
    }
    let status = if probs.is_empty() {
        "ok".to_string()
    } else {
        format!("{} problema(s)", probs.len())
    };
    out.push_str(&format!(
        "catalog --check: {status} ({} EC, {} UC)\n",
        count(cat, "edge_cases"),
        count(cat, "use_cases")
    ));
    (out, if probs.is_empty() { 0 } else { 1 })
}

fn render(cat: &Value, file: &Path, root: &Path) -> (String, String, i32) {
    let probs = problems(cat, root);
    if !probs.is_empty() {
        let mut out: String = probs.iter().map(|p| format!("- {p}\n")).collect();
        out.push_str("render: catálogo inválido, nada escrito\n");
        return (out, String::new(), 1);
    }
    let mut out = String::new();
    for (path, expected) in targets(file, cat) {
        let current = std::fs::read(&path).ok();
        let crlf = current
            .as_ref()
            .map(|c| c.windows(2).any(|w| w == b"\r\n"))
            .unwrap_or(false);
        let data = if crlf {
            expected.replace('\n', "\r\n")
        } else {
            expected
        };
        if current.as_deref() != Some(data.as_bytes()) {
            if let Err(e) = std::fs::write(&path, data.as_bytes()) {
                return (out, format!("erro: {}: {e}\n", path.display()), 1);
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            out.push_str(&format!("render: {name} atualizado\n"));
        }
    }
    (out, String::new(), 0)
}

fn report(cat: &Value, root: &Path, as_json: bool, no_run: bool) -> (String, i32) {
    let probs = problems(cat, root);
    if !probs.is_empty() {
        let mut out: String = probs.iter().map(|p| format!("- {p}\n")).collect();
        out.push_str("report: catálogo inválido (corrigir com --check primeiro)\n");
        return (out, 1);
    }
    let list = refs(cat);
    let results = if no_run {
        list.iter().map(|r| (r.clone(), true)).collect()
    } else {
        run_tests(&list, root)
    };
    let measured = measure(cat, &results);
    let ok = measured["ok"].as_bool().unwrap_or(false);
    let rc = if ok { 0 } else { 1 };
    if as_json {
        let text = serde_json::to_string_pretty(&measured).unwrap_or_default();
        return (format!("{text}\n"), rc);
    }
    let mut out = String::new();
    if no_run {
        out.push_str(
            "report --no-run: testes ligados contados sem correr (cobertura real: kf catalog)\n",
        );
    }
    for key in ["ec", "uc"] {
        let d = &measured[key];
        let fraction = d["fracao"].as_f64().unwrap_or(0.0);
        let limit = d["limiar"].as_f64().unwrap_or(0.0);
        let state = if fraction >= limit { "ok" } else { "abaixo" };
        out.push_str(&format!(
            "{}: {}/{} cobertos ({:.2}) · limiar {:.2} · {}\n",
            key.to_uppercase(),
            d["cobertos"],
            d["total"],
            fraction,
            limit,
            state
        ));
    }
    for key in ["ec", "uc"] {
        let missing = measured[key]["em_falta"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !missing.is_empty() {
            let items: Vec<String> = missing
                .iter()
                .map(|m| {
                    format!(
                        "{} ({})",
                        m["id"].as_str().unwrap_or(""),
                        m["motivo"].as_str().unwrap_or("")
                    )
                })
                .collect();
            out.push_str(&format!(
                "{} em falta: {}\n",
                key.to_uppercase(),
                items.join(", ")
            ));
        }
    }
    (out, rc)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let parsed = match parse(args) {
        Ok(p) => p,
        Err((text, 0)) => return (text, String::new(), 0),
        Err((text, rc)) => return (String::new(), text, rc),
    };
    let root = std::fs::canonicalize(&parsed.root).unwrap_or_else(|_| PathBuf::from(&parsed.root));
    let file = parsed
        .file
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("docs").join("catalogo.json"));
    let cat = match load(&file) {
        Ok(c) => c,
        Err(e) => return (String::new(), e, 1),
    };
    if parsed.check {
        let (out, rc) = check(&cat, &file, &root);
        return (out, String::new(), rc);
    }
    if parsed.action == "render" {
        return render(&cat, &file, &root);
    }
    let (out, rc) = report(&cat, &root, parsed.json, parsed.no_run);
    (out, String::new(), rc)
}
