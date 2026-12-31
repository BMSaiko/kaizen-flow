use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::path::{Component, Path};

pub const NOT_COVERED: &str = "por cobrir";

pub(crate) const EC_FIELDS: [&str; 6] =
    ["id", "categoria", "gatilho", "esperado", "filho", "teste"];
pub(crate) const UC_FIELDS: [&str; 6] =
    ["id", "objetivo", "comando", "resultado", "filho", "teste"];

pub(crate) fn disp(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn filled(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(s)) if !s.trim().is_empty())
}

pub(crate) fn split_ref(reference: &Value) -> Option<(String, String)> {
    let text = reference.as_str()?;
    if !text.contains("::") {
        return None;
    }
    let mut parts = text.split("::");
    let path_text = parts.next()?;
    let name = text.split("::").last()?.trim().to_string();
    let path = Path::new(path_text);
    let bad_part = path.components().any(|c| match c {
        Component::ParentDir => true,
        Component::Normal(p) => p.to_string_lossy().starts_with('-'),
        _ => false,
    });
    if name.is_empty()
        || path.is_absolute()
        || bad_part
        || path_text.starts_with('/')
        || path_text.starts_with('\\')
        || path_text.contains(':')
    {
        return None;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some("py") | Some("js") | Some("rs") => Some((path_text.to_string(), name)),
        _ => None,
    }
}

fn name_exists(file: &Path, name: &str, class: Option<&str>) -> bool {
    let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let escaped = regex::escape(name);
    match ext {
        "py" => {
            let definition = format!(r"(?:async\s+)?def\s+{escaped}\s*\(");
            match class {
                None => Regex::new(&format!(r"(?m)^{definition}"))
                    .map(|r| r.is_match(&text))
                    .unwrap_or(false),
                Some(class) => {
                    let pattern = format!(
                        r"(?m)^class\s+{}\b[^\n]*:\s*\n((?:[ \t]+[^\n]*\n|[ \t]*\n)*)",
                        regex::escape(class)
                    );
                    let padded = format!("{text}\n");
                    let Some(caps) = Regex::new(&pattern).ok().and_then(|r| r.captures(&padded))
                    else {
                        return false;
                    };
                    let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                    Regex::new(&format!(r"(?m)^[ \t]+{definition}"))
                        .map(|r| r.is_match(body))
                        .unwrap_or(false)
                }
            }
        }
        "rs" => Regex::new(&format!(r"\bfn\s+{escaped}\s*\("))
            .map(|r| r.is_match(&text))
            .unwrap_or(false),
        _ => ['"', '\'', '`']
            .iter()
            .any(|q| text.contains(&format!("{q}{name}{q}"))),
    }
}

fn id_problems(prefix: &str, n: usize, id: &Value, seen: &HashSet<String>) -> Vec<String> {
    let expected = format!("{prefix}-{n:03}");
    let shape = kf_core::rx::built(&format!(r"^{}-\d{{3}}$", regex::escape(prefix)));
    let text = disp(id);
    if !(id.is_string() && shape.is_match(&text)) {
        return vec![format!("{text}: ID mal formado (esperado {prefix}-NNN)")];
    }
    if seen.contains(&text) {
        return vec![format!("{text}: ID duplicado")];
    }
    if text != expected {
        return vec![format!(
            "{text}: buraco ou ordem errada na numeração (esperado {expected})"
        )];
    }
    Vec::new()
}

