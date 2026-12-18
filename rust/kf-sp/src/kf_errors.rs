use crate::pytext::{splitlines, strip};
#[cfg(test)]
use chrono::{Duration, TimeZone};
use chrono::{Local, NaiveDateTime, Timelike};
use regex::Regex;
#[cfg(test)]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const LABELS: [&str; 4] = ["O quê", "Porquê", "Estado guardado", "Próximo"];
pub const EC_QUOTA: &str = "EC-016";
pub const EC_NETWORK: &str = "EC-014";
pub const EC_SESSION: &str = "EC-056";
pub const RESUME_MINUTES: i64 = 30;
#[cfg(test)]
const TAIL: usize = 40;
#[cfg(test)]
const DETAIL_MAX: usize = 160;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn ec_exact() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(&C, r"^EC-\d{3}\n?\z")
}

fn ec_any() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(&C, r"\bEC-\d{3}\b")
}

pub(crate) fn one_line(text: &str) -> String {
    strip(&splitlines(text).join(" ")).to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erro {
    pub ec: String,
    pub what: String,
    pub why: String,
    pub state: String,
    pub next: String,
}

impl Erro {
    pub fn new(ec: &str, what: &str, why: &str, state: &str, next: &str) -> Result<Erro, String> {
        if !ec_exact().is_match(ec) {
            return Err(format!("invalid EC code: {ec:?} (form EC-NNN)"));
        }
        for (name, value) in [
            ("what", what),
            ("why", why),
            ("state", state),
            ("next", next),
        ] {
            if one_line(value).is_empty() {
                return Err(format!("empty part in message {ec}: {name}"));
            }
        }
        Ok(Erro {
            ec: ec.to_string(),
            what: what.to_string(),
            why: why.to_string(),
            state: state.to_string(),
            next: next.to_string(),
        })
    }
}

pub fn format(erro: &Erro) -> String {
    format!(
        "{} O quê: {}\n  Porquê: {}\n  Estado guardado: {}\n  Próximo: {}",
        erro.ec,
        one_line(&erro.what),
        one_line(&erro.why),
        one_line(&erro.state),
        one_line(&erro.next)
    )
}

pub fn erro(ec: &str, what: &str, why: &str, state: &str, next: &str) -> Result<String, String> {
    Erro::new(ec, what, why, state, next).map(|e| format(&e))
}

pub fn read(text: &str) -> Option<Erro> {
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() != 4 {
        return None;
    }
    static C: OnceLock<Regex> = OnceLock::new();
    let head = re(&C, r"^(EC-\d{3}) O quê: (.*)$").captures(lines[0])?;
    let mut parts = vec![head[2].to_string()];
    for (line, label) in lines[1..].iter().zip(&LABELS[1..]) {
        let prefix = format!("  {label}: ");
        parts.push(line.strip_prefix(prefix.as_str())?.to_string());
    }
    Erro::new(&head[1], &parts[0], &parts[1], &parts[2], &parts[3]).ok()
}

pub(crate) fn ecs_in(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for m in ec_any().find_iter(text) {
        if !seen.iter().any(|s| s == m.as_str()) {
            seen.push(m.as_str().to_string());
        }
    }
    seen
}

#[cfg(test)]
pub(crate) fn catalog_path(env_catalog: Option<&str>, repo_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(env) = env_catalog.filter(|e| !e.is_empty()) {
        let p = PathBuf::from(env);
        if p.is_file() {
            return Some(p);
        }
    }
    let p = repo_root?.join("docs").join("catalogo.json");
    p.is_file().then_some(p)
}

#[cfg(test)]
pub(crate) fn catalog_ecs(path: Option<&Path>) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let Some(path) = path else { return out };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return out;
    };
    let Ok(data) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return out;
    };
    if let Some(list) = data.get("edge_cases").and_then(|v| v.as_array()) {
        for item in list {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                out.insert(id.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
fn quota_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        concat!(
            r"(?i)usage limit|\b(?:5-hour|weekly|session|daily|opus|sonnet)\s+limit reached",
            r"|limit reached[^\n]{0,40}\b(?:resets?|try again)|limit reached\|\d{9,11}|rate[ _-]?limit|too many requests|overloaded|insufficient_quota|quota exceeded",
            r"|exceeded your current quota|hit your (?:usage )?limit|\b(?:error|status|http|code)\b[^\n]{0,30}\b(?:429|529)\b"
        ),
    )
}

#[cfg(test)]
fn session_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        concat!(
            r"(?i)oauth token has expired|invalid api key|not logged in|please run /login|authentication_error",
            r"|token could not be refreshed|session (?:has )?expired|(?:sign|log) in again|codex login\b"
        ),
    )
}

