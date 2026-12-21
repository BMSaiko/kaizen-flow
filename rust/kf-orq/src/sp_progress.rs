use crate::sp_move::{current_agent, sync_program_ready};
use kf_core::pytext::splitlines_keep;
use kf_sp::chaining::civil_de_dias;
use kf_sp::frontmatter;
use kf_sp::pytext::repr_laxo;
use kf_sp::sp_list::Sp;
use kf_sp::sp_report::common_dir;
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_BODY_LINES: usize = 60;

type Res<T> = Result<T, String>;

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed regex is valid")
}

fn agora() -> i64 {
    if let Some(n) = std::env::var("KF_NOW")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
    {
        return n;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn iso_z(epoch: i64) -> String {
    let (y, m, d) = civil_de_dias(epoch.div_euclid(86_400));
    let s = epoch.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

pub fn today() -> String {
    let (y, m, d) = civil_de_dias(agora().max(0).div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn worktree_agent(cwd: &Path) -> Option<String> {
    current_agent(cwd)
}

pub fn agent_claims(cwd: &Path, agent: Option<&str>) -> Option<HashSet<String>> {
    let agent = match agent {
        Some(a) => a.to_string(),
        None => worktree_agent(cwd)?,
    };
    let mut out = HashSet::new();
    let Some(dir) = common_dir(cwd).map(|d| d.join("sb-claims")) else {
        return Some(out);
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Some(out);
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "lock") {
            if let Ok(owner) = std::fs::read_to_string(&path) {
                if owner.trim() == agent {
                    out.insert(
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
    }
    Some(out)
}

fn of_agent<'a>(sps: &'a [Sp], agent: Option<&str>) -> Vec<&'a Sp> {
    let Some(agent) = agent else {
        return Vec::new();
    };
    sps.iter()
        .filter(|sp| (sp.status == "Doing" || sp.status == "TODO") && sp.slug.starts_with(agent))
        .collect()
}

fn unique(cands: &[&Sp], what: &str) -> Res<PathBuf> {
    if cands.len() > 1 {
        let list: Vec<String> = cands
            .iter()
            .map(|sp| format!("  {} ({})", sp.slug, sp.project))
            .collect();
        return Err(format!(
            "vários SPs {what}, indicar o slug:\n{}",
            list.join("\n")
        ));
    }
    Ok(std::fs::canonicalize(&cands[0].path).unwrap_or_else(|_| cands[0].path.clone()))
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn resolve(
    _root: &Path,
    slug: Option<&str>,
    mine: Option<&HashSet<String>>,
    agent: Option<&str>,
) -> Res<PathBuf> {
    let sps = kf_sp::sp_resolve::central_sps();
    if let Some(slug) = slug {
        let kids: Vec<&Sp> = sps.iter().filter(|sp| sp.parent == slug).collect();
        if !kids.is_empty() && !sps.iter().any(|sp| sp.slug == slug && sp.status == "Doing") {
            let mut doing: Vec<&Sp> = kids
                .iter()
                .copied()
                .filter(|sp| sp.status == "Doing")
                .collect();
            if doing.is_empty() {
                let owned: Vec<Sp> = kids.iter().map(|sp| (*sp).clone()).collect();
                doing = of_agent(&owned, agent)
                    .into_iter()
                    .filter_map(|o| kids.iter().copied().find(|k| k.slug == o.slug))
                    .collect();
            }
            if doing.is_empty() {
                return Err(format!("programa '{slug}': nenhum filho em Doing"));
            }
            if doing.len() > 1 {
                let list: Vec<String> = doing.iter().map(|sp| format!("  {}", sp.slug)).collect();
                return Err(format!(
                    "vários filhos em Doing, indicar o slug:\n{}",
                    list.join("\n")
                ));
            }
            return Ok(canon(&doing[0].path));
        }
        let matches: Vec<&Sp> = sps.iter().filter(|sp| sp.slug == slug).collect();
        if matches.is_empty() {
            return Err(format!(
                "SP '{slug}' não encontrado{}",
                kf_sp::sp_resolve::MIGRATE_HINT
            ));
        }
        let doing: Vec<&Sp> = matches
            .iter()
            .copied()
            .filter(|sp| sp.status == "Doing" || sp.status == "TODO")
            .collect();
        if doing.is_empty() {
            return Err(format!(
                "SP '{slug}' não está em TODO nem Doing (está em {})",
                matches[0].status
            ));
        }
        if doing.len() > 1 {
            let list: Vec<String> = doing
                .iter()
                .map(|sp| format!("{} ({})", sp.slug, sp.project))
                .collect();
            return Err(format!("slug em vários projetos: {}", list.join(", ")));
        }
        return Ok(canon(&doing[0].path));
    }
    let doing: Vec<&Sp> = sps
        .iter()
        .filter(|sp| sp.status == "Doing" && mine.is_none_or(|m| m.contains(&sp.slug)))
        .collect();
    if !doing.is_empty() {
        return unique(&doing, "em Doing");
    }
    let own = of_agent(&sps, agent);
    if !own.is_empty() {
        let narrowed: Vec<&Sp> = own
            .iter()
            .copied()
            .filter(|sp| sp.status == "Doing")
            .collect();
        let pick = if narrowed.is_empty() { own } else { narrowed };
        return unique(&pick, &format!("da worktree '{}'", agent.unwrap_or("")));
    }
    let tail = match (agent, mine) {
        (Some(a), _) => format!(" reclamado por este agente nem com slug '{a}*'"),
        (None, Some(_)) => " reclamado por este agente".to_string(),
        _ => String::new(),
    };
    Err(format!("nenhum SP em Doing{tail}"))
}

pub fn check_delta(body: &str) -> Res<()> {
    let mut lines: Vec<&str> = body.lines().collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.len() > MAX_BODY_LINES {
        return Err(format!("handoff com {} linhas (máx {MAX_BODY_LINES}): só o delta (próximo passo, ficheiros, decisões novas)", lines.len()));
    }
    let section = rx(
        r"(?i)^#{1,6}\s*(?:\d+\.\s*)?(role|context|objective|success criteria|constraints|seams|steps|done-when)",
    );
    if let Some(dup) = lines.iter().find(|l| section.is_match(l)) {
        return Err(format!(
            "handoff repete uma secção do SP ({}): apontar para o SP em vez de copiar",
            repr_laxo(dup.trim())
        ));
    }
    Ok(())
}

pub const REQUIRED_FIELDS: [&str; 3] = ["Fase", "Próximo passo", "Jobs em fundo"];

pub fn check_resume_fields(body: &str) -> Res<()> {
    let lines: Vec<String> = body.lines().map(str::to_string).collect();
    let missing: Vec<&str> = REQUIRED_FIELDS
        .iter()
        .copied()
        .filter(|f| kf_sp::sp_state::progress_field(&lines, f).is_none())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "progresso sem {}: a sessão nova precisa de linhas `Fase: <nome>`, `Próximo passo: <comando ou ação exata>` e `Jobs em fundo: <nenhum | pid e log>`",
        missing.join(" nem ")
    ))
}

pub fn verify_warning(body: &str) -> Option<String> {
    let lines: Vec<String> = body.lines().map(str::to_string).collect();
    let jobs = kf_sp::sp_state::progress_field(&lines, "Jobs em fundo")?;
    let low = jobs.trim().to_lowercase();
    let none = ["nenhum", "nenhuns", "none", "-", "n/a", "0"];
    if none
        .iter()
        .any(|n| low == *n || low.starts_with(&format!("{n} ")))
    {
        return None;
    }
    if body.lines().any(|l| l.starts_with("## Verify")) {
        return None;
    }
    Some("jobs em fundo declarados sem bloco `## Verify` (- job: pid=... log=...): morrem com o /new".into())
}

fn split_keep(raw: &str) -> Vec<String> {
    splitlines_keep(raw).into_iter().map(String::from).collect()
}

pub fn write(path: &Path, progress: &str, today_override: Option<&str>) -> Res<()> {
    check_delta(progress)?;
    let raw = String::from_utf8(std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = split_keep(&raw);
    if lines.is_empty() || lines[0].trim() != "---" {
        return Err("SP sem frontmatter".into());
    }
    let end = (1..lines.len())
        .find(|&i| lines[i].trim() == "---")
        .ok_or("frontmatter sem fecho")?;
    let stamp = iso_z(agora());
    let updated = rx(r"^updated:.*$");
    let slot = (1..end).find(|&i| updated.is_match(lines[i].trim_end_matches(['\r', '\n'])));
    match slot {
        Some(i) => lines[i] = format!("updated: {stamp}{eol}"),
        None => return Err("frontmatter sem updated".into()),
    }
    let day = today_override.map(String::from).unwrap_or_else(today);
    let heading = format!("## Progresso (sessão {day})");
    let body = progress
        .replace("\r\n", "\n")
        .trim_matches('\n')
        .replace('\n', eol);
    let section = vec![
        format!("{heading}{eol}"),
        eol.to_string(),
        format!("{body}{eol}"),
    ];
    let is_progress = |l: &str| {
        l.trim_end_matches(['\r', '\n'])
            .starts_with("## Progresso (sessão ")
    };
    let mut insert_at: Option<usize> = None;
    let mut i = end + 1;
    while i < lines.len() {
        if is_progress(&lines[i]) {
            let stop = (i + 1..lines.len())
                .find(|&k| lines[k].starts_with("## "))
                .unwrap_or(lines.len());
            lines.drain(i..stop);
            if insert_at.is_none() {
                insert_at = Some(i);
            }
        } else {
            i += 1;
        }
    }
    match insert_at {
        None => {
            if let Some(last) = lines.last_mut() {
                if !last.ends_with('\n') {
                    last.push_str(eol);
                }
            }
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(eol.to_string());
            }
            lines.extend(section);
        }
        Some(at) => {
            let mut repl = section;
            if at < lines.len() {
                repl.push(eol.to_string());
            }
            lines.splice(at..at, repl);
        }
    }
    std::fs::write(path, lines.concat()).map_err(|e| e.to_string())
}

pub fn sync_program(child_path: &Path) -> Res<Option<String>> {
    Ok(sync_program_ready(child_path)?.map(|(_, line)| line))
}

pub fn require_doing(path: &Path) -> Res<()> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let status = frontmatter::parse(&text)
        .map(|f| f.texto("status").to_string())
        .unwrap_or_default();
    if !matches!(status.to_lowercase().as_str(), "doing" | "todo") {
        let shown = if status.is_empty() {
            "estado desconhecido"
        } else {
            status.as_str()
        };
        return Err(format!(
            "modo automático só com SP em TODO ou Doing (este está em {shown})"
        ));
    }
    Ok(())
}

fn section_body(text: &str, title: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            inside = head
                .trim()
                .to_lowercase()
                .starts_with(&title.to_lowercase());
            continue;
        }
        if inside {
            parts.push(line);
        }
    }
    parts.join("\n")
}

pub fn current_phase(text: &str, extra: &str) -> Option<String> {
    let re = rx(r"(?im)^\s*(?:[-*]\s*)?fase\s*:\s*([\w-]+)");
    for source in [extra.to_string(), section_body(text, "Progresso")] {
        if let Some(last) = re.captures_iter(&source).last() {
            return Some(last[1].to_lowercase());
        }
    }
    None
}

pub(crate) fn has_reflect(text: &str, phase: &str) -> bool {
    let re = rx(&format!(
        r"(?im)^\s*(?:[-*]\s*)?reflect\s+{}\s*:\s*\S",
        regex::escape(phase)
    ));
    re.is_match(&section_body(text, "Reflect"))
}

pub fn require_reflect(path: &Path, phase: Option<&str>, extra: &str) -> Res<Option<String>> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let phase = phase
        .map(str::to_lowercase)
        .filter(|p| !p.is_empty())
        .or_else(|| current_phase(&text, extra));
    if let Some(p) = &phase {
        if !has_reflect(&text, p) {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            return Err(format!(
                "falta Reflect da fase {p}: correr /reflect fase {stem}"
            ));
        }
    }
    Ok(phase)
}

pub fn record_reflect_exception(
    path: &Path,
    reason: &str,
    today_override: Option<&str>,
) -> Res<()> {
    let day = today_override.map(String::from).unwrap_or_else(today);
    let heading = format!("## Progresso (sessão {day})");
    let line = format!("- exceção: handoff sem Reflect de fase ({reason}).");
    let text = String::from_utf8(std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(eol).map(String::from).collect();
    if let Some(start) = lines.iter().position(|l| *l == heading) {
        let mut end = (start + 1..lines.len())
            .find(|&k| lines[k].starts_with("## "))
            .unwrap_or(lines.len());
        while end > start + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        lines.insert(end, line);
        std::fs::write(path, lines.join(eol)).map_err(|e| e.to_string())
    } else {
        write(path, &line, today_override)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = "---\nstatus: Doing\nupdated: 2020-01-01T00:00:00Z\nslug: x\n---\n# SP\n\n## Outra\n\ntexto\n";

    fn tmp(name: &str) -> PathBuf {
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = kf_test::scratch(&format!("kf-progresso-{name}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn verify_warning_only_for_live_jobs_without_block() {
        assert!(verify_warning("Jobs em fundo: nenhum").is_none());
        assert!(verify_warning("Jobs em fundo: cargo test pid 9").is_some());
        assert!(verify_warning("Jobs em fundo: pid 9\n## Verify\n- job: pid=9 log=x").is_none());
        assert!(verify_warning("Fase: x").is_none());
    }

    #[test]
    fn resume_fields_accept_plain_and_bold_and_bullets() {
        check_resume_fields("Fase: da\nPróximo passo: kf x\nJobs em fundo: nenhum").unwrap();
        check_resume_fields(
            "- **Fase**: da\n- **Próximo passo**: kf x\n- **Jobs em fundo**: nenhum",
        )
        .unwrap();
        check_resume_fields("**Fase:** da\n**Próximo passo:** kf x\n**Jobs em fundo:** pid 1")
            .unwrap();
    }

    #[test]
    fn resume_fields_reject_missing_or_empty() {
        let e = check_resume_fields("Estado: ok\nPróximo passo: kf x\nJobs em fundo: nenhum")
            .unwrap_err();
        assert!(e.contains("Fase") && !e.contains("nem"));
        let e =
            check_resume_fields("Fase: da\nPróximo passo:   \nJobs em fundo: nenhum").unwrap_err();
        assert!(e.contains("Próximo passo"));
        let e = check_resume_fields("Fase: da\nPróximo passo: kf x").unwrap_err();
        assert!(e.contains("Jobs em fundo"));
        assert!(e.contains("Próximo passo"));
        assert!(check_resume_fields("fez A").is_err());
    }

    #[test]
    fn progresso_check_delta_accepts_short() {
        check_delta("próximo passo: X\n\n\n").unwrap();
    }

    #[test]
    fn progresso_check_delta_rejects_long() {
        let body = vec!["l"; MAX_BODY_LINES + 1].join("\n");
        assert!(check_delta(&body).unwrap_err().contains("linhas"));
    }

    #[test]
    fn progresso_check_delta_rejects_copied_section() {
        assert!(check_delta("nota\n## 3. Objective\nx")
            .unwrap_err()
            .contains("repete"));
    }

    #[test]
    fn progresso_write_appends_section_and_updates_stamp() {
        let p = tmp("append").join("x.md");
        std::fs::write(&p, SP).unwrap();
        write(&p, "fez A", Some("2026-10-31")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("## Progresso (sessão 2026-10-31)\n\nfez A\n"));
        assert!(!t.contains("updated: 2020-01-01"));
    }

    #[test]
    fn progresso_write_replaces_previous_handoff_same_day() {
        let p = tmp("replace").join("x.md");
        std::fs::write(&p, SP).unwrap();
        write(&p, "primeiro", Some("2026-10-31")).unwrap();
        write(&p, "segundo", Some("2026-10-31")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t.matches("## Progresso (sessão").count(), 1);
        assert!(t.contains("segundo") && !t.contains("primeiro") && !t.contains("Ronda"));
    }

    #[test]
    fn progresso_write_replaces_previous_handoff_other_day_in_place() {
        let p = tmp("otherday").join("x.md");
        let sp = format!("{SP}\n## Progresso (sessão 2026-10-30)\n\nvelho\n\n## Reflect\n\nr\n");
        std::fs::write(&p, sp).unwrap();
        write(&p, "novo", Some("2026-10-31")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(!t.contains("velho") && !t.contains("2026-10-30"));
        assert!(t.contains("## Progresso (sessão 2026-10-31)\n\nnovo\n\n## Reflect\n\nr\n"));
        assert!(t.contains("## Outra\n\ntexto\n"));
    }

    #[test]
    fn progresso_write_keeps_crlf() {
        let p = tmp("crlf").join("x.md");
        std::fs::write(&p, SP.replace('\n', "\r\n")).unwrap();
        write(&p, "a\nb", Some("2026-10-31")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("\r\n") && !t.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn progresso_ec_037_accented_title_and_path_written_as_utf8() {
        let dir = tmp("utf8").join("histórias ação").join("çãé");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("coração-é.md");
        let title = "# Super Prompt - Configuração de ação: «Ñandú» já é ótimo";
        let original = format!(
            "---\r\nstatus: Doing\r\nupdated: 2020-01-01T00:00:00Z\r\nslug: coração-é\r\ntítulo: Ação\r\n---\r\n{title}\r\n\r\n## Notas\r\n\r\nçãõ\r\n"
        );
        std::fs::write(&p, original.as_bytes()).unwrap();
        write(&p, "passo «ação» feito: ç ã é", Some("2026-11-19")).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains(title) && text.contains("çãõ\r\n"));
        assert!(text.contains("passo «ação» feito: ç ã é\r\n"));
        assert!(!text.contains('\u{fffd}'));
        assert!(!text.contains("\r\r\n"));
        assert_eq!(text.matches("\r\n").count(), text.matches('\n').count());
    }

    #[test]
    fn progresso_write_rejects_missing_frontmatter_or_updated() {
        let p = tmp("nofm").join("x.md");
        std::fs::write(&p, "# sem fm\n").unwrap();
        assert!(write(&p, "x", None).unwrap_err().contains("frontmatter"));
        std::fs::write(&p, "---\nstatus: Doing\n---\n").unwrap();
        assert!(write(&p, "x", None).unwrap_err().contains("updated"));
    }

    #[test]
    fn progresso_require_doing() {
        let p = tmp("doing").join("x.md");
        std::fs::write(&p, "---\nstatus: Done\n---\n").unwrap();
        assert!(require_doing(&p).unwrap_err().contains("TODO ou Doing"));
        for st in ["TODO", "Doing"] {
            std::fs::write(&p, format!("---\nstatus: {st}\n---\n")).unwrap();
            require_doing(&p).unwrap();
        }
    }

    #[test]
    fn progresso_utf8_crlf_bytes_preserved() {
        let dir = tmp("utf8").join("histórias ação").join("çãé");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("coração-é.md");
        let titulo = "# Super Prompt - Configuração de ação: «Ñandú» já é ótimo";
        let original = format!("---\r\nstatus: Doing\r\nupdated: 2020-01-01T00:00:00Z\r\nslug: coração-é\r\ntítulo: Ação\r\n---\r\n{titulo}\r\n\r\n## Notas\r\n\r\nçãõ\r\n");
        std::fs::write(&p, original).unwrap();
        write(&p, "passo «ação» feito: ç ã é", Some("2026-11-19")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains(titulo)
                && t.contains("çãõ\r\n")
                && t.contains("passo «ação» feito: ç ã é\r\n")
        );
        assert!(!t.contains("\r\r\n") && t.matches("\r\n").count() == t.matches('\n').count());
    }

    #[test]
    fn progresso_phase_and_reflect() {
        let text =
            "## Progresso (sessão x)\n\n- Fase: da\n\n## Reflect\n\n- Reflect da: sem patch\n";
        assert_eq!(current_phase(text, ""), Some("da".into()));
        assert_eq!(current_phase(text, "Fase: dp"), Some("dp".into()));
        assert!(has_reflect(text, "da") && !has_reflect(text, "dp"));
    }

    #[test]
    fn progresso_require_reflect_and_exception() {
        let p = tmp("reflect").join("x.md");
        std::fs::write(
            &p,
            format!("{SP}\n## Progresso (sessão 2026-10-31)\n\nFase: da\n"),
        )
        .unwrap();
        assert!(require_reflect(&p, None, "")
            .unwrap_err()
            .contains("falta Reflect da fase da"));
        record_reflect_exception(&p, "motivo", Some("2026-10-31")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("- exceção: handoff sem Reflect de fase (motivo)."));
    }
}