fn test_problems(id: &str, test: &Value, root: &Path) -> Vec<String> {
    let text = disp(test);
    let Some((path, name)) = split_ref(test) else {
        return vec![format!(
            "{id}: teste '{text}' fora da forma caminho/relativo.py|.js|.rs::nome"
        )];
    };
    if !root.join(&path).is_file() {
        return vec![format!("{id}: ficheiro de teste inexistente {path}")];
    }
    let pieces: Vec<&str> = text.split("::").collect();
    let class = if pieces.len() > 2 {
        Some(pieces[pieces.len() - 2])
    } else {
        None
    };
    if !name_exists(&root.join(&path), &name, class) {
        return vec![format!("{id}: teste '{name}' não existe em {path}")];
    }
    let marker = kf_core::rx!(r"(?i)(?:^|_)(ec|uc)_(\d{3})");
    if let Some(m) = marker.captures(&name) {
        let other = format!("{}-{}", m[1].to_uppercase(), &m[2]);
        if other.chars().take(2).eq(id.chars().take(2)) && other != id {
            return vec![format!(
                "{id}: teste '{name}' tem o nome de {other} (ligado ao EC/UC errado?)"
            )];
        }
    }
    Vec::new()
}

#[derive(Clone, Copy)]
struct Lookup<'a> {
    fields: &'a [&'a str; 6],
    category_ids: &'a [Value],
    children: &'a [Value],
    root: &'a Path,
}

fn item_problems(
    section: &str,
    n: usize,
    id: &Value,
    item: &Map<String, Value>,
    seen: &HashSet<String>,
    lookup: &Lookup,
) -> Vec<String> {
    let Lookup {
        fields,
        category_ids,
        children,
        root,
    } = *lookup;
    let prefix = if section == "edge_cases" { "EC" } else { "UC" };
    let mut problems = id_problems(prefix, n, id, seen);
    let id_text = disp(id);
    for field in &fields[1..] {
        if !filled(item.get(*field)) {
            problems.push(format!("{id_text}: campo {field} em falta ou vazio"));
        }
    }
    if section == "edge_cases" {
        if let Some(cat) = item.get("categoria").filter(|v| truthy(v)) {
            if !category_ids.contains(cat) {
                problems.push(format!("{id_text}: categoria desconhecida {}", disp(cat)));
            }
        }
    }
    if let Some(child) = item.get("filho").filter(|v| truthy(v)) {
        if !children.is_empty() && !children.contains(child) {
            problems.push(format!("{id_text}: filho desconhecido {}", disp(child)));
        }
    }
    if let Some(test) = item.get("teste") {
        if filled(Some(test)) && test.as_str() != Some(NOT_COVERED) {
            problems.extend(test_problems(&id_text, test, root));
        }
    }
    problems
}

fn section_problems(
    section: &str,
    items: Option<&Value>,
    fields: &[&str; 6],
    category_ids: &[Value],
    children: &[Value],
    root: &Path,
    retired: &[Value],
) -> Vec<String> {
    let list = match items {
        Some(Value::Array(a)) if !a.is_empty() => a,
        _ => return vec![format!("{section}: lista não vazia em falta")],
    };
    let lookup = Lookup {
        fields,
        category_ids,
        children,
        root,
    };
    let mut problems = Vec::new();
    let mut seen = HashSet::new();
    let prefix = if section == "edge_cases" { "EC" } else { "UC" };
    let mut n = 0;
    for item in list {
        n += 1;
        while retired
            .iter()
            .any(|r| r.as_str() == Some(&format!("{prefix}-{n:03}")))
        {
            n += 1;
        }
        let Some(object) = item.as_object() else {
            problems.push(format!("{section}[{n}]: tem de ser um objeto"));
            continue;
        };
        let id = object
            .get("id")
            .cloned()
            .unwrap_or_else(|| Value::String(format!("{section}[{n}]")));
        problems.extend(item_problems(section, n, &id, object, &seen, &lookup));
        seen.insert(disp(&id));
    }
    problems
}