#[cfg(test)]
fn network_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        concat!(
            r"(?i)ENOTFOUND|ECONNRESET|ECONNREFUSED|ETIMEDOUT|EAI_AGAIN|getaddrinfo|could not resolve host|network (?:error|is unreachable)",
            r"|connection (?:error|reset|refused|timed out)|request timed out|operation timed out|stream disconnected|fetch failed"
        ),
    )
}

#[cfg(test)]
fn epoch_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(&C, r"(?i)limit reached\|(\d{9,11})")
}

#[cfg(test)]
fn clock_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        r"(?i)(?:resets?|try again at)\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*([ap])?\.?m?\b",
    )
}

#[cfg(test)]
fn duration_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        r"(?i)try again in\s+((?:\d+\s*(?:days?|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b[\s,]*(?:and\s+)?)+)",
    )
}

#[cfg(test)]
fn unit_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    re(
        &C,
        r"(?i)(\d+)\s*(days?|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b",
    )
}

#[cfg(test)]
fn interval(interval_min: Option<i64>, env: Option<&str>) -> i64 {
    if let Some(v) = interval_min {
        return v;
    }
    match env {
        Some(raw) => match raw.trim().parse::<i64>() {
            Ok(v) => v.max(1),
            Err(_) => RESUME_MINUTES,
        },
        None => RESUME_MINUTES,
    }
}

pub fn iso(dt: NaiveDateTime) -> String {
    dt.with_nanosecond(0)
        .unwrap_or(dt)
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string()
}

pub(crate) fn now_local() -> NaiveDateTime {
    Local::now().naive_local()
}

#[cfg(test)]
pub(crate) fn default_resume(
    now: NaiveDateTime,
    interval_min: Option<i64>,
    env: Option<&str>,
) -> String {
    iso(now + Duration::minutes(interval(interval_min, env)))
}

#[cfg(test)]
fn time_epoch(text: &str) -> Option<NaiveDateTime> {
    let caps = epoch_re().captures(text)?;
    let secs: i64 = caps[1].parse().ok()?;
    Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|d| d.naive_local())
}

#[cfg(test)]
fn time_duration(text: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let caps = duration_re().captures(text)?;
    let mut total = Duration::zero();
    for unit in unit_re().captures_iter(&caps[1]) {
        let n: i64 = unit[1].parse().ok()?;
        let u = unit[2].to_lowercase();
        let kind = if u.starts_with("mi") || u == "m" {
            'm'
        } else {
            u.chars().next().unwrap()
        };
        total += match kind {
            'd' => Duration::days(n),
            'h' => Duration::hours(n),
            'm' => Duration::minutes(n),
            _ => Duration::seconds(n),
        };
    }
    (!total.is_zero()).then(|| now + total)
}

#[cfg(test)]
fn time_clock(text: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let caps = clock_re().captures(text)?;
    let mut h: u32 = caps[1].parse().ok()?;
    let mi: u32 = caps.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let ap = caps
        .get(3)
        .map(|m| m.as_str().to_lowercase())
        .unwrap_or_default();
    if ap == "p" && h < 12 {
        h += 12;
    } else if ap == "a" && h == 12 {
        h = 0;
    }
    if h < 24 && mi < 60 && (!ap.is_empty() || caps.get(2).is_some()) {
        let target = now.date().and_hms_opt(h, mi, 0)?;
        return Some(if target > now {
            target
        } else {
            target + Duration::days(1)
        });
    }
    None
}

#[cfg(test)]
fn time_in_text(text: &str, now: NaiveDateTime) -> Option<NaiveDateTime> {
    time_epoch(text)
        .or_else(|| time_duration(text, now))
        .or_else(|| time_clock(text, now))
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(test)]
pub(crate) struct Failure {
    pub ec: &'static str,
    pub reason: String,
    pub resume_at: Option<String>,
}

