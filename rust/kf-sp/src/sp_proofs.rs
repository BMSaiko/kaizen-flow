use crate::pyargs::{parse, Opt, AJUDA};
use crate::pydump::dumps;
use crate::pytext::{repr, splitlines, strip, universal_newlines};
use crate::sp_list::Sp;
use crate::sp_report::sp_root_of;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub const CAMPOS: [&str; 10] = [
    "objetivo",
    "feito",
    "ficheiros",
    "gates",
    "criterios",
    "decisoes_auto",
    "experimentar",
    "reverter",
    "pr",
    "imagens",
];
pub const TIPOS: [&str; 4] = ["antes", "depois", "diagrama", "terminal"];
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const DATA_MIN: &str = "2026-11-13";
const PROIBIDOS: [&str; 9] = [
    ".env", ".key", ".pem", ".p12", ".pfx", "id_rsa", ".kdbx", "secrets.", ".secrets",
];
pub const USAGE: &str = "usage: kf sp-provas [-h] [--project PROJECT] [--root ROOT] [--base BASE]\n                    [--cwd CWD] [--imagem IMAGEM] [--tipo TIPO]\n                    [--legenda LEGENDA] [--validar PROVAS_JSON] [--ui]\n                    [slug]\n";

type Out = (String, String, i32);

pub struct GateRes {
    pub cmd: String,
    pub rc: i64,
    pub tail: String,
}

fn rx(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

fn dangerous_rx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(
        &R,
        r"(?i)git\s+(reset|push\s+.*(--force|-f\b))|--force|--hard",
    )
}