pub fn problems(cat: &Value, root: &Path) -> Vec<String> {
    let Some(object) = cat.as_object() else {
        return vec!["catálogo: o topo tem de ser um objeto JSON".to_string()];
    };
    let mut out = Vec::new();
    let limit_ok = object
        .get("limiar")
        .and_then(|l| l.as_object())
        .map(|l| {
            ["ec", "uc"].iter().all(|k| {
                l.get(*k)
                    .and_then(|v| v.as_f64())
                    .map(|f| (0.0..=1.0).contains(&f))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if !limit_ok {
        out.push("limiar: precisa de ec e uc entre 0 e 1".to_string());
    }
    let mut categories: Vec<Value> = match object.get("categorias") {
        Some(Value::Array(a))
            if !a.is_empty()
                && a.iter().all(|c| {
                    c.as_object()
                        .map(|c| {
                            c.get("id").map(truthy).unwrap_or(false)
                                && c.get("titulo").map(truthy).unwrap_or(false)
                        })
                        .unwrap_or(false)
                }) =>
        {
            a.clone()
        }
        _ => Vec::new(),
    };
    if categories.is_empty() {
        out.push("categorias: lista não vazia de {id, titulo}".to_string());
    }
    let category_ids: Vec<Value> = categories.drain(..).map(|c| c["id"].clone()).collect();
    let children: Vec<Value> = match object.get("filhos") {
        Some(Value::Array(a))
            if !a.is_empty()
                && a.iter()
                    .all(|f| matches!(f, Value::String(s) if !s.is_empty())) =>
        {
            a.clone()
        }
        _ => {
            out.push("filhos: lista não vazia de nomes".to_string());
            Vec::new()
        }
    };
    let retired = object
        .get("retirados")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    out.extend(section_problems(
        "edge_cases",
        object.get("edge_cases"),
        &EC_FIELDS,
        &category_ids,
        &children,
        root,
        &retired,
    ));
    out.extend(section_problems(
        "use_cases",
        object.get("use_cases"),
        &UC_FIELDS,
        &category_ids,
        &children,
        root,
        &retired,
    ));
    let edge_cases = object
        .get("edge_cases")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for cid in &category_ids {
        let used = edge_cases
            .iter()
            .any(|e| e.as_object().and_then(|o| o.get("categoria")) == Some(cid));
        if !used {
            out.push(format!("categoria {}: vazia (sem EC)", disp(cid)));
        }
    }
    out
}

pub(crate) fn fraction(covered: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((covered as f64 / total as f64) * 10000.0).round() / 10000.0
    }
}

pub fn measure(cat: &Value, results: &std::collections::HashMap<String, bool>) -> Value {
    let mut out = Map::new();
    let mut ok = true;
    for (section, key) in [("edge_cases", "ec"), ("use_cases", "uc")] {
        let items: Vec<Value> = cat
            .get(section)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut missing = Vec::new();
        for item in &items {
            let test = item.get("teste").filter(|t| truthy(t));
            let id = item.get("id").cloned().unwrap_or(Value::Null);
            match test.and_then(|t| t.as_str()) {
                None => missing.push(json!({"id": id, "motivo": NOT_COVERED})),
                Some(NOT_COVERED) => missing.push(json!({"id": id, "motivo": NOT_COVERED})),
                Some(t) => {
                    if results.get(t) != Some(&true) {
                        let reason = if results.contains_key(t) {
                            "falhou"
                        } else {
                            "sem correr"
                        };
                        missing.push(json!({"id": id, "motivo": reason}));
                    }
                }
            }
        }
        let covered = items.len() - missing.len();
        let frac = fraction(covered, items.len());
        let limit = cat["limiar"][key].clone();
        if frac < limit.as_f64().unwrap_or(0.0) {
            ok = false;
        }
        out.insert(
            key.to_string(),
            json!({
                "total": items.len(),
                "cobertos": covered,
                "fracao": frac,
                "limiar": limit,
                "em_falta": missing,
            }),
        );
    }
    out.insert("ok".to_string(), Value::Bool(ok));
    Value::Object(out)
}

pub fn refs(cat: &Value) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for section in ["edge_cases", "use_cases"] {
        for item in cat
            .get(section)
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            if let Some(t) = item.get("teste").and_then(|t| t.as_str()) {
                if !t.is_empty() && t != NOT_COVERED && !seen.iter().any(|s| s == t) {
                    seen.push(t.to_string());
                }
            }
        }
    }
    seen
}
