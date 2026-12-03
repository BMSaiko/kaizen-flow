#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;

use crate::json::{self, Json};
use crate::loops;

pub const ATTEMPT_CEILING: i64 = 5;

pub type Filter<'a> = Option<Option<&'a str>>;

pub fn local_clock(epoch: i64) -> String {
    Command::new("date")
        .args(["-d", &format!("@{epoch}"), "+%H:%M"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn local_epoch(spec: &str) -> Option<i64> {
    let out = Command::new("date")
        .args(["-d", spec, "+%s"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

fn state_path(skill: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    if !loops::nome_valido(skill) {
        return Err(format!("nome de loop inválido: '{skill}'"));
    }
    Ok(loops::base_dir(base).join(format!("{skill}.json")))
}

pub fn parse_end(text: &str, now: i64) -> Result<i64, String> {
    let original = text.to_lowercase();
    let mut t = text.trim().to_lowercase();
    let prefix = Regex::new(r"^at[eé]\s+[aà]s\s+").unwrap();
    t = prefix.replace(&t, "").to_string();
    if Regex::new(r"^\d{1,2}$").unwrap().is_match(&t)
        && (original.contains("até") || original.contains("ate"))
    {
        t = format!("{t}:00");
    }
    t = Regex::new(r"^(\d{1,2})h(\d{2})$")
        .unwrap()
        .replace(&t, "$1:$2")
        .to_string();
    if Regex::new(r"^\d{9,}$").unwrap().is_match(&t) {
        return t.parse::<i64>().map_err(|e| e.to_string());
    }
    if let Some(c) = Regex::new(r"^(\d+(?:\.\d+)?)\s*([hm])$")
        .unwrap()
        .captures(&t)
    {
        let amount: f64 = c[1]
            .parse()
            .map_err(|_| format!("fim inválido: '{text}'"))?;
        let mult = if &c[2] == "h" { 3600.0 } else { 60.0 };
        return Ok((now as f64 + amount * mult) as i64);
    }
    if let Some(c) = Regex::new(r"^(\d{1,2}):(\d{2})$").unwrap().captures(&t) {
        let (h, m): (u32, u32) = (c[1].parse().unwrap_or(99), c[2].parse().unwrap_or(99));
        if h > 23 {
            return Err("hour must be in 0..23".to_string());
        }
        if m > 59 {
            return Err("minute must be in 0..59".to_string());
        }
        let mut target = local_epoch(&format!("today {h:02}:{m:02}:00")).ok_or("fim inválido")?;
        if target <= now {
            target = local_epoch(&format!("tomorrow {h:02}:{m:02}:00")).ok_or("fim inválido")?;
        }
        return Ok(target);
    }
    Err(format!("fim inválido: '{text}'"))
}

fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Str(s) => !s.is_empty(),
        Json::Int(n) => *n != 0,
        _ => true,
    }
}

pub fn set_state(
    skill: &str,
    end: i64,
    base: Option<&Path>,
    fields: &[(&str, Json)],
) -> Result<Json, String> {
    let path = state_path(skill, base)?;
    let dir = path.parent().unwrap().to_path_buf();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut data = vec![
        ("skill".to_string(), Json::Str(skill.to_string())),
        ("fim".to_string(), Json::Int(end)),
    ];
    for (k, v) in fields {
        if truthy(v) {
            data.push((k.to_string(), v.clone()));
        }
    }
    let data = Json::Obj(data);
    let tmp = dir.join(format!(".{skill}.{}.tmp", std::process::id()));
    fs::write(&tmp, json::dumps(&data, false)).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(data)
}

pub fn get_state(skill: &str, base: Option<&Path>, now: i64) -> Option<Json> {
    loops::get_estado(skill, base, now)
}

pub fn env_owner() -> Vec<(&'static str, Json)> {
    let session = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty());
    let pid = std::env::var("CLAUDE_PID")
        .ok()
        .filter(|s| crate::cli::e_inteiro(s))
        .and_then(|s| s.parse::<i64>().ok());
    vec![
        ("sessao", session.map(Json::Str).unwrap_or(Json::Null)),
        ("pid", pid.map(Json::Int).unwrap_or(Json::Null)),
    ]
}

pub fn clear(skill: &str, base: Option<&Path>) -> Result<(), String> {
    let path = state_path(skill, base)?;
    let _ = fs::remove_file(path);
    Ok(())
}

pub fn active(base: Option<&Path>, now: i64, filter: Filter) -> Vec<Json> {
    let dir = loops::base_dir(base);
    let Ok(entries) = fs::read_dir(&dir) else {
        return vec![];
    };
    let mut stems: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
        .collect();
    stems.sort();
    let pids = loops::pids_ancestrais(None);
    let mut found = vec![];
    for stem in stems {
        if !loops::nome_valido(&stem) {
            continue;
        }
        if let Some(d) = get_state(&stem, base, now) {
            let keep = match filter {
                None => true,
                Some(sid) => loops::e_dono(&d, sid, Some(&pids)),
            };
            if keep {
                found.push(d);
            }
        }
    }
    found
}

fn sub_dir(name: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    let dir = loops::base_dir(base).join(name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn log(skill: &str, line: &str, base: Option<&Path>, now: i64) -> Result<(), String> {
    state_path(skill, base)?;
    let path = sub_dir("logs", base)?.join(format!("{skill}.log"));
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{} {line}\n", local_clock(now)));
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn read_log(skill: &str, base: Option<&Path>) -> Vec<String> {
    fs::read_to_string(
        loops::base_dir(base)
            .join("logs")
            .join(format!("{skill}.log")),
    )
    .map(|t| t.lines().map(String::from).collect())
    .unwrap_or_default()
}

fn read_attempts(path: &Path) -> Vec<(String, Json)> {
    match fs::read_to_string(path)
        .ok()
        .and_then(|t| json::parse(&t).ok())
    {
        Some(Json::Obj(pairs)) => pairs,
        _ => vec![],
    }
}

pub fn attempt(skill: &str, key: &str, base: Option<&Path>) -> Result<i64, String> {
    state_path(skill, base)?;
    let path = sub_dir("tentativas", base)?.join(format!("{skill}.json"));
    let mut data = read_attempts(&path);
    let current = data
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_i64())
        .unwrap_or(0)
        + 1;
    match data.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = Json::Int(current),
        None => data.push((key.to_string(), Json::Int(current))),
    }
    fs::write(path, json::dumps(&Json::Obj(data), false)).map_err(|e| e.to_string())?;
    Ok(current)
}

pub fn attempts_exhausted(skill: &str, key: &str, base: Option<&Path>) -> bool {
    let path = loops::base_dir(base)
        .join("tentativas")
        .join(format!("{skill}.json"));
    read_attempts(&path)
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_i64())
        .unwrap_or(0)
        > ATTEMPT_CEILING
}

fn lock_path(repo: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    let slug = Regex::new(r"[^a-z0-9-]")
        .unwrap()
        .replace_all(&repo.to_lowercase(), "-")
        .to_string();
    if !loops::nome_valido(&slug) {
        return Err(format!("repo inválido: '{repo}'"));
    }
    Ok(sub_dir("locks", base)?.join(format!("{slug}.lock")))
}

pub fn lock(skill: &str, repo: &str, base: Option<&Path>, now: i64) -> Result<bool, String> {
    state_path(skill, base)?;
    let path = lock_path(repo, base)?;
    let owner = fs::read_to_string(&path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if !owner.is_empty() && owner != skill && get_state(&owner, base, now).is_some() {
        return Ok(false);
    }
    fs::write(path, skill).map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn unlock(skill: &str, repo: &str, base: Option<&Path>) -> Result<(), String> {
    let path = lock_path(repo, base)?;
    if let Ok(owner) = fs::read_to_string(&path) {
        if owner.trim() == skill {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

fn text_of(v: Option<&Json>) -> String {
    match v {
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Int(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn handoff_block(base: Option<&Path>, now: i64, filter: Filter) -> String {
    let filter: Filter = match filter {
        None => {
            let sid = std::env::var("CLAUDE_CODE_SESSION_ID")
                .ok()
                .filter(|s| !s.is_empty());
            return handoff_block_for(base, now, sid.as_deref());
        }
        other => other,
    };
    handoff_block_for(base, now, filter.flatten())
}

fn handoff_block_for(base: Option<&Path>, now: i64, sid: Option<&str>) -> String {
    let states = active(base, now, Some(sid));
    if states.is_empty() {
        return String::new();
    }
    let mut lines = vec!["## Loops ativos".to_string()];
    for d in &states {
        let end = d.get("fim").and_then(Json::as_i64).unwrap_or(0);
        let mut parts = vec![format!(
            "/{} até {} (fim={})",
            text_of(d.get("skill")),
            local_clock(end),
            end
        )];
        for (label, key) in [
            ("permissões", "perm"),
            ("última ação", "acao"),
            ("alvos", "alvos"),
            ("ações", "acoes"),
        ] {
            if d.get(key).map(truthy).unwrap_or(false) {
                parts.push(format!("{label}: {}", text_of(d.get(key))));
            }
        }
        lines.push(format!("- {}", parts.join("; ")));
    }
    lines.push(
        "Retomar: `kf loop-state get <loop>`; reutilizar permissões, sem grill nem perguntas."
            .to_string(),
    );
    lines.join("\n")
}

pub fn resume_order(base: Option<&Path>, now: i64, sid: Option<&str>) -> String {
    let states = active(base, now, Some(sid));
    if states.is_empty() {
        return String::new();
    }
    let names: Vec<String> = states
        .iter()
        .map(|d| {
            format!(
                "/{} (até {})",
                text_of(d.get("skill")),
                local_clock(d.get("fim").and_then(Json::as_i64).unwrap_or(0))
            )
        })
        .collect();
    format!(
        "[loop] Loop ativo interrompido por /clear: {}. Retoma-o já: `kf loop-state get <loop>` dá fim, permissões, última ação e alvos; segue o ciclo da skill a partir da ação seguinte, sem novo grill, sem AskUserQuestion, e re-arma `ScheduleWakeup` 60 s enquanto agora < fim. Ao terminar: `kf loop-state clear <loop>`.",
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-loopstate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn parse_end_forms() {
        assert_eq!(parse_end("1800000000", 5).unwrap(), 1_800_000_000);
        assert_eq!(parse_end("2h", 1000).unwrap(), 8200);
        assert_eq!(parse_end("30m", 1000).unwrap(), 2800);
        assert_eq!(parse_end("1.5h", 0).unwrap(), 5400);
        assert!(parse_end("lixo", 0).is_err());
        let t = parse_end("10:30", 0).unwrap();
        assert!(t > 0);
        assert_eq!(parse_end("10h30", 0).unwrap(), t);
        assert_eq!(
            parse_end("até às 10", 0).unwrap(),
            parse_end("10:00", 0).unwrap()
        );
    }

    #[test]
    fn set_get_clear() {
        let d = temp("sgc");
        let s = set_state(
            "ronda",
            4_000_000_000,
            Some(&d),
            &[
                ("perm", Json::Str("x".into())),
                ("acao", Json::Null),
                ("pid", Json::Int(0)),
            ],
        )
        .unwrap();
        assert_eq!(
            json::dumps(&s, false),
            r#"{"skill": "ronda", "fim": 4000000000, "perm": "x"}"#
        );
        assert!(get_state("ronda", Some(&d), 1).is_some());
        assert!(get_state("ronda", Some(&d), 4_000_000_001).is_none());
        clear("ronda", Some(&d)).unwrap();
        assert!(get_state("ronda", Some(&d), 1).is_none());
        assert!(set_state("Bad Name", 1, Some(&d), &[]).is_err());
    }

    #[test]
    fn active_filters_by_owner() {
        let d = temp("act");
        set_state(
            "a",
            4_000_000_000,
            Some(&d),
            &[("sessao", Json::Str("s1".into()))],
        )
        .unwrap();
        set_state(
            "b",
            4_000_000_000,
            Some(&d),
            &[("sessao", Json::Str("s2".into()))],
        )
        .unwrap();
        assert_eq!(active(Some(&d), 1, None).len(), 2);
        let mine = active(Some(&d), 1, Some(Some("s1")));
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].get("skill").and_then(Json::as_str), Some("a"));
        assert!(active(Some(&d), 1, Some(None)).is_empty());
    }

    #[test]
    fn attempts_and_ceiling() {
        let d = temp("att");
        for n in 1..=5 {
            assert_eq!(attempt("ronda", "k", Some(&d)).unwrap(), n);
        }
        assert!(!attempts_exhausted("ronda", "k", Some(&d)));
        assert_eq!(attempt("ronda", "k", Some(&d)).unwrap(), 6);
        assert!(attempts_exhausted("ronda", "k", Some(&d)));
        assert!(!attempts_exhausted("ronda", "other", Some(&d)));
    }

    #[test]
    fn lock_exclusive_while_owner_active() {
        let d = temp("lock");
        set_state("a", 4_000_000_000, Some(&d), &[]).unwrap();
        assert!(lock("a", "Repo X", Some(&d), 1).unwrap());
        assert!(!lock("b", "Repo X", Some(&d), 1).unwrap());
        unlock("b", "Repo X", Some(&d)).unwrap();
        assert!(!lock("b", "Repo X", Some(&d), 1).unwrap());
        unlock("a", "Repo X", Some(&d)).unwrap();
        assert!(lock("b", "Repo X", Some(&d), 1).unwrap());
        assert!(lock_path("***", Some(&d)).is_err());
    }

    #[test]
    fn log_appends_lines() {
        let d = temp("log");
        log("ronda", "um", Some(&d), 0).unwrap();
        log("ronda", "dois", Some(&d), 0).unwrap();
        let lines = read_log("ronda", Some(&d));
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" um") && lines[1].ends_with(" dois"));
    }

    #[test]
    fn handoff_block_and_resume_order() {
        let d = temp("blk");
        assert_eq!(handoff_block(Some(&d), 1, Some(Some("s1"))), "");
        set_state(
            "ronda",
            4_000_000_000,
            Some(&d),
            &[
                ("sessao", Json::Str("s1".into())),
                ("perm", Json::Str("p".into())),
                ("alvos", Json::Str("sb".into())),
            ],
        )
        .unwrap();
        let block = handoff_block(Some(&d), 1, Some(Some("s1")));
        assert!(block.starts_with("## Loops ativos\n- /ronda até "));
        assert!(block.contains("(fim=4000000000); permissões: p; alvos: sb"));
        assert!(block.ends_with("sem grill nem perguntas."));
        assert!(resume_order(Some(&d), 1, Some("s1"))
            .starts_with("[loop] Loop ativo interrompido por /clear: /ronda (até "));
        assert_eq!(resume_order(Some(&d), 1, Some("zz")), "");
    }
}