pub fn clean(text: &str) -> String {
    splitlines(text)
        .iter()
        .map(|l| {
            if kf_core::secret_scan::scan_line(l).is_some() {
                "[linha cortada: possível segredo]"
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn base_name(p: &str) -> &str {
    let t = p.trim_end_matches('/');
    t.rsplit('/').next().unwrap_or("")
}

pub fn forbidden_path(p: &str) -> bool {
    let name = base_name(p).to_lowercase();
    PROIBIDOS.iter().any(|s| name.contains(s))
}

pub(crate) fn package_dir(sp: &Sp) -> PathBuf {
    sp.path
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(""))
        .join("proofs")
        .join(&sp.slug)
}

fn section_raw(text: &str, title: &str) -> String {
    let head = Regex::new(&format!(r"(?mis)^##\s+{}[^\n]*\n", regex::escape(title))).unwrap();
    let Some(found) = head.find(text) else {
        return String::new();
    };
    let next = Regex::new(r"(?m)^##\s").unwrap();
    let end = next
        .find_at(text, found.end())
        .map_or(text.len(), |m| m.start());
    text[found.end()..end].to_string()
}

fn section(text: &str, titles: &[&str]) -> String {
    for t in titles {
        let c = strip(&section_raw(text, t)).to_string();
        if !c.is_empty() {
            return c;
        }
    }
    String::new()
}

fn useful_lines(text: &str, n: usize) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let bullet = rx(&R, r"^\s*[-*\d.]+\s+");
    splitlines(text)
        .into_iter()
        .filter(|l| !strip(l).is_empty() && !l.starts_with('#'))
        .map(|l| strip(&bullet.replace(l, "")).to_string())
        .take(n)
        .collect()
}

pub fn criteria(text: &str) -> (Vec<String>, Vec<String>) {
    static ITEM: OnceLock<Regex> = OnceLock::new();
    static DONE: OnceLock<Regex> = OnceLock::new();
    static STRIP_DONE: OnceLock<Regex> = OnceLock::new();
    static STRIP_TODO: OnceLock<Regex> = OnceLock::new();
    let item = rx(&ITEM, r"^\s*(?:\d+\.|-)\s+(.*)$");
    let done = rx(&DONE, r"^\[[xX]\]|^✓");
    let strip_done = rx(&STRIP_DONE, r"^(\[[xX]\]|✓)\s*");
    let strip_todo = rx(&STRIP_TODO, r"^\[ \]\s*");
    let (mut met, mut pending) = (Vec::new(), Vec::new());
    for l in splitlines(&section(text, &["4. Success", "Success"])) {
        let Some(m) = item.captures(l) else {
            continue;
        };
        let t = strip(m.get(1).map_or("", |g| g.as_str()));
        if done.is_match(t) {
            met.push(strip_done.replace(t, "").to_string());
        } else {
            pending.push(strip_todo.replace(t, "").to_string());
        }
    }
    (met, pending)
}

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    match out {
        Ok(o) if o.status.success() => strip(&String::from_utf8_lossy(&o.stdout)).to_string(),
        _ => String::new(),
    }
}

fn git_base(cwd: &Path, base: Option<&str>) -> String {
    if let Some(b) = base.filter(|b| !b.is_empty()) {
        return b.to_string();
    }
    for b in ["master", "main"] {
        let mb = git(cwd, &["merge-base", "HEAD", b]);
        if !mb.is_empty() {
            return mb;
        }
    }
    String::new()
}

pub fn changed_files(cwd: &Path, base: Option<&str>) -> Vec<(String, String)> {
    let b = git_base(cwd, base);
    let listing = if b.is_empty() {
        git(cwd, &["diff", "--name-status", "HEAD"])
    } else {
        git(cwd, &["diff", "--name-status", &b])
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for l in splitlines(&listing) {
        let parts: Vec<&str> = l.split('\t').collect();
        if parts.len() >= 2 {
            let est = match parts[0].chars().next() {
                Some('A') => "N",
                Some('D') => "D",
                _ => "M",
            };
            out.insert(parts[parts.len() - 1].to_string(), est.to_string());
        }
    }
    for p in splitlines(&git(cwd, &["ls-files", "--others", "--exclude-standard"])) {
        out.insert(p.to_string(), "N".to_string());
    }
    out.into_iter()
        .filter(|(p, _)| {
            !base_name(p).starts_with("COMMIT_")
                && !forbidden_path(p)
                && !format!("/{p}").contains("/proofs/")
        })
        .collect()
}

fn stat_text(cwd: &Path, base: Option<&str>) -> String {
    let b = git_base(cwd, base);
    if b.is_empty() {
        clean("")
    } else {
        clean(&git(cwd, &["diff", "--stat", &b]))
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

fn last_chars(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    chars[chars.len().saturating_sub(n)..].iter().collect()
}

fn first_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn diagram_svg(files: &[(String, String)]) -> String {
    let mut groups: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for (path, est) in files {
        let p = path.replace('\\', "/");
        let dir = p.rsplit_once('/').map_or(".", |(d, _)| d).to_string();
        *groups
            .entry(dir)
            .or_default()
            .entry(est.clone())
            .or_insert(0) += 1;
    }
    let colors = [("N", "#2da44e"), ("M", "#bf8700"), ("D", "#cf222e")];
    let names = [("N", "novos"), ("M", "alterados"), ("D", "apagados")];
    let rows: Vec<(&String, &BTreeMap<String, i64>)> = groups.iter().collect();
    let maxn = rows
        .iter()
        .map(|(_, g)| g.values().sum::<i64>())
        .max()
        .unwrap_or(1);
    let height = 70 + 28 * rows.len().max(1);
    let mut o = vec![
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"760\" height=\"{height}\" viewBox=\"0 0 760 {height}\" font-family=\"Segoe UI,Arial,sans-serif\" font-size=\"13\">"),
        format!("<rect width=\"760\" height=\"{height}\" fill=\"#ffffff\"/>"),
        format!(
            "<text x=\"16\" y=\"24\" font-size=\"15\" font-weight=\"bold\" fill=\"#1f2328\">O que mudou ({} ficheiros)</text>",
            files.len()
        ),
    ];
    let mut x = 16;
    for (k, color) in colors {
        let name = names.iter().find(|(n, _)| *n == k).map_or("", |(_, v)| v);
        o.push(format!(
            "<rect x=\"{x}\" y=\"36\" width=\"12\" height=\"12\" fill=\"{color}\"/><text x=\"{}\" y=\"47\" fill=\"#1f2328\">{name}</text>",
            x + 18
        ));
        x += 110;
    }
    if rows.is_empty() {
        o.push("<text x=\"16\" y=\"82\" fill=\"#656d76\">sem alterações</text>".to_string());
    }
    for (i, (dir, g)) in rows.iter().enumerate() {
        let y = 62 + 28 * i;
        o.push(format!(
            "<text x=\"16\" y=\"{}\" fill=\"#1f2328\">{}</text>",
            y + 14,
            esc(&last_chars(dir, 42))
        ));
        let mut bx: i64 = 300;
        for (k, color) in colors {
            let n = g.get(k).copied().unwrap_or(0);
            let w = ((n as f64 / maxn as f64) * 380.0).round_ties_even() as i64;
            if w != 0 {
                o.push(format!(
                    "<rect x=\"{bx}\" y=\"{y}\" width=\"{w}\" height=\"18\" fill=\"{color}\"/>"
                ));
                o.push(format!(
                    "<text x=\"{}\" y=\"{}\" fill=\"#ffffff\" font-size=\"11\">{n}</text>",
                    bx + 4,
                    y + 13
                ));
                bx += w;
            }
        }
    }
    o.push("</svg>".to_string());
    o.join("\n")
}

pub fn gates_svg(gates: &[GateRes]) -> String {
    let mut lines: Vec<(String, &str)> = Vec::new();
    for g in gates {
        lines.push((format!("$ {}", g.cmd), "cmd"));
        let tail = splitlines(&g.tail);
        let from = tail.len().saturating_sub(6);
        for l in &tail[from..] {
            lines.push((first_chars(l, 96), "out"));
        }
        lines.push((format!("rc={}", g.rc), if g.rc == 0 { "ok" } else { "mau" }));
    }
    if lines.is_empty() {
        lines.push(("sem gates declarados".to_string(), "out"));
    }
    let height = 20 + 18 * lines.len();
    let color = |k: &str| match k {
        "cmd" => "#79c0ff",
        "out" => "#c9d1d9",
        "ok" => "#3fb950",
        _ => "#f85149",
    };
    let mut o = vec![
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"820\" height=\"{height}\" viewBox=\"0 0 820 {height}\" font-family=\"Consolas,monospace\" font-size=\"13\">"),
        format!("<rect width=\"820\" height=\"{height}\" fill=\"#0d1117\"/>"),
    ];
    for (i, (t, k)) in lines.iter().enumerate() {
        o.push(format!(
            "<text x=\"12\" y=\"{}\" fill=\"{}\" xml:space=\"preserve\">{}</text>",
            26 + 18 * i,
            color(k),
            esc(t)
        ));
    }
    o.push("</svg>".to_string());
    o.join("\n")
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(s) => repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", repr(k), py_repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

fn py_len(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.len(),
        Value::String(s) => s.chars().count(),
        Value::Object(m) => m.len(),
        _ => 0,
    }
}

fn items(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Object(m) => m.keys().map(|k| Value::String(k.clone())).collect(),
        Value::String(s) => s.chars().map(|c| Value::String(c.to_string())).collect(),
        _ => Vec::new(),
    }
}

fn image_problems(images: &Value, dir: Option<&Path>) -> (Vec<String>, Vec<Value>) {
    let (mut p, mut kinds) = (Vec::new(), Vec::new());
    for im in items(images) {
        let Some(m) = im.as_object().filter(|m| {
            ["ficheiro", "legenda", "tipo"]
                .iter()
                .all(|k| m.contains_key(*k))
        }) else {
            p.push("imagens: cada item precisa de ficheiro, legenda e tipo".to_string());
            continue;
        };
        let tipo = &m["tipo"];
        if !TIPOS.iter().any(|t| tipo.as_str() == Some(t)) {
            p.push(format!("imagens: tipo inválido {}", py_repr(tipo)));
        }
        let file = py_str(&m["ficheiro"]);
        if forbidden_path(&file) {
            p.push(format!("imagens: caminho proibido {file}"));
        }
        kinds.push(tipo.clone());
        if let Some(d) = dir {
            if !d.join(&file).is_file() {
                p.push(format!("imagens: ficheiro em falta {file}"));
            }
        }
    }
    (p, kinds)
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for e in rd.flatten() {
        let p = e.path();
        let is_real_dir = e.file_type().is_ok_and(|t| t.is_dir());
        if is_real_dir {
            total += dir_size(&p);
        } else if let Ok(m) = std::fs::metadata(&p) {
            if m.is_file() {
                total += m.len();
            }
        }
    }
    total
}

fn package_problems(d: &Value, ui: bool, dir: Option<&Path>) -> Vec<String> {
    let (mut p, kinds) = image_problems(&d["imagens"], dir);
    let has = |t: &str| kinds.iter().any(|k| k.as_str() == Some(t));
    if ui && !has("depois") {
        p.push("SP com ui: sim exige uma imagem `depois` (app a correr)".to_string());
    }
    if !ui && !(has("diagrama") || has("terminal")) {
        p.push("SP sem UI exige pelo menos uma imagem diagrama ou terminal".to_string());
    }
    if kf_core::secret_scan::scan_line(&dumps(d, false)).is_some() {
        p.push("possível segredo no pacote".to_string());
    }
    if let Some(dir) = dir {
        let total = dir_size(dir);
        if total > MAX_BYTES {
            p.push(format!("pacote com {total} bytes (máximo {MAX_BYTES})"));
        }
    }
    p
}

pub fn validate(d: &Value, ui: bool, dir: Option<&Path>) -> Vec<String> {
    let has = |c: &str| d.as_object().is_some_and(|m| m.contains_key(c));
    let mut p: Vec<String> = CAMPOS
        .iter()
        .filter(|c| !has(c))
        .map(|c| format!("campo em falta: {c}"))
        .collect();
    if !p.is_empty() {
        return p;
    }
    if py_len(&d["feito"]) > 5 {
        p.push("feito: máximo 5 linhas".to_string());
    }
    if py_len(&d["experimentar"]) > 3 {
        p.push("experimentar: máximo 3 linhas".to_string());
    }
    let ok = d["criterios"]
        .as_object()
        .is_some_and(|m| m.contains_key("cumpridos") && m.contains_key("por_cumprir"));
    if !ok {
        p.push("criterios: precisa de cumpridos e por_cumprir".to_string());
    }
    let reverter = match &d["reverter"] {
        Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    };
    for r in reverter {
        let s = py_str(&r);
        if dangerous_rx().is_match(&s) {
            p.push(format!("reverter: comando perigoso (reset/force): {s}"));
        }
    }
    p.extend(package_problems(d, ui, dir));
    p
}

fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    String::from_utf8(bytes)
        .map(|t| universal_newlines(&t))
        .map_err(|e| e.to_string())
}

