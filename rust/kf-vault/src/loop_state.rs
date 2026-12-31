use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;

use crate::json::{self, Json};
use crate::loops;

pub(crate) const ATTEMPT_CEILING: i64 = 5;

pub(crate) type Filter<'a> = Option<Option<&'a str>>;

pub(crate) fn local_clock(epoch: i64) -> String {
    Command::new("date")
        .args(["-d", &format!("@{epoch}"), "+%H:%M"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn date_out(args: &[&str], tz: Option<&str>) -> Option<String> {
    let mut cmd = Command::new("date");
    if let Some(tz) = tz {
        cmd.env("TZ", tz);
    }
    let out = cmd.args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn offset_segundos(z: &str) -> i64 {
    let z = z.trim();
    let sinal = if z.starts_with('-') { -1 } else { 1 };
    let digitos: String = z.chars().skip(1).filter(|c| c.is_ascii_digit()).collect();
    if digitos.len() < 4 {
        return 0;
    }
    let h: i64 = digitos[..2].parse().unwrap_or(0);
    let m: i64 = digitos[2..4].parse().unwrap_or(0);
    sinal * (h * 3600 + m * 60)
}

/// Hora de parede local -> epoch. Hora inexistente (salto de primavera) segue o Python
/// (`fold=0`): interpreta com o offset anterior à transição, estimado 3 h antes da hora lida.
fn wall_to_epoch(spec: &str, tz: Option<&str>) -> Result<i64, String> {
    if let Some(e) = date_out(&["-d", spec, "+%s"], tz) {
        return e.parse().map_err(|_| "fim inválido".to_string());
    }
    let utc: i64 = date_out(&["-u", "-d", spec, "+%s"], tz)
        .and_then(|e| e.parse().ok())
        .ok_or("fim inválido")?;
    let off =
        date_out(&["-d", &format!("@{}", utc - 3 * 3600), "+%z"], tz).ok_or("fim inválido")?;
    Ok(utc - offset_segundos(&off))
}

fn state_path(skill: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    if !loops::nome_valido(skill) {
        return Err(format!("nome de loop inválido: '{skill}'"));
    }
    Ok(loops::base_dir(base).join(format!("{skill}.json")))
}

pub(crate) fn parse_end(text: &str, now: i64, tz: Option<&str>) -> Result<i64, String> {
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
        // Como no Python: o dia-alvo vem de `now` e a comparação é de hora de parede
        // (naive), não de epoch; `+1 dia` é calendário (meio-dia + 1 dia), não 86400 s.
        let parede = date_out(&["-d", &format!("@{now}"), "+%H %M"], tz).ok_or("fim inválido")?;
        let mut campos = parede.split_whitespace();
        let (nh, nm): (u32, u32) = (
            campos
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("fim inválido")?,
            campos
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("fim inválido")?,
        );
        let dia = date_out(&["-d", &format!("@{now}"), "+%F"], tz).ok_or("fim inválido")?;
        let dia = if (h, m) <= (nh, nm) {
            date_out(&["-d", &format!("{dia} 12:00:00 +1 day"), "+%F"], tz).ok_or("fim inválido")?
        } else {
            dia
        };
        return wall_to_epoch(&format!("{dia} {h:02}:{m:02}:00"), tz);
    }
    Err(format!("fim inválido: '{text}'"))
}

pub(crate) fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Str(s) => !s.is_empty(),
        Json::Int(n) => *n != 0,
        _ => true,
    }
}

pub(crate) fn set_state(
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

pub(crate) fn get_state(skill: &str, base: Option<&Path>, now: i64) -> Option<Json> {
    loops::get_state(skill, base, now)
}

pub(crate) fn env_owner() -> Vec<(&'static str, Json)> {
    let session = loops::session_id();
    let pid = kf_core::session::harness_pid();
    vec![
        ("sessao", session.map(Json::Str).unwrap_or(Json::Null)),
        ("pid", pid.map(Json::Int).unwrap_or(Json::Null)),
    ]
}

pub(crate) fn clear(skill: &str, base: Option<&Path>) -> Result<(), String> {
    let path = state_path(skill, base)?;
    let _ = fs::remove_file(path);
    Ok(())
}

pub(crate) fn active(base: Option<&Path>, now: i64, filter: Filter) -> Vec<Json> {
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

pub(crate) fn log(skill: &str, line: &str, base: Option<&Path>, now: i64) -> Result<(), String> {
    state_path(skill, base)?;
    let path = sub_dir("logs", base)?.join(format!("{skill}.log"));
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{} {line}\n", local_clock(now)));
    fs::write(path, text).map_err(|e| e.to_string())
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

pub(crate) fn attempt(skill: &str, key: &str, base: Option<&Path>) -> Result<i64, String> {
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

pub(crate) fn claim_ttl() -> i64 {
    std::env::var("KF_CLAIM_TTL")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(3600)
}

fn scratch_path(path: &Path) -> PathBuf {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

fn write_scratch(path: &Path, owner: &str, hb: i64) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let tmp = scratch_path(path);
    let mut f = fs::File::create(&tmp)?;
    f.write_all(format!("{owner}\n{hb}\n").as_bytes())?;
    f.sync_all()?;
    Ok(tmp)
}

fn create_lock_file(path: &Path, owner: &str, hb: i64) -> std::io::Result<()> {
    let tmp = write_scratch(path, owner, hb)?;
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    linked
}

fn read_lock(path: &Path) -> (String, Option<i64>) {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut lines = text.lines();
    let owner = lines.next().unwrap_or("").trim().to_string();
    let hb = lines
        .next()
        .and_then(|l| l.trim().parse::<i64>().ok())
        .filter(|h| *h > 0);
    (owner, hb)
}

fn write_heartbeat(path: &Path, owner: &str, now: i64) -> std::io::Result<()> {
    let tmp = write_scratch(path, owner, now)?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return Err(std::io::Error::other("heartbeat rename failed"));
    }
    Ok(())
}

fn owner_alive(owner: &str, hb: Option<i64>, base: Option<&Path>, now: i64, ttl: i64) -> bool {
    if get_state(owner, base, now).is_none() {
        return false;
    }
    match hb {
        Some(h) => now.saturating_sub(h) <= ttl,
        None => true,
    }
}

pub(crate) fn lock(skill: &str, repo: &str, base: Option<&Path>, now: i64) -> Result<bool, String> {
    lock_with(skill, repo, base, now, claim_ttl())
}

pub(crate) fn lock_with(
    skill: &str,
    repo: &str,
    base: Option<&Path>,
    now: i64,
    ttl: i64,
) -> Result<bool, String> {
    state_path(skill, base)?;
    let path = lock_path(repo, base)?;
    for _ in 0..3 {
        match create_lock_file(&path, skill, now) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
        let (owner, hb) = read_lock(&path);
        if owner == skill {
            return write_heartbeat(&path, skill, now)
                .map(|()| true)
                .map_err(|e| e.to_string());
        }
        if !owner.is_empty() && owner_alive(&owner, hb, base, now, ttl) {
            return Ok(false);
        }
        if !reap_stale(&path, skill, base, now, ttl) {
            return Ok(false);
        }
    }
    Ok(false)
}

pub(crate) fn heartbeat(
    skill: &str,
    repo: &str,
    base: Option<&Path>,
    now: i64,
) -> Result<bool, String> {
    let path = lock_path(repo, base)?;
    let (owner, _) = read_lock(&path);
    if owner == skill {
        write_heartbeat(&path, skill, now)
            .map(|()| true)
            .map_err(|e| e.to_string())
    } else {
        Ok(false)
    }
}

fn reap_stale(path: &Path, skill: &str, base: Option<&Path>, now: i64, ttl: i64) -> bool {
    let guard = path.with_extension("reap");
    if let Ok(age) = fs::metadata(&guard)
        .and_then(|m| m.modified())
        .and_then(|t| t.elapsed().map_err(std::io::Error::other))
    {
        if age.as_secs() > 5 {
            let _ = fs::remove_file(&guard);
        }
    }
    if create_lock_file(&guard, skill, now).is_err() {
        return false;
    }
    if path.exists() {
        let (owner, hb) = read_lock(path);
        if owner.is_empty() || (owner != skill && !owner_alive(&owner, hb, base, now, ttl)) {
            let _ = fs::remove_file(path);
        }
    }
    let _ = fs::remove_file(&guard);
    true
}

pub(crate) fn lock_owner(repo: &str, base: Option<&Path>) -> Option<String> {
    let path = lock_path(repo, base).ok()?;
    let (owner, _) = read_lock(&path);
    (!owner.is_empty()).then_some(owner)
}

pub(crate) fn unlock(skill: &str, repo: &str, base: Option<&Path>) -> Result<(), String> {
    let path = lock_path(repo, base)?;
    let (owner, _) = read_lock(&path);
    if owner == skill {
        let _ = fs::remove_file(path);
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

pub(crate) fn handoff_block(base: Option<&Path>, now: i64, filter: Filter) -> String {
    let filter: Filter = match filter {
        None => {
            let sid = loops::session_id();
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

pub(crate) fn resume_order(base: Option<&Path>, now: i64, sid: Option<&str>) -> String {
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
        "[loop] Loop ativo interrompido por /new: {}. Retoma-o já: `kf loop-state get <loop>` dá fim, permissões, última ação e alvos; segue o ciclo da skill a partir da ação seguinte, sem novo grill, sem AskUserQuestion, e re-arma `ScheduleWakeup` 60 s enquanto agora < fim. Ao terminar: `kf loop-state clear <loop>`.",
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-loopstate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn parse_end_forms() {
        assert_eq!(parse_end("1800000000", 5, None).unwrap(), 1_800_000_000);
        assert_eq!(parse_end("2h", 1000, None).unwrap(), 8200);
        assert_eq!(parse_end("30m", 1000, None).unwrap(), 2800);
        assert_eq!(parse_end("1.5h", 0, None).unwrap(), 5400);
        assert!(parse_end("lixo", 0, None).is_err());
        let t = parse_end("10:30", 0, None).unwrap();
        assert!(t > 0);
        assert_eq!(parse_end("10h30", 0, None).unwrap(), t);
        assert_eq!(
            parse_end("até às 10", 0, None).unwrap(),
            parse_end("10:00", 0, None).unwrap()
        );
    }

    #[test]
    fn parse_end_fuso_mudanca_de_dia_e_dst() {
        let ny = Some("America/New_York");
        // 2026-03-08 01:00 EST (spring forward às 02:00): 02:30 não existe nesse dia.
        // O Python (fold=0) dá 07:30 UTC; o Rust segue o mesmo via offset pré-transição.
        let primavera = 1_772_949_600;
        assert_eq!(parse_end("02:30", primavera, ny).unwrap(), 1_772_955_000);
        assert_eq!(parse_end("03:30", primavera, ny).unwrap(), 1_772_955_000);
        // 2026-11-01 00:30 EDT (fall back às 02:00): 01:30 é ambígua -> 1ª ocorrência (EDT).
        let outono = 1_793_507_400;
        assert_eq!(parse_end("01:30", outono, ny).unwrap(), 1_793_511_000);
        // Mudança de dia através do fall-back: amanhã 00:15 é EST (calendário, não 86400 s).
        assert_eq!(parse_end("00:15", outono, ny).unwrap(), 1_793_596_500);
        // Sensibilidade ao fuso: 10:00 de amanhã em UTC vs Tóquio (2026-12-11 12:00 UTC).
        let meio_dia_utc = 1_796_990_400;
        let utc = parse_end("10:00", meio_dia_utc, Some("UTC0")).unwrap();
        let toquio = parse_end("10:00", meio_dia_utc, Some("Asia/Tokyo")).unwrap();
        assert_eq!(utc, 1_797_069_600);
        assert_eq!(toquio, 1_797_037_200);
        assert_ne!(utc, toquio);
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
    fn corrompido_conta_como_inativo_e_clear_idempotente() {
        let d = temp("cor");
        set_state("ronda", 4_000_000_000, Some(&d), &[]).unwrap();
        fs::write(d.join("lixo.json"), "{lixo").unwrap();
        assert!(get_state("lixo", Some(&d), 1).is_none());
        assert_eq!(active(Some(&d), 1, None).len(), 1);
        clear("ronda", Some(&d)).unwrap();
        clear("ronda", Some(&d)).unwrap();
        assert!(active(Some(&d), 1, None).is_empty());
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
        assert_eq!(attempt("ronda", "k", Some(&d)).unwrap(), 6);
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
        let path = loops::base_dir(Some(&d)).join("logs").join("ronda.log");
        let text = fs::read_to_string(path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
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
            .starts_with("[loop] Loop ativo interrompido por /new: /ronda (até "));
        assert_eq!(resume_order(Some(&d), 1, Some("zz")), "");
    }
}

#[cfg(test)]
mod claim_tests {
    use super::*;

    #[test]
    fn exactly_one_of_many_threads_wins_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let live = 4_102_444_800;
        for name in ["w0", "w1", "w2", "w3", "w4", "w5", "w6", "w7"] {
            set_state(name, live, Some(dir.path()), &[]).unwrap();
        }
        let path = dir.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let p = path.clone();
                std::thread::spawn(move || {
                    lock(&format!("w{i}"), "sp-target", Some(&p), 1).unwrap()
                })
            })
            .collect();
        let wins = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(|w| *w)
            .count();
        assert_eq!(wins, 1);
        assert!(lock_owner("sp-target", Some(&path))
            .unwrap()
            .starts_with('w'));
    }

    #[test]
    fn exactly_one_thread_replaces_a_stale_lock() {
        for round in 0..30 {
            let dir = tempfile::tempdir().unwrap();
            set_state("old", 100, Some(dir.path()), &[]).unwrap();
            assert!(lock("old", "sp-r", Some(dir.path()), 1).unwrap());
            for name in ["w0", "w1", "w2", "w3", "w4", "w5"] {
                set_state(name, 4_102_444_800, Some(dir.path()), &[]).unwrap();
            }
            let path = dir.path().to_path_buf();
            let handles: Vec<_> = (0..6)
                .map(|i| {
                    let p = path.clone();
                    std::thread::spawn(move || {
                        lock(&format!("w{i}"), "sp-r", Some(&p), 200).unwrap()
                    })
                })
                .collect();
            let wins: Vec<usize> = handles
                .into_iter()
                .enumerate()
                .filter_map(|(i, h)| h.join().unwrap().then_some(i))
                .collect();
            assert_eq!(wins.len(), 1, "round {round}: {wins:?}");
            let owner = lock_owner("sp-r", Some(&path)).unwrap();
            assert_eq!(owner, format!("w{}", wins[0]));
        }
    }

    #[test]
    fn stale_owner_is_replaced_and_owner_can_reclaim() {
        let dir = tempfile::tempdir().unwrap();
        set_state("a", 100, Some(dir.path()), &[]).unwrap();
        assert!(lock("a", "sp-x", Some(dir.path()), 1).unwrap());
        assert!(lock("a", "sp-x", Some(dir.path()), 1).unwrap());
        assert!(!lock("b", "sp-x", Some(dir.path()), 1).unwrap());
        assert!(lock("b", "sp-x", Some(dir.path()), 200).unwrap());
        assert_eq!(lock_owner("sp-x", Some(dir.path())).as_deref(), Some("b"));
    }

    #[test]
    fn claim_expires_after_ttl_without_heartbeat() {
        let dir = tempfile::tempdir().unwrap();
        set_state("a", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        set_state("b", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        assert!(lock_with("a", "sp-t", Some(dir.path()), 1, 10).unwrap());
        assert!(!lock_with("b", "sp-t", Some(dir.path()), 5, 10).unwrap());
        assert!(lock_with("b", "sp-t", Some(dir.path()), 20, 10).unwrap());
        assert_eq!(lock_owner("sp-t", Some(dir.path())).as_deref(), Some("b"));
    }

    #[test]
    fn heartbeat_refresh_keeps_claim_alive() {
        let dir = tempfile::tempdir().unwrap();
        set_state("a", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        set_state("b", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        assert!(lock_with("a", "sp-h", Some(dir.path()), 1, 10).unwrap());
        assert!(heartbeat("a", "sp-h", Some(dir.path()), 8).unwrap());
        assert!(!lock_with("b", "sp-h", Some(dir.path()), 15, 10).unwrap());
        assert!(!heartbeat("b", "sp-h", Some(dir.path()), 15).unwrap());
    }

    #[test]
    fn reentrant_lock_refreshes_heartbeat() {
        let dir = tempfile::tempdir().unwrap();
        set_state("a", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        set_state("b", 4_102_444_800, Some(dir.path()), &[]).unwrap();
        assert!(lock_with("a", "sp-r", Some(dir.path()), 1, 10).unwrap());
        assert!(lock_with("a", "sp-r", Some(dir.path()), 8, 10).unwrap());
        assert!(!lock_with("b", "sp-r", Some(dir.path()), 15, 10).unwrap());
    }

    #[test]
    fn legacy_lock_without_heartbeat_follows_owner_state() {
        let dir = tempfile::tempdir().unwrap();
        set_state("a", 100, Some(dir.path()), &[]).unwrap();
        let path = lock_path("sp-l", Some(dir.path())).unwrap();
        fs::write(&path, b"a\n").unwrap();
        assert!(!lock_with("b", "sp-l", Some(dir.path()), 50, 10).unwrap());
        assert!(lock_with("b", "sp-l", Some(dir.path()), 200, 10).unwrap());
    }
}