#[cfg(test)]
pub(crate) fn classify_failure(
    text: &str,
    now: NaiveDateTime,
    interval_min: Option<i64>,
    env_interval: Option<&str>,
) -> Option<Failure> {
    let all: Vec<&str> = splitlines(text)
        .into_iter()
        .filter(|l| !strip(l).is_empty())
        .collect();
    let lines: Vec<&str> = all[all.len().saturating_sub(TAIL)..].to_vec();
    let tail = lines.join("\n");
    if tail.is_empty() {
        return None;
    }
    let kinds: [(&'static str, &Regex, &str); 3] = [
        (EC_QUOTA, quota_re(), "quota/limite de uso do modelo"),
        (EC_SESSION, session_re(), "sessão/login do modelo expirado"),
        (EC_NETWORK, network_re(), "rede indisponível"),
    ];
    for (ec, pattern, reason) in kinds {
        let Some(m) = pattern.find(&tail) else {
            continue;
        };
        let line = lines
            .iter()
            .find(|l| pattern.is_match(l))
            .copied()
            .unwrap_or(m.as_str());
        let detail: String = one_line(line).chars().take(DETAIL_MAX).collect();
        if ec == EC_SESSION {
            return Some(Failure {
                ec,
                reason: format!("{reason}: {detail}"),
                resume_at: None,
            });
        }
        let target = if ec == EC_QUOTA {
            time_in_text(&tail, now)
        } else {
            None
        };
        let resume_at = match target {
            Some(t) => iso(t),
            None => default_resume(now, interval_min, env_interval),
        };
        return Some(Failure {
            ec,
            reason: format!("{reason}: {detail}"),
            resume_at: Some(resume_at),
        });
    }
    None
}

pub(crate) fn parse_iso(raw: &str) -> Option<NaiveDateTime> {
    let raw = strip(raw);
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(d) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Some(d);
        }
    }
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
}