fn frontmatter_block(text: &str) -> String {
    let Some(rest) = text.strip_prefix("---\n") else {
        return String::new();
    };
    rest.find("\n---")
        .map_or(String::new(), |i| rest[..i].to_string())
}

pub(crate) fn assemble(
    sp: &Sp,
    cwd: Option<&Path>,
    base: Option<&str>,
    gates: &[GateRes],
    pr: &str,
    manual: Vec<Value>,
) -> Result<Value, String> {
    let text = read_text(&sp.path)?;
    let cwd: PathBuf = cwd.map_or_else(
        || sp.path.parent().unwrap_or(Path::new("")).to_path_buf(),
        Path::to_path_buf,
    );
    let files = changed_files(&cwd, base);
    let (met, pending) = criteria(&text);
    let proof = section(&text, &["Prova de done"]);
    let objective_section = section(&text, &["3. Objective", "Objective"]);
    let mut done = useful_lines(&proof, 5);
    if done.is_empty() {
        done = useful_lines(&objective_section, 5);
    }
    let mut exp = useful_lines(&section(&text, &["Como experimentar", "Experimentar"]), 3);
    if exp.is_empty() {
        static R: OnceLock<Regex> = OnceLock::new();
        let cmd = rx(&R, r"cmd:\s*(.+)");
        exp = match cmd.captures(&frontmatter_block(&text)) {
            Some(c) => vec![clean(strip(&c[1]))],
            None => vec!["ver `## Prova de done` no SP".to_string()],
        };
    }
    let b = git_base(&cwd, base);
    let commits: Vec<String> = if b.is_empty() {
        Vec::new()
    } else {
        git(&cwd, &["log", "--format=%h", &format!("{b}..HEAD")])
            .split_whitespace()
            .map(str::to_string)
            .collect()
    };
    let rev = if commits.is_empty() {
        "sem commits ainda: descartar com `git restore` os ficheiros listados".to_string()
    } else {
        format!("git revert --no-edit {}", commits.join(" "))
    };
    let gates_v: Vec<Value> = gates
        .iter()
        .map(|g| json!({"cmd": g.cmd, "rc": g.rc, "tail": clean(&g.tail)}))
        .collect();
    let obj = useful_lines(&objective_section, 1);
    let files_v: Vec<Value> = files
        .iter()
        .map(|(p, e)| json!({"path": p, "estado": e}))
        .collect();
    let mut d = Map::new();
    d.insert("slug".into(), json!(sp.slug));
    d.insert(
        "objetivo".into(),
        json!(obj.first().map_or_else(|| sp.slug.clone(), |o| clean(o))),
    );
    d.insert(
        "feito".into(),
        json!(done.iter().map(|l| clean(l)).collect::<Vec<_>>()),
    );
    d.insert("ficheiros".into(), Value::Array(files_v));
    d.insert("diff_stat".into(), json!(stat_text(&cwd, base)));
    d.insert("gates".into(), Value::Array(gates_v));
    d.insert(
        "criterios".into(),
        json!({"cumpridos": met, "por_cumprir": pending}),
    );
    d.insert(
        "decisoes_auto".into(),
        json!(useful_lines(&section(&text, &["Decisões modo auto"]), 20)
            .iter()
            .map(|l| clean(l))
            .collect::<Vec<_>>()),
    );
    d.insert("experimentar".into(), json!(exp));
    d.insert("reverter".into(), json!([rev]));
    d.insert("pr".into(), json!(pr));
    d.insert("imagens".into(), Value::Array(manual));
    Ok(Value::Object(d))
}

