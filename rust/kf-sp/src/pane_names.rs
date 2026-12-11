use crate::painel_estado;
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const ROLES: [&str; 5] = ["sp", "autor", "handoff", "fila", "livre"];
pub const MAX_NAME: usize = 48;
pub const FILE: &str = "nomes.json";
pub const ENV_SB: &str = "SB_ROOT";

pub fn main_name() -> String {
    std::env::var("KF_NOME_PRINCIPAL").unwrap_or_else(|_| "kaizen".to_string())
}

pub fn sb_root() -> String {
    match std::env::var(ENV_SB) {
        Ok(v) if !v.is_empty() => v,
        _ => {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join("Documents")
                .join("Second Brain")
                .to_string_lossy()
                .into_owned()
        }
    }
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    !a.is_empty() && norm(a) == norm(b)
}

fn clean(text: &str) -> String {
    let lower = text.to_lowercase();
    let a = Regex::new(r"[^a-z0-9]+")
        .unwrap()
        .replace_all(&lower, "-")
        .into_owned();
    let b = Regex::new(r"-+").unwrap().replace_all(&a, "-").into_owned();
    b.trim_matches('-').to_string()
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn pane_name<S: AsRef<str>>(role: &str, slug: &str, existing: &[S]) -> Result<String, String> {
    if !ROLES.contains(&role) {
        return Err(format!(
            "papel inválido {:?}: use {}",
            role,
            ROLES.join(", ")
        ));
    }
    let s = clean(slug);
    if s.is_empty() {
        return Err(format!("slug sem caracteres válidos: {slug:?}"));
    }
    let used: BTreeSet<&str> = existing.iter().map(|e| e.as_ref()).collect();
    let base = truncate_chars(&format!("{role}-{s}"), MAX_NAME)
        .trim_end_matches('-')
        .to_string();
    if !used.contains(base.as_str()) {
        return Ok(base);
    }
    let mut n = 2;
    loop {
        let suf = format!("-{n}");
        let keep = MAX_NAME - suf.len();
        let cand = format!(
            "{}{}",
            truncate_chars(&base, keep).trim_end_matches('-'),
            suf
        );
        if !used.contains(cand.as_str()) {
            return Ok(cand);
        }
        n += 1;
    }
}

fn path_of(root: Option<&Path>) -> PathBuf {
    painel_estado::root(root).join(FILE)
}

fn str_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "None".to_string(),
        Some(other) => other.to_string(),
    }
}

type Entries = Map<String, Value>;

fn read(root: Option<&Path>) -> Entries {
    let p = path_of(root);
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Entries::new(),
        Err(_) => {
            eprintln!(
                "aviso: registo de nomes corrompido ({}); recriado vazio",
                p.display()
            );
            return Entries::new();
        }
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => m.into_iter().filter(|(_, v)| v.is_object()).collect(),
        _ => {
            eprintln!(
                "aviso: registo de nomes corrompido ({}); recriado vazio",
                p.display()
            );
            Entries::new()
        }
    }
}

fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), sorted(&m[k]));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn write(data: &Entries, root: Option<&Path>) -> Result<(), String> {
    let p = path_of(root);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_file_name(format!("{FILE}.{}.tmp", std::process::id()));
    let text = serde_json::to_string_pretty(&sorted(&Value::Object(data.clone())))
        .map_err(|e| e.to_string())?;
    let res = fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, &p));
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

fn prune(data: Entries, alive: Option<&[String]>) -> (Entries, bool) {
    let Some(alive) = alive else {
        return (data, false);
    };
    let set: BTreeSet<&str> = alive.iter().map(String::as_str).collect();
    let total = data.len();
    let kept: Entries = data
        .into_iter()
        .filter(|(_, e)| set.contains(str_of(e.get("pane")).as_str()))
        .collect();
    let changed = kept.len() != total;
    (kept, changed)
}

fn read_pruned(alive: Option<&[String]>, root: Option<&Path>) -> Result<Entries, String> {
    let (data, changed) = prune(read(root), alive);
    if changed {
        write(&data, root)?;
    }
    Ok(data)
}

fn valid_name(name: &str) -> bool {
    name.chars().count() <= MAX_NAME
        && Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$")
            .unwrap()
            .is_match(name)
}

pub struct Register<'a> {
    pub name: &'a str,
    pub backend: &'a str,
    pub pane: &'a str,
    pub cwd: &'a str,
    pub role: &'a str,
    pub slug: &'a str,
    pub root: Option<&'a Path>,
    pub sb_root: Option<&'a str>,
}