pub(crate) fn already_passed(resume_at: Option<&str>, now: NaiveDateTime) -> bool {
    match resume_at.filter(|r| !r.is_empty()) {
        None => true,
        Some(raw) => parse_iso(raw).is_none_or(|d| d <= now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-11-18T10:00:00", "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn cls(text: &str) -> Option<Failure> {
        classify_failure(text, now(), None, None)
    }

    #[test]
    fn format_has_four_parts() {
        let text = erro("EC-016", "limite", "recusou", "intacto", "kaizen resume x").unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "EC-016 O quê: limite");
        assert_eq!(lines[1], "  Porquê: recusou");
        assert_eq!(lines[2], "  Estado guardado: intacto");
        assert_eq!(lines[3], "  Próximo: kaizen resume x");
    }

    #[test]
    fn bad_ec_and_empty_parts_rejected() {
        for ec in ["", "EC-1", "ec-009", "EC-0100", "UC-001"] {
            assert!(Erro::new(ec, "a", "b", "c", "d").is_err(), "{ec}");
        }
        for i in 0..4 {
            for empty in ["", "   "] {
                let mut p = ["a", "b", "c", "d"];
                p[i] = empty;
                assert!(Erro::new("EC-009", p[0], p[1], p[2], p[3]).is_err());
            }
        }
    }

    #[test]
    fn multiline_parts_collapse() {
        let text = erro("EC-009", "linha1\nlinha2", "x\r\ny", "z", "w").unwrap();
        assert_eq!(text.lines().count(), 4);
        assert!(text.contains("linha1 linha2") && text.contains("x y"));
    }

    #[test]
    fn read_round_trips() {
        let text = erro(
            "EC-041",
            "ramo «agent/ação»",
            "çãõéà",
            "nada",
            "git checkout x",
        )
        .unwrap();
        let back = read(&text).unwrap();
        assert_eq!(back.ec, "EC-041");
        assert_eq!(back.why, "çãõéà");
        assert!(read("erro: coisa").is_none());
    }

    #[test]
    fn ecs_in_text() {
        assert_eq!(
            ecs_in("a EC-016 e EC-040; UC-001 não; EC-1 não; EC-016"),
            vec!["EC-016", "EC-040"]
        );
    }

    #[test]
    fn quota_with_clock() {
        let f = cls("Claude usage limit reached. Your limit will reset at 3pm (Europe/Lisbon).")
            .unwrap();
        assert_eq!(f.ec, "EC-016");
        assert!(f.reason.contains("quota"));
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T15:00:00"));
        let f = cls("5-hour limit reached ∙ resets 3:30pm\n/upgrade to increase your usage limit.")
            .unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T15:30:00"));
        let f = cls("limit reached · resets 9am").unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-19T09:00:00"));
    }

    #[test]
    fn quota_with_epoch() {
        let ts = Local
            .with_ymd_and_hms(2026, 11, 18, 14, 0, 0)
            .single()
            .unwrap()
            .timestamp();
        let f = cls(&format!("Claude AI usage limit reached|{ts}")).unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T14:00:00"));
    }

    #[test]
    fn quota_with_duration_and_default() {
        let f =
            cls("You've hit your usage limit. Upgrade or try again in 2 hours 5 minutes.").unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T12:05:00"));
        let f = cls("You've hit your usage limit. Try again at 4:04 PM.").unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T16:04:00"));
        let f = classify_failure("API Error: 429 rate_limit_error", now(), Some(20), None).unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T10:20:00"));
        let f = classify_failure("Too Many Requests", now(), None, Some("5")).unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T10:05:00"));
        let f = classify_failure("Too Many Requests", now(), None, Some("zz")).unwrap();
        assert_eq!(f.resume_at.as_deref(), Some("2026-11-18T10:30:00"));
    }

    #[test]
    fn network_and_session() {
        for t in [
            "Error: read ECONNRESET",
            "Request timed out.",
            "Could not resolve host: github.com",
        ] {
            let f = cls(t).unwrap();
            assert_eq!(f.ec, "EC-014");
            assert!(f.resume_at.is_some());
        }
        let f = cls("Invalid API key · Please run /login").unwrap();
        assert_eq!(f.ec, "EC-056");
        assert!(f.resume_at.is_none());
    }

    #[test]
    fn generic_and_context_limit_are_none() {
        assert!(cls("").is_none());
        assert!(cls("traceback: boom").is_none());
        assert!(cls("Context limit reached").is_none());
        assert!(cls("max turns limit reached").is_none());
    }

    #[test]
    fn only_tail_counts() {
        let mut text = String::from("usage limit reached\n");
        for i in 0..50 {
            text.push_str(&format!("line {i}\n"));
        }
        assert!(cls(&text).is_none());
    }

    #[test]
    fn already_passed_cases() {
        assert!(already_passed(None, now()));
        assert!(already_passed(Some("garbage"), now()));
        assert!(already_passed(Some("2026-11-18T10:00:00"), now()));
        assert!(!already_passed(Some("2026-11-18T10:00:01"), now()));
    }

    #[test]
    fn fixtures_iguais_ao_esperado() {
        use serde_json::{json, Value};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../core/scripts/fixtures/bibliotecas/erros");
        let mut vistas = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let caso = e.unwrap().path();
            if !caso.is_dir() {
                continue;
            }
            let ent: Value =
                serde_json::from_slice(&std::fs::read(caso.join("entrada.json")).unwrap()).unwrap();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(caso.join("esperado.json")).unwrap())
                    .unwrap();
            let agora =
                NaiveDateTime::parse_from_str(ent["agora"].as_str().unwrap(), "%Y-%m-%dT%H:%M:%S")
                    .unwrap();
            let intervalo = ent.get("intervalo_min").and_then(|v| v.as_i64());
            let retoma = ent.get("retoma_em").and_then(|v| v.as_str());
            let texto = ent["texto"].as_str().unwrap();
            let ler = read(texto).map(|e| {
                json!({"ec": e.ec, "oque": e.what, "porque": e.why, "estado": e.state, "proximo": e.next})
            });
            let cls = classify_failure(texto, agora, intervalo, None)
                .map(|f| json!({"ec": f.ec, "motivo": f.reason, "retoma_em": f.resume_at}));
            let obtido = json!({"v": 1,
                "ler": ler,
                "ecs_em": ecs_in(texto),
                "classificar_falha": cls,
                "ja_passou": already_passed(retoma, agora)});
            assert_eq!(obtido, esperado, "caso {}", caso.display());
            vistas += 1;
        }
        assert!(vistas >= 10, "só {vistas} fixtures vistas");
    }

    #[test]
    fn catalog_reads_ids() {
        let dir = std::env::temp_dir().join(format!("kf-erros-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("catalogo.json");
        std::fs::write(
            &file,
            r#"{"edge_cases":[{"id":"EC-001"},{"id":"EC-002"},"x",{"nome":"y"}]}"#,
        )
        .unwrap();
        let ids = catalog_ecs(Some(&file));
        assert_eq!(
            ids.into_iter().collect::<Vec<_>>(),
            vec!["EC-001", "EC-002"]
        );
        assert!(catalog_ecs(Some(&dir.join("nope.json"))).is_empty());
        assert_eq!(catalog_path(Some(file.to_str().unwrap()), None), Some(file));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ecs_do_codigo_estao_no_catalogo() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let catalogo = dir.join("../../docs/catalogo.json");
        if !catalogo.is_file() {
            return;
        }
        let ids = catalog_ecs(Some(&catalogo));
        for src in ["src/kf_errors.rs", "src/kf_errlog.rs"] {
            let texto = std::fs::read_to_string(dir.join(src)).unwrap();
            for ec in ecs_in(&texto) {
                assert!(
                    ids.contains(&ec),
                    "{src} usa {ec} fora de docs/catalogo.json"
                );
            }
        }
    }
}