fn pretty(v: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(v).unwrap_or_default())
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn write_package(
    sp: &Sp,
    cwd: Option<&Path>,
    base: Option<&str>,
    gates: &[GateRes],
    pr: &str,
) -> Result<(PathBuf, Value), String> {
    let dir = package_dir(sp);
    write_package_at(sp, &dir, cwd, base, gates, pr).map(|d| (dir, d))
}

pub fn preview_package(
    sp: &Sp,
    cwd: Option<&Path>,
    gates: &[GateRes],
) -> Result<Vec<String>, String> {
    let scratch = std::env::temp_dir().join(format!(
        "kf-package-preview-{}-{}",
        std::process::id(),
        sp.slug
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(package_dir(sp))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
    {
        std::fs::copy(entry.path(), scratch.join(entry.file_name())).map_err(|e| e.to_string())?;
    }
    let problems = write_package_at(sp, &scratch, cwd, None, gates, "")
        .map(|d| validate(&d, has_ui(sp), Some(&scratch)));
    let _ = std::fs::remove_dir_all(&scratch);
    problems
}

fn write_package_at(
    sp: &Sp,
    dir: &Path,
    cwd: Option<&Path>,
    base: Option<&str>,
    gates: &[GateRes],
    pr: &str,
) -> Result<Value, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let previous = dir.join("provas.json");
    let manual: Vec<Value> = std::fs::read_to_string(&previous)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("imagens").cloned())
        .map(|i| {
            items(&i)
                .into_iter()
                .filter(|im| {
                    matches!(
                        im.get("tipo").and_then(Value::as_str),
                        Some("antes") | Some("depois")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut d = assemble(sp, cwd, base, gates, pr, manual)?;
    write_file(&dir.join("diagrama.svg"), &{
        let files: Vec<(String, String)> = d["ficheiros"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|f| {
                        (
                            f["path"].as_str().unwrap_or("").to_string(),
                            f["estado"].as_str().unwrap_or("M").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        diagram_svg(&files)
    })?;
    write_file(&dir.join("gates.svg"), &gates_svg(gates_of(&d).as_slice()))?;
    if let Some(Value::Array(images)) = d.get_mut("imagens") {
        images.push(
            json!({"ficheiro": "diagrama.svg", "legenda": "O que mudou, por pasta", "tipo": "diagrama"}),
        );
        images.push(
            json!({"ficheiro": "gates.svg", "legenda": "Output dos gates", "tipo": "terminal"}),
        );
    }
    write_file(&previous, &pretty(&d))?;
    Ok(d)
}

fn gates_of(d: &Value) -> Vec<GateRes> {
    d["gates"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|g| GateRes {
                    cmd: g["cmd"].as_str().unwrap_or("").to_string(),
                    rc: g["rc"].as_i64().unwrap_or(0),
                    tail: g["tail"].as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn suffix(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => name[i..].to_string(),
        _ => String::new(),
    }
}

pub(crate) fn attach(sp: &Sp, image: &str, kind: &str, caption: &str) -> Result<PathBuf, String> {
    let src = Path::new(image);
    if forbidden_path(image) {
        return Err(format!("caminho proibido: {}", base_name(image)));
    }
    let ext = suffix(base_name(image)).to_lowercase();
    if !(ext == ".png" || ext == ".svg") || !src.is_file() {
        return Err("imagem tem de existir e ser PNG ou SVG".to_string());
    }
    if !TIPOS.contains(&kind) {
        return Err(format!("tipo inválido: {kind}"));
    }
    let dir = package_dir(sp);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("{kind}-{}", base_name(image));
    std::fs::copy(src, dir.join(&name)).map_err(|e| e.to_string())?;
    let f = dir.join("provas.json");
    let mut d: Value = if f.is_file() {
        serde_json::from_str(&read_text(&f)?).map_err(|e| e.to_string())?
    } else {
        json!({"imagens": []})
    };
    let mut images: Vec<Value> = d
        .get("imagens")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.get("ficheiro").and_then(Value::as_str) != Some(&name))
        .collect();
    images.push(json!({"ficheiro": name, "legenda": caption, "tipo": kind}));
    if let Some(m) = d.as_object_mut() {
        m.insert("imagens".into(), Value::Array(images));
    }
    write_file(&f, &pretty(&d))?;
    Ok(dir.join(&name))
}

fn date_of(sp: &Sp) -> Map<String, Value> {
    read_text(&sp.path)
        .map(|t| kf_engine::frontmatter(&t))
        .unwrap_or_default()
}

pub fn requires_package(sp: &Sp) -> bool {
    let fm = date_of(sp);
    let value = fm.get("date").and_then(Value::as_str).unwrap_or("0");
    value
        .split_whitespace()
        .next()
        .is_some_and(|d| d >= DATA_MIN)
}

pub fn has_ui(sp: &Sp) -> bool {
    let fm = date_of(sp);
    fm.get("ui")
        .and_then(Value::as_str)
        .and_then(|v| v.split_whitespace().next())
        == Some("sim")
}

fn options() -> Vec<Opt> {
    let value = |nome| Opt {
        nome,
        valor: true,
        obrigatoria: false,
    };
    vec![
        value("project"),
        value("root"),
        value("base"),
        value("cwd"),
        value("imagem"),
        value("tipo"),
        value("legenda"),
        value("validar"),
        Opt {
            nome: "ui",
            valor: false,
            obrigatoria: false,
        },
    ]
}

fn usage_error(msg: &str) -> Out {
    (
        String::new(),
        format!("{USAGE}kf sp-provas: error: {msg}\n"),
        2,
    )
}

pub fn run(args: &[String]) -> Out {
    let root = sp_root_of(&kf_wt::root::vault_root());
    run_in(args, &root)
}

pub fn run_in(args: &[String], _default_root: &Path) -> Out {
    let a = match parse(args, &options(), &["slug"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return usage_error(&e),
    };
    if let Some(file) = a.get("validar").filter(|v| !v.is_empty()) {
        let f = Path::new(file);
        let parsed =
            read_text(f).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
        let d = match parsed {
            Ok(d) => d,
            Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
        };
        let dir = f.parent().unwrap_or(Path::new(""));
        let probs = validate(&d, a.flag("ui"), Some(dir));
        return if probs.is_empty() {
            ("válido\n".to_string(), String::new(), 0)
        } else {
            (format!("{}\n", probs.join("\n")), String::new(), 1)
        };
    }
    let Some(slug) = a.posicionais.first().filter(|s| !s.is_empty()) else {
        return usage_error("falta o slug");
    };
    let project = a.get("project").filter(|p| !p.is_empty());
    let found: Vec<Sp> = crate::sp_resolve::central_sps()
        .into_iter()
        .filter(|s| s.slug == *slug && project.is_none_or(|p| s.project == p))
        .collect();
    if found.len() != 1 {
        return (
            String::new(),
            format!("erro: SP '{slug}' não encontrado ou ambíguo (--project)\n"),
            2,
        );
    }
    let sp = &found[0];
    let cwd = a.get("cwd").filter(|c| !c.is_empty()).map(Path::new);
    let base = a.get("base").filter(|b| !b.is_empty());
    if let Some(image) = a.get("imagem").filter(|i| !i.is_empty()) {
        return match attach(
            sp,
            image,
            a.get("tipo").filter(|t| !t.is_empty()).unwrap_or("depois"),
            a.get("legenda").unwrap_or(""),
        ) {
            Ok(p) => (format!("{}\n", p.display()), String::new(), 0),
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        };
    }
    match write_package(sp, cwd, base, &[], "") {
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        Ok((dir, d)) => {
            let probs = validate(&d, has_ui(sp), Some(&dir));
            let out = format!("{}\n", dir.join("provas.json").display());
            if probs.is_empty() {
                (out, String::new(), 0)
            } else {
                (out, format!("{}\n", probs.join("\n")), 1)
            }
        }
    }
}