pub fn register(r: &Register) -> Result<Value, String> {
    let main = main_name();
    if r.name == main {
        let sb = r.sb_root.map(str::to_string).unwrap_or_else(sb_root);
        if !same_path(r.cwd, &sb) {
            return Err(format!(
                "o nome {main} é reservado ao painel do Second Brain"
            ));
        }
    } else if !valid_name(r.name) {
        return Err(format!(
            "nome inválido {:?}: minúsculas [a-z0-9-], ≤{MAX_NAME}",
            r.name
        ));
    }
    let mut data = read(r.root);
    let current = data.get(r.name).cloned();
    if let Some(cur) = &current {
        if str_of(cur.get("pane")) != r.pane {
            let extra = if r.name == main {
                format!(" ({main} só tem um painel)")
            } else {
                String::new()
            };
            return Err(format!(
                "o nome {} já pertence ao painel {}{extra}",
                r.name,
                str_of(cur.get("pane"))
            ));
        }
    }
    let created = current
        .as_ref()
        .and_then(|c| c.get("criado"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let mut entry = Map::new();
    entry.insert("nome".into(), r.name.into());
    entry.insert("backend".into(), r.backend.into());
    entry.insert("pane".into(), r.pane.into());
    entry.insert("cwd".into(), r.cwd.into());
    entry.insert("papel".into(), r.role.into());
    entry.insert("slug".into(), r.slug.into());
    entry.insert("criado".into(), created.into());
    let entry = Value::Object(entry);
    data.insert(r.name.to_string(), entry.clone());
    write(&data, r.root)?;
    Ok(entry)
}

pub fn resolve(
    name: &str,
    alive: Option<&[String]>,
    root: Option<&Path>,
) -> Result<Option<Value>, String> {
    Ok(read_pruned(alive, root)?.get(name).cloned())
}

pub fn remove(name: &str, root: Option<&Path>) -> Result<bool, String> {
    let main = main_name();
    if name == main {
        return Err(format!("o painel {main} não se fecha nem se renomeia"));
    }
    let mut data = read(root);
    if data.remove(name).is_none() {
        return Ok(false);
    }
    write(&data, root)?;
    Ok(true)
}

pub fn list(alive: Option<&[String]>, root: Option<&Path>) -> Result<Vec<Value>, String> {
    let data = read_pruned(alive, root)?;
    let mut names: Vec<&String> = data.keys().collect();
    names.sort();
    Ok(names.into_iter().map(|n| data[n].clone()).collect())
}

pub fn detect_main(
    backend: &str,
    alive_cwd: &[(String, String)],
    root: Option<&Path>,
    sb: Option<&str>,
) -> Result<Option<String>, String> {
    let sb = sb.map(str::to_string).unwrap_or_else(sb_root);
    let main = main_name();
    for (pane, cwd) in alive_cwd {
        if !same_path(cwd, &sb) {
            continue;
        }
        let data = read(root);
        if let Some(cur) = data.get(&main) {
            let cur_pane = str_of(cur.get("pane"));
            if cur_pane != *pane && alive_cwd.iter().any(|(p, _)| *p == cur_pane) {
                return Ok(Some(cur_pane));
            }
        }
        let mut data = read(root);
        data.remove(&main);
        write(&data, root)?;
        register(&Register {
            name: &main,
            backend,
            pane,
            cwd,
            role: "livre",
            slug: &main,
            root,
            sb_root: Some(&sb),
        })?;
        return Ok(Some(pane.clone()));
    }
    Ok(None)
}

pub fn pane_of_ref(
    reference: &str,
    alive: Option<&[String]>,
    root: Option<&Path>,
) -> Result<String, String> {
    Ok(match resolve(reference, alive, root)? {
        Some(e) => str_of(e.get("pane")),
        None => reference.to_string(),
    })
}

pub fn name_of_pane(pane: &str, root: Option<&Path>) -> Option<String> {
    read(root)
        .values()
        .find(|e| str_of(e.get("pane")) == pane)
        .and_then(|e| e.get("nome"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-pane-names-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn reg<'a>(name: &'a str, pane: &'a str, cwd: &'a str, root: &'a Path) -> Register<'a> {
        Register {
            name,
            backend: "wezterm",
            pane,
            cwd,
            role: "sp",
            slug: "x",
            root: Some(root),
            sb_root: Some("/sb"),
        }
    }

    #[test]
    fn names_and_collisions() {
        let none: [&str; 0] = [];
        assert_eq!(
            pane_name("sp", "Meu Slug_1", &none).unwrap(),
            "sp-meu-slug-1"
        );
        assert_eq!(pane_name("sp", "a", &["sp-a"]).unwrap(), "sp-a-2");
        assert_eq!(pane_name("sp", "a", &["sp-a", "sp-a-2"]).unwrap(), "sp-a-3");
        assert!(pane_name("zz", "a", &none).is_err());
        assert!(pane_name("sp", "---", &none).is_err());
        let long = "x".repeat(80);
        assert_eq!(
            pane_name("sp", &long, &none).unwrap().chars().count(),
            MAX_NAME
        );
        let base = pane_name("sp", &long, &none).unwrap();
        let second = pane_name("sp", &long, &[base]).unwrap();
        assert!(second.chars().count() <= MAX_NAME && second.ends_with("-2"));
    }

    #[test]
    fn register_resolve_remove() {
        let d = tmp("reg");
        let e = register(&reg("sp-a", "7", "/w", &d)).unwrap();
        assert_eq!(e["pane"], "7");
        assert_eq!(
            resolve("sp-a", None, Some(&d)).unwrap().unwrap()["cwd"],
            "/w"
        );
        assert!(register(&reg("sp-a", "8", "/w", &d))
            .unwrap_err()
            .contains("já pertence"));
        assert!(register(&reg("Bad Name", "9", "/w", &d))
            .unwrap_err()
            .contains("inválido"));
        let first = register(&reg("sp-a", "7", "/w", &d)).unwrap();
        assert_eq!(first["criado"], e["criado"]);
        assert_eq!(pane_of_ref("sp-a", None, Some(&d)).unwrap(), "7");
        assert_eq!(pane_of_ref("42", None, Some(&d)).unwrap(), "42");
        assert_eq!(name_of_pane("7", Some(&d)).as_deref(), Some("sp-a"));
        assert!(remove("sp-a", Some(&d)).unwrap());
        assert!(!remove("sp-a", Some(&d)).unwrap());
    }

    #[test]
    fn main_name_is_reserved() {
        let d = tmp("main");
        let main = main_name();
        assert!(register(&reg(&main, "1", "/outro", &d))
            .unwrap_err()
            .contains("reservado"));
        register(&reg(&main, "1", "/sb/", &d)).unwrap();
        assert!(register(&reg(&main, "2", "/SB", &d))
            .unwrap_err()
            .contains("só tem um painel"));
        assert!(remove(&main, Some(&d)).is_err());
    }

    #[test]
    fn prune_dead_panes_and_sorted_file() {
        let d = tmp("prune");
        register(&reg("sp-b", "2", "/w", &d)).unwrap();
        register(&reg("sp-a", "1", "/w", &d)).unwrap();
        let alive = vec!["1".to_string()];
        let l = list(Some(&alive), Some(&d)).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["nome"], "sp-a");
        let text = fs::read_to_string(d.join(FILE)).unwrap();
        assert!(!text.contains("sp-b"));
        assert!(text.starts_with("{\n  \"sp-a\": {\n    \"backend\""));
    }

    #[test]
    fn corrupt_file_is_empty() {
        let d = tmp("corrupt");
        fs::write(d.join(FILE), "{nope").unwrap();
        assert!(list(None, Some(&d)).unwrap().is_empty());
        fs::write(d.join(FILE), "[1]").unwrap();
        assert!(list(None, Some(&d)).unwrap().is_empty());
    }

    #[test]
    fn atomic_write_leaves_only_the_file() {
        let d = tmp("atomic");
        register(&reg("sp-a", "1", "/wt", &d)).unwrap();
        let files: Vec<String> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, vec![FILE.to_string()]);
        serde_json::from_str::<Value>(&fs::read_to_string(d.join(FILE)).unwrap()).unwrap();
    }

    #[test]
    fn dead_ref_does_not_resolve() {
        let d = tmp("deadref");
        register(&reg("sp-a", "7", "/wt", &d)).unwrap();
        let alive = vec!["8".to_string()];
        assert_eq!(pane_of_ref("sp-a", Some(&alive), Some(&d)).unwrap(), "sp-a");
    }

    #[test]
    fn reregister_same_pane_is_idempotent() {
        let d = tmp("idem");
        register(&reg("sp-a", "1", "/wt", &d)).unwrap();
        register(&reg("sp-a", "1", "/wt", &d)).unwrap();
        assert_eq!(list(None, Some(&d)).unwrap().len(), 1);
    }

    #[test]
    fn detect_main_registers_and_keeps_live_one() {
        let d = tmp("detect");
        let cwds = vec![
            ("3".to_string(), "/sb".to_string()),
            ("4".to_string(), "/x".to_string()),
        ];
        assert_eq!(
            detect_main("wezterm", &cwds, Some(&d), Some("/sb"))
                .unwrap()
                .as_deref(),
            Some("3")
        );
        let both = vec![
            ("3".to_string(), "/x".to_string()),
            ("5".to_string(), "/sb".to_string()),
        ];
        assert_eq!(
            detect_main("wezterm", &both, Some(&d), Some("/sb"))
                .unwrap()
                .as_deref(),
            Some("3")
        );
        let only = vec![("5".to_string(), "/sb".to_string())];
        assert_eq!(
            detect_main("wezterm", &only, Some(&d), Some("/sb"))
                .unwrap()
                .as_deref(),
            Some("5")
        );
        assert_eq!(
            detect_main(
                "wezterm",
                &[("9".to_string(), "/none".to_string())],
                Some(&d),
                Some("/sb")
            )
            .unwrap(),
            None
        );
    }
}
