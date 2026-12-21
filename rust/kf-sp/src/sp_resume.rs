use crate::kf_errors;
use crate::panel_state as pe;
use crate::phases::{canonical_of, required_for, satisfied_for, sp_escalao, CANONICAL};
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_journal::{self, absolute, Event};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::collections::HashSet;
use std::io::BufRead;
use std::path::{Path, PathBuf};

const OLD_ORDER: [&str; 12] = [
    "grill", "dr", "dp", "da", "gates", "auditar", "review", "docs", "pr", "report", "reflect",
    "commit",
];

fn rank(phase: &str) -> Option<(usize, Option<usize>)> {
    let target = canonical_of(phase)?;
    let idx = CANONICAL.iter().position(|p| *p == target)?;
    Some((idx, OLD_ORDER.iter().position(|p| *p == phase)))
}

fn comes_before(phase: &str, from: &str) -> Option<bool> {
    let (a, b) = (rank(phase)?, rank(from)?);
    Some(match (a.1, b.1) {
        (Some(x), Some(y)) => x < y,
        _ => a.0 < b.0,
    })
}

const USAGE: &str = "usage: kf sp-resume [-h] [--raiz RAIZ] [--from FASE] [--restart] [--sim] [--lock] [--unlock] [--painel PAINEL] [slug]\n";

fn slugs_with_state(root: &Path) -> Vec<String> {
    let entries: Vec<_> = kf_disco::state_dirs(root)
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .collect();
    let mut slugs: Vec<String> = entries
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".json") && !n.ends_with(".lock.json"))
        .map(|n| n[..n.len() - ".json".len()].to_string())
        .collect();
    slugs.sort();
    slugs.dedup();
    slugs
}

fn collect_done(dir: &Path, in_done: bool, out: &mut HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            collect_done(
                &path,
                name == "Done" && dir.file_name().is_some_and(|p| p == "sp"),
                out,
            );
        } else if in_done && name.ends_with(".md") {
            out.insert(name[..name.len() - ".md".len()].to_string());
        }
    }
}

pub(crate) fn slugs_in_done(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    collect_done(&root.join("knowledge").join("projects"), false, &mut out);
    out
}

pub fn candidates(root: &Path) -> Vec<String> {
    let alive: Vec<String> = slugs_with_state(root)
        .into_iter()
        .filter(|s| kf_disco::dono(root, s, None)["estado"] != "vivo")
        .filter(|s| !kf_painel::tem_heartbeat(s, None))
        .collect();
    if alive.is_empty() {
        return Vec::new();
    }
    let done = slugs_in_done(root);
    alive.into_iter().filter(|s| !done.contains(s)).collect()
}

pub(crate) fn events(root: &Path, slug: &str) -> Vec<Event> {
    let journal = sp_journal::paths(root, slug).1;
    if !journal.exists() {
        return Vec::new();
    }
    sp_journal::read_journal(&journal).map_or_else(Vec::new, |(events, _)| events)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenStep {
    pub phase: String,
    pub step: String,
    pub idempotent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Point {
    pub slug: String,
    pub last_end: Option<(String, String)>,
    pub open: Vec<OpenStep>,
    pub action: &'static str,
    pub phase: String,
}

fn phase_of(open: &[OpenStep], all: &[Event], tier: &str) -> String {
    if let Some(first) = open.first() {
        return first.phase.clone();
    }
    let required = required_for(tier);
    let Some(last) = all.iter().rfind(|e| e.event == "fim") else {
        return required[0].to_string();
    };
    if let Some(i) = OLD_ORDER.iter().position(|p| *p == last.phase) {
        return OLD_ORDER.get(i + 1).unwrap_or(&"concluido").to_string();
    }
    let Some((idx, _)) = rank(&last.phase) else {
        return last.phase.clone();
    };
    let done = satisfied_for(all, tier);
    if !done.contains(CANONICAL[idx]) {
        return CANONICAL[idx].to_string();
    }
    required
        .into_iter()
        .find(|p| rank(p).is_some_and(|r| r.0 > idx) && !done.contains(*p))
        .unwrap_or("concluido")
        .to_string()
}

pub(crate) fn resume_point(root: &Path, slug: &str) -> Point {
    let all = events(root, slug);
    let last = all.iter().rfind(|e| e.event == "fim");
    let open: Vec<OpenStep> = sp_journal::open_steps(&all)
        .into_iter()
        .map(|(phase, step, idempotent)| OpenStep {
            phase,
            step,
            idempotent,
        })
        .collect();
    let action = if open.is_empty() {
        "nada"
    } else if open.iter().all(|o| o.idempotent) {
        "repetir"
    } else {
        "reverter"
    };
    Point {
        slug: slug.to_string(),
        last_end: last.map(|e| (e.phase.clone(), e.step.clone())),
        phase: phase_of(&open, &all, &sp_escalao(slug)),
        open,
        action,
    }
}

fn message(what: &str, why: &str, kept: &str, next: &str, ec: &str) -> String {
    kf_errors::erro(ec, what, why, kept, next)
        .unwrap_or_else(|_| format!("{ec} O quê: {what}\n  Próximo: {next}"))
}

pub(crate) fn pause(slug: &str, panel_root: Option<&Path>) -> Option<(String, Option<String>)> {
    let queue = pe::find_queue(slug, panel_root).ok()?;
    let sp = pe::read_sp_of(&queue, slug, panel_root).ok()?;
    let reason = sp
        .get("motivo")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let ecs = kf_errors::ecs_in(&reason);
    let first = ecs.first()?;
    let blocked = sp.get("estado").and_then(Value::as_str) == Some("bloqueado");
    let pausing = [
        kf_errors::EC_QUOTA,
        kf_errors::EC_NETWORK,
        kf_errors::EC_SESSION,
    ]
    .contains(&first.as_str());
    if !blocked || !pausing {
        return None;
    }
    let resume_at = sp
        .get("retoma_em")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from);
    Some((reason, resume_at))
}

fn archive(root: &Path, slug: &str) -> Result<Option<PathBuf>, String> {
    let (state_path, journal) = sp_journal::paths(root, slug);
    if !state_path.exists() && !journal.exists() {
        return Ok(None);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let target = kf_disco::state_dir(root).join("arquivo").join(format!(
        "{slug}-{}-{:06}",
        chrono::Local::now().format("%Y%m%dT%H%M%S"),
        nanos % 1_000_000
    ));
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    for p in [state_path, journal] {
        if p.exists() {
            let name = p.file_name().unwrap().to_owned();
            std::fs::rename(&p, target.join(name)).map_err(|e| e.to_string())?;
        }
    }
    Ok(Some(target))
}

fn busy_message(slug: &str, owner: &Value) -> String {
    let age = owner
        .get("hb")
        .and_then(Value::as_f64)
        .map(|hb| {
            format!(
                ", último heartbeat há {} s",
                (kf_disco::agora() - hb) as i64
            )
        })
        .unwrap_or_default();
    let panel = owner
        .get("painel")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .unwrap_or("?");
    let pid = match owner.get("pid") {
        Some(Value::Null) | None => "None".to_string(),
        Some(v) => v.to_string(),
    };
    message(
        &format!("SP {slug} já está em curso no painel {panel} (pid {pid}{age})"),
        "um SP só admite um dono vivo",
        "intacto",
        &format!("esperar, ou se o painel já não existe `kf sp-resume {slug} --unlock` e `kf sp-resume {slug}`"),
        "EC-029",
    )
}

pub(crate) fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug != "."
        && slug != ".."
        && !slug.chars().any(|c| matches!(c, '/' | '\\' | ':'))
}

fn invalid_request(slug: &str, from: Option<&str>, restart: bool) -> Option<(i32, String)> {
    if !valid_slug(slug) {
        return Some((
            2,
            message(
                &format!("slug inválido «{slug}»"),
                "o slug é um nome de ficheiro (sem /, \\ nem :)",
                "nada alterado",
                "`kf sp-resume` sem argumentos lista os SPs interrompidos",
                "EC-046",
            ),
        ));
    }
    if let Some(from) = from.filter(|f| rank(f).is_none()) {
        return Some((
            2,
            message(
                &format!("fase inválida «{from}»"),
                &format!(
                    "fases válidas: {} (ou os nomes antigos: {})",
                    CANONICAL.join(", "),
                    OLD_ORDER.join(", ")
                ),
                "nada alterado",
                &format!("`kf sp-resume {slug} --from <fase>`"),
                "EC-046",
            ),
        ));
    }
    if restart && from.is_some() {
        return Some((
            2,
            message(
                "--restart e --from não se combinam",
                "--restart recomeça sempre na primeira fase do escalão",
                "nada alterado",
                &format!("`kf sp-resume {slug} --restart` ou `kf sp-resume {slug} --from <fase>`"),
                "EC-046",
            ),
        ));
    }
    None
}

fn retake_text(
    slug: &str,
    point: &Point,
    phase: &str,
    from: Option<&str>,
    before: &[String],
) -> String {
    let last = point
        .last_end
        .as_ref()
        .map_or("nenhum".to_string(), |(f, p)| format!("{f}/{p}"));
    let mut text = format!("retomar {slug} em {phase}; último passo concluído: {last}");
    if from.is_none() && !point.open.is_empty() {
        let names = point
            .open
            .iter()
            .map(|o| format!("{}/{}", o.phase, o.step))
            .collect::<Vec<_>>()
            .join(", ");
        if point.action == "repetir" {
            text.push_str(&format!("; repetir (idempotente): {names}"));
        } else {
            text.push_str(&format!(
                "; reverter antes de repetir: {names} — plano: `kf michi-checkpoint restore --slug {slug}` (sem --apply só mostra)"
            ));
        }
    }
    if from.is_some() && !before.is_empty() {
        text.push_str(&format!(
            "; atenção: passos abertos em fases anteriores ficam por fechar: {}",
            before.join(", ")
        ));
    }
    text
}

fn restart_state(root: &Path, slug: &str, confirm: Option<&dyn Fn() -> bool>) -> (i32, String) {
    if !confirm.is_some_and(|c| c()) {
        return (
            1,
            message(
                "--restart não confirmado",
                "arquivar o estado pede confirmação explícita (EOF vale não)",
                "nada alterado (EC-001)",
                &format!("`kf sp-resume {slug} --restart --sim`"),
                "EC-005",
            ),
        );
    }
    match archive(root, slug) {
        Ok(Some(target)) => (
            0,
            format!(
                "recomeçado do início em {}; estado anterior arquivado em {} (UC-030)",
                required_for(&sp_escalao(slug))[0],
                target.display()
            ),
        ),
        Ok(None) => (
            1,
            message(
                &format!("SP {slug} sem estado a arquivar"),
                "não há checkpoint nem journal em .kaizen/estado",
                "nada alterado (EC-001)",
                "`kf sp-resume` lista os SPs com estado",
                "EC-032",
            ),
        ),
        Err(e) => (1, e),
    }
}

pub struct Request<'a> {
    pub slug: &'a str,
    pub from: Option<&'a str>,
    pub restart: bool,
    pub confirm: Option<&'a dyn Fn() -> bool>,
    pub now: Option<NaiveDateTime>,
    pub panel_root: Option<&'a Path>,
}

pub fn resume(root: &Path, req: &Request) -> (i32, String) {
    let slug = req.slug;
    if let Some(bad) = invalid_request(slug, req.from, req.restart) {
        return bad;
    }
    let owner = kf_disco::dono(root, slug, None);
    if owner["estado"] == "vivo" {
        return (1, busy_message(slug, &owner));
    }
    if let Some((reason, Some(resume_at))) = pause(slug, req.panel_root) {
        let now = req.now.unwrap_or_else(kf_errors::now_local);
        if !kf_errors::already_passed(Some(&resume_at), now) {
            let ec = kf_errors::ecs_in(&reason)[0].clone();
            return (
                1,
                message(
                    &format!("SP {slug} em pausa até {resume_at}"),
                    &reason,
                    "checkpoint e journal intactos",
                    &format!("esperar até {resume_at} (a fila retoma sozinha se o painel estiver vivo) e `kf sp-resume {slug}`"),
                    &ec,
                ),
            );
        }
    }
    if req.restart {
        return restart_state(root, slug, req.confirm);
    }
    let (state_path, journal) = sp_journal::paths(root, slug);
    if !state_path.exists() && !journal.exists() {
        return (
            1,
            message(
                &format!("SP {slug} sem estado a retomar"),
                "não há checkpoint nem journal em .kaizen/estado",
                "nada alterado (EC-001)",
                &format!("`/michi {slug}` arranca-o do início"),
                "EC-032",
            ),
        );
    }
    if slugs_in_done(root).contains(slug) {
        return (
            1,
            message(
                &format!("SP {slug} já está em Done"),
                "um SP fechado não se retoma",
                "nada alterado (EC-001)",
                "`kf sp-resume` lista os SPs interrompidos",
                "EC-046",
            ),
        );
    }
    let mut point = resume_point(root, slug);
    let mut phase = point.phase.clone();
    let mut before = Vec::new();
    if let Some(from) = req.from {
        let before_from = |o: &OpenStep| comes_before(&o.phase, from);
        for o in &point.open {
            if before_from(o) == Some(false) {
                if let Err(e) = sp_journal::reverted(root, slug, &o.phase, &o.step) {
                    return (1, e);
                }
            }
        }
        phase = from.to_string();
        before = point
            .open
            .iter()
            .filter(|o| before_from(o) == Some(true))
            .map(|o| format!("{}/{}", o.phase, o.step))
            .collect();
        point = resume_point(root, slug);
    }
    (
        0,
        format!(
            "{} (EC-001, EC-021, UC-029)",
            retake_text(slug, &point, &phase, req.from, &before)
        ),
    )
}

fn lock_command(root: &Path, slug: &str, lock: bool, panel: Option<&str>) -> (String, String, i32) {
    if !valid_slug(slug) {
        let text = resume(
            root,
            &Request {
                slug,
                from: None,
                restart: false,
                confirm: None,
                now: None,
                panel_root: None,
            },
        )
        .1;
        return (String::new(), format!("{text}\n"), 2);
    }
    if !lock {
        let freed = kf_disco::libertar(root, slug, None, panel).unwrap_or(false);
        let text = if freed {
            "lock libertado"
        } else {
            "sem lock próprio a libertar"
        };
        return (format!("{text}\n"), String::new(), 0);
    }
    match kf_disco::tomar(root, slug, panel, None) {
        Ok(_) => (format!("lock de {slug} tomado\n"), String::new(), 0),
        Err(kf_disco::LockErro::Ocupado(owner)) => (
            String::new(),
            format!("{}\n", busy_message(slug, &owner)),
            1,
        ),
        Err(kf_disco::LockErro::Outro(e)) => (String::new(), format!("{e}\n"), 1),
    }
}

fn ask_restart() -> bool {
    print!("Arquivar o estado e recomeçar do início? [s/N] ");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => false,
        Ok(_) => matches!(
            line.trim().to_lowercase().as_str(),
            "s" | "sim" | "y" | "yes"
        ),
    }
}

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-resume: error: {msg}\n"),
        2,
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("sp-resume", args, run_inner(args))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "raiz",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "from",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "restart",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "sim",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "lock",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "unlock",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "painel",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => {
            return (
                format!("{USAGE}  --restart  arquivar o estado e recomeçar (pede confirmação)\n"),
                String::new(),
                0,
            )
        }
        Err(e) => return usage_error(&e),
    };
    let root = absolute(Path::new(a.get("raiz").unwrap_or(".")));
    let slug = a.posicionais.first().cloned();
    if a.flag("lock") || a.flag("unlock") {
        let Some(slug) = slug else {
            return usage_error("--lock/--unlock precisam de <slug>");
        };
        return lock_command(&root, &slug, a.flag("lock"), a.get("painel"));
    }
    let slug = match slug {
        Some(s) => s,
        None => {
            let found = candidates(&root);
            match found.len() {
                0 => return ("nada a retomar\n".into(), String::new(), 0),
                1 => found[0].clone(),
                _ => {
                    let mut out = String::from(
                        "vários SPs interrompidos; escolhe um com `kf sp-resume <slug>`:\n",
                    );
                    for c in found {
                        out.push_str(&format!("  {c}\n"));
                    }
                    return (out, String::new(), 2);
                }
            }
        }
    };
    let yes = || true;
    let confirm: &dyn Fn() -> bool = if a.flag("sim") { &yes } else { &ask_restart };
    let (rc, text) = resume(
        &root,
        &Request {
            slug: &slug,
            from: a.get("from"),
            restart: a.flag("restart"),
            confirm: Some(confirm),
            now: None,
            panel_root: None,
        },
    );
    let mut err = String::new();
    let mut out = String::new();
    if rc == 0 {
        out = format!("{text}\n");
        if !a.flag("restart") {
            for p in preflight_warnings(&root, &slug) {
                err.push_str(&format!("aviso do pré-voo:\n{}\n", p.text()));
            }
        }
    } else {
        err = format!("{text}\n");
    }
    (out, err, rc)
}

fn preflight_warnings(root: &Path, slug: &str) -> Vec<crate::sp_preflight::Problem> {
    crate::sp_preflight::diagnose(&crate::sp_preflight::Options {
        slug: Some(slug),
        repo: root,
        branch: None,
        ignore_orphan: true,
        which: &crate::sp_preflight::which_in_path,
        path_limit: crate::sp_preflight::default_path_limit(),
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sp_journal::{begin, finish, reverted, write_checkpoint};

    const SLUG: &str = "sp-r";

    fn tmp(tag: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-sp-resume-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn steps(root: &Path, slug: &str, seq: &[(&str, &str, &str)]) {
        for (phase, step, ev) in seq {
            if *ev == "inicio" {
                skip_before(root, slug, phase);
                begin(root, slug, phase, step, true).unwrap();
            } else {
                finish(root, slug, phase, step).unwrap();
            }
        }
    }

    fn skip_before(root: &Path, slug: &str, fase: &str) {
        let Some(ci) = crate::phases::canonical_of(fase)
            .and_then(|t| crate::phases::CANONICAL.iter().position(|q| *q == t))
        else {
            return;
        };
        let done: std::collections::HashSet<String> =
            crate::sp_journal::read_journal(&crate::sp_journal::paths(root, slug).1)
                .map_or_else(Vec::new, |(e, _)| e)
                .into_iter()
                .filter(|e| e.event == "fim" || e.event == "skip")
                .map(|e| e.phase)
                .collect();
        for p in crate::phases::required_for("grande") {
            if let Some(pi) = crate::phases::CANONICAL.iter().position(|q| *q == p) {
                if pi < ci && !done.contains(p) {
                    let _ = crate::sp_journal::skip(root, slug, p, "p0", "teste");
                }
            }
        }
    }

    fn req<'a>(slug: &'a str) -> Request<'a> {
        Request {
            slug,
            from: None,
            restart: false,
            confirm: None,
            now: None,
            panel_root: None,
        }
    }

    fn call(args: &[&str]) -> (String, String, i32) {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run_inner(&v)
    }

    fn root_arg(d: &Path) -> String {
        d.to_string_lossy().into_owned()
    }

    #[test]
    fn candidates_are_only_orphans_outside_done() {
        let d = tmp("cands");
        for s in ["a", "b", "c"] {
            steps(&d, s, &[("dp", "p1", "inicio")]);
        }
        let done = d.join("knowledge/projects/x/y/sp/Done");
        std::fs::create_dir_all(&done).unwrap();
        std::fs::write(done.join("c.md"), "x").unwrap();
        kf_disco::tomar(&d, "b", Some("painel-b"), None).unwrap();
        assert_eq!(candidates(&d), ["a"]);
        kf_disco::libertar(&d, "b", None, None).unwrap();
    }

    #[test]
    fn no_candidates_says_nothing_to_resume() {
        let d = tmp("none");
        let (out, _, rc) = call(&["--raiz", &root_arg(&d)]);
        assert_eq!(rc, 0);
        assert!(out.contains("nada a retomar"));
    }

    #[test]
    fn several_candidates_are_listed_and_a_choice_is_required() {
        let d = tmp("several");
        steps(&d, "a", &[("dp", "p1", "inicio")]);
        steps(&d, "b", &[("da", "p1", "inicio")]);
        let (out, _, rc) = call(&["--raiz", &root_arg(&d)]);
        assert_eq!(rc, 2);
        assert!(out.contains("  a\n") && out.contains("  b\n"));
    }

    #[test]
    fn a_single_candidate_is_resumed() {
        let d = tmp("single");
        steps(
            &d,
            SLUG,
            &[
                ("dp", "p1", "inicio"),
                ("dp", "p1", "fim"),
                ("da", "p2", "inicio"),
            ],
        );
        let (out, _, rc) = call(&["--raiz", &root_arg(&d)]);
        assert_eq!(rc, 0);
        assert!(out.contains("em da"));
    }

    #[test]
    fn a_closed_step_never_runs_twice() {
        let d = tmp("closed");
        steps(
            &d,
            SLUG,
            &[
                ("dp", "p1", "inicio"),
                ("dp", "p1", "fim"),
                ("da", "p2", "inicio"),
            ],
        );
        let p = resume_point(&d, SLUG);
        assert_eq!(p.last_end, Some(("dp".into(), "p1".into())));
        assert_eq!(p.open.len(), 1);
        assert_eq!(p.open[0].step, "p2");
        assert_eq!(p.action, "repetir");
        assert_eq!(p.phase, "da");
    }

    #[test]
    fn non_idempotent_step_asks_to_revert() {
        let d = tmp("nonidem");
        skip_before(&d, SLUG, "da");
        begin(&d, SLUG, "da", "p1", false).unwrap();
        assert_eq!(resume_point(&d, SLUG).action, "reverter");
        let (rc, text) = resume(&d, &req(SLUG));
        assert_eq!(rc, 0);
        assert!(text.contains("kf michi-checkpoint restore") && text.contains("--apply"));
    }

    #[test]
    fn invalid_from_phase_is_rc_2_with_the_list() {
        let d = tmp("badfrom");
        let (rc, text) = resume(
            &d,
            &Request {
                from: Some("nao-existe"),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 2);
        assert!(CANONICAL.iter().chain(&OLD_ORDER).all(|p| text.contains(p)));
    }

    #[test]
    fn new_phase_names_resume_and_advance() {
        let d = tmp("newnames");
        steps(
            &d,
            SLUG,
            &[("entender", "p1", "inicio"), ("entender", "p1", "fim")],
        );
        assert_eq!(resume_point(&d, SLUG).phase, "plano");
        let (rc, text) = resume(
            &d,
            &Request {
                from: Some("fazer"),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 0, "{text}");
        assert!(text.contains("em fazer"), "{text}");
    }

    #[test]
    fn verifying_without_a_review_resumes_in_the_same_phase() {
        let d = tmp("noreview");
        steps(
            &d,
            SLUG,
            &[
                ("verificar", "gates", "inicio"),
                ("verificar", "gates", "fim"),
            ],
        );
        assert_eq!(resume_point(&d, SLUG).phase, "verificar");
        steps(
            &d,
            SLUG,
            &[
                ("verificar", "review", "inicio"),
                ("verificar", "review", "fim"),
            ],
        );
        assert_eq!(resume_point(&d, SLUG).phase, "ship");
    }

    #[test]
    fn from_a_new_name_reverts_open_steps_with_old_names() {
        let d = tmp("mixed");
        steps(&d, SLUG, &[("da", "p1", "inicio")]);
        let (rc, text) = resume(
            &d,
            &Request {
                from: Some("fazer"),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 0, "{text}");
        assert!(resume_point(&d, SLUG).open.is_empty());
    }

    #[test]
    fn from_reverts_open_steps_from_that_phase() {
        let d = tmp("from");
        steps(
            &d,
            SLUG,
            &[
                ("dp", "p1", "inicio"),
                ("dp", "p1", "fim"),
                ("da", "p2", "inicio"),
            ],
        );
        let (rc, text) = resume(
            &d,
            &Request {
                from: Some("dp"),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 0);
        assert!(text.contains("em dp"));
        assert!(resume_point(&d, SLUG).open.is_empty());
    }

    #[test]
    fn from_warns_about_open_steps_in_earlier_phases() {
        let d = tmp("from-warn");
        skip_before(&d, SLUG, "dp");
        begin(&d, SLUG, "dp", "p1", true).unwrap();
        let (rc, text) = resume(
            &d,
            &Request {
                from: Some("da"),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 0);
        assert!(text.contains("dp/p1"));
    }

    #[test]
    fn restart_without_confirmation_changes_nothing() {
        let d = tmp("restart-no");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let journal = sp_journal::paths(&d, SLUG).1;
        let before = std::fs::read(&journal).unwrap();
        let no = || false;
        for confirm in [None, Some(&no as &dyn Fn() -> bool)] {
            let (rc, _) = resume(
                &d,
                &Request {
                    restart: true,
                    confirm,
                    ..req(SLUG)
                },
            );
            assert_eq!(rc, 1);
        }
        assert_eq!(std::fs::read(&journal).unwrap(), before);
    }

    #[test]
    fn confirmed_restart_archives_without_deleting() {
        let d = tmp("restart-yes");
        steps(&d, SLUG, &[("dp", "p1", "inicio"), ("dp", "p1", "fim")]);
        let yes = || true;
        let (rc, _) = resume(
            &d,
            &Request {
                restart: true,
                confirm: Some(&yes),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 0);
        let archived: Vec<_> = std::fs::read_dir(d.join(".kaizen/estado/arquivo"))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(archived.len(), 1);
        assert!(archived[0]
            .path()
            .join(format!("{SLUG}.journal.jsonl"))
            .exists());
        assert!(archived[0].path().join(format!("{SLUG}.json")).exists());
        assert!(!sp_journal::paths(&d, SLUG).0.exists());
        assert!(candidates(&d).is_empty());
    }

    #[test]
    fn restart_of_an_unknown_slug_creates_no_folders() {
        let d = tmp("restart-unknown");
        let yes = || true;
        let (rc, _) = resume(
            &d,
            &Request {
                restart: true,
                confirm: Some(&yes),
                ..req("nao-existe")
            },
        );
        assert_eq!(rc, 1);
        assert!(!d.join(".kaizen/estado/arquivo").exists());
    }

    #[test]
    fn restart_with_from_is_rc_2() {
        let d = tmp("restart-from");
        let yes = || true;
        let (rc, _) = resume(
            &d,
            &Request {
                from: Some("dp"),
                restart: true,
                confirm: Some(&yes),
                ..req(SLUG)
            },
        );
        assert_eq!(rc, 2);
    }

    #[test]
    fn from_on_a_slug_without_state_does_not_touch_the_journal() {
        let d = tmp("from-none");
        let (rc, _) = resume(
            &d,
            &Request {
                from: Some("dp"),
                ..req("nao-existe")
            },
        );
        assert_eq!(rc, 1);
        assert!(!d.join(".kaizen").exists());
    }

    #[test]
    fn a_second_panel_gets_ec_029_with_the_owner() {
        let d = tmp("busy");
        kf_disco::tomar(&d, SLUG, Some("painel-7"), None).unwrap();
        let (rc, text) = resume(&d, &req(SLUG));
        assert_eq!(rc, 1);
        assert!(text.starts_with("EC-029 O quê: ") && text.contains("painel-7"));
        assert!(
            text.contains("\n  Próximo: ")
                && text.contains("heartbeat há")
                && text.contains("--unlock")
        );
    }

    #[test]
    fn lock_and_unlock_cli() {
        let d = tmp("lock-cli");
        let root = root_arg(&d);
        assert_eq!(
            call(&["--raiz", &root, SLUG, "--lock", "--painel", "p1"]).2,
            0
        );
        assert_eq!(kf_disco::dono(&d, SLUG, None)["estado"], "vivo");
        let (_, err, rc) = call(&["--raiz", &root, SLUG, "--lock"]);
        assert_eq!(rc, 1);
        assert!(err.contains("EC-029"));
        assert_eq!(
            call(&["--raiz", &root, SLUG, "--unlock", "--painel", "p2"]).2,
            0
        );
        assert_eq!(kf_disco::dono(&d, SLUG, None)["estado"], "vivo");
        assert_eq!(
            call(&["--raiz", &root, SLUG, "--unlock", "--painel", "p1"]).2,
            0
        );
        assert_eq!(kf_disco::dono(&d, SLUG, None)["estado"], "livre");
    }

    #[test]
    fn lock_with_an_invalid_slug_is_rc_2_without_files() {
        for bad in ["../x", "a/b", ".."] {
            for flag in ["--lock", "--unlock"] {
                let d = tmp("lock-bad");
                let (_, _, rc) = call(&[bad, flag, "--raiz", &root_arg(&d)]);
                assert_eq!(rc, 2);
                assert!(!d.join(".kaizen").exists());
            }
        }
    }

    #[test]
    fn lock_without_a_slug_is_a_usage_error() {
        assert_eq!(call(&["--lock"]).2, 2);
    }

    #[test]
    fn help_is_rc_0_and_mentions_restart() {
        let (out, _, rc) = call(&["--help"]);
        assert_eq!(rc, 0);
        assert!(out.contains("--restart"));
    }

    #[test]
    fn only_finishes_resume_in_the_next_phase() {
        let d = tmp("only-fins");
        steps(&d, SLUG, &[("dp", "dp", "inicio"), ("dp", "dp", "fim")]);
        let p = resume_point(&d, SLUG);
        assert!(p.open.is_empty());
        assert_eq!(p.phase, "da");
    }

    #[test]
    fn a_finished_commit_is_concluded() {
        let d = tmp("commit");
        steps(
            &d,
            SLUG,
            &[("commit", "commit", "inicio"), ("commit", "commit", "fim")],
        );
        assert_eq!(resume_point(&d, SLUG).phase, "concluido");
    }

    #[test]
    fn no_events_resume_at_the_first_phase() {
        let d = tmp("first");
        write_checkpoint(&d, SLUG, None, None, None).unwrap();
        assert_eq!(resume_point(&d, SLUG).phase, "entender");
    }

    #[test]
    fn unknown_phase_keeps_its_name() {
        let d = tmp("unknown-phase");
        steps(&d, SLUG, &[("xyz", "a", "inicio"), ("xyz", "a", "fim")]);
        assert_eq!(resume_point(&d, SLUG).phase, "xyz");
    }

    #[test]
    fn reverted_does_not_resurrect_an_orphan_lock() {
        let d = tmp("orphan");
        kf_disco::write_lock_sp(
            &d,
            SLUG,
            &serde_json::json!({"pid": null, "painel": "p1", "ts": 1.0, "hb": kf_disco::agora() - 99999.0}),
        )
        .unwrap();
        skip_before(&d, SLUG, "da");
        begin(&d, SLUG, "da", "p1", true).unwrap();
        reverted(&d, SLUG, "da", "p1").unwrap();
        assert_eq!(kf_disco::dono(&d, SLUG, None)["estado"], "orfao");
    }

    #[test]
    fn bad_slugs_are_rc_2() {
        let d = tmp("badslug");
        for bad in ["../x", "a/b", "a\\b", ".."] {
            assert_eq!(resume(&d, &req(bad)).0, 2, "{bad}");
        }
    }

    #[test]
    fn resume_decision_is_fast() {
        let d = tmp("perf");
        for i in 0..200 {
            steps(
                &d,
                SLUG,
                &[
                    ("da", &format!("p{i}"), "inicio"),
                    ("da", &format!("p{i}"), "fim"),
                ],
            );
        }
        let started = std::time::Instant::now();
        resume_point(&d, SLUG);
        candidates(&d);
        assert!(started.elapsed().as_secs_f64() < 2.0);
    }

    #[test]
    fn open_steps_match_the_journal_state() {
        let d = tmp("prop");
        let cases: [&[(&str, &str, &str)]; 4] = [
            &[],
            &[("dp", "p1", "inicio")],
            &[
                ("dp", "p1", "inicio"),
                ("da", "p1", "inicio"),
                ("dp", "p1", "fim"),
            ],
            &[
                ("da", "p2", "inicio"),
                ("da", "p2", "inicio"),
                ("da", "p3", "fim"),
            ],
        ];
        for (i, seq) in cases.iter().enumerate() {
            let slug = format!("prop-{i}");
            steps(&d, &slug, seq);
            let p = resume_point(&d, &slug);
            let st = match sp_journal::state(&d, &slug, None).unwrap() {
                sp_journal::Status::Ok(s) => s,
                other => panic!("{other:?}"),
            };
            let mut open: Vec<_> = p.open.iter().map(|o| o.step.clone()).collect();
            let mut want = st.interrupted_steps.clone();
            open.sort();
            want.sort();
            assert_eq!(open, want);
            assert_eq!(p.action, st.action);
        }
    }

    fn paused(panel: &Path, reason: &str, resume_at: Option<&str>) {
        let order = vec![SLUG.to_string()];
        let queue =
            pe::create_queue(Some("f1"), "sequencial", None, &order, Some(panel), None).unwrap();
        let none: crate::state_base::Fields = Vec::new();
        pe::register(
            &queue,
            SLUG,
            Some(panel),
            None,
            &vec![("pane".to_string(), Some("1".to_string()))],
        )
        .unwrap();
        pe::transition(
            SLUG,
            "a-correr",
            None,
            Some(&queue),
            Some(panel),
            None,
            false,
            &none,
        )
        .unwrap();
        let mut fields: crate::state_base::Fields =
            vec![("motivo".to_string(), Some(reason.to_string()))];
        fields.push(("retoma_em".to_string(), resume_at.map(String::from)));
        pe::transition(
            SLUG,
            "bloqueado",
            Some("pausa"),
            Some(&queue),
            Some(panel),
            None,
            false,
            &fields,
        )
        .unwrap();
    }

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    #[test]
    fn quota_pause_refuses_before_resume_time() {
        let d = tmp("pause");
        steps(&d, SLUG, &[("dp", "p1", "inicio"), ("dp", "p1", "fim")]);
        let panel = d.join("filas");
        paused(
            &panel,
            "EC-016 quota/limite de uso do modelo: usage limit",
            Some("2026-11-18T15:00:00"),
        );
        let early = Request {
            now: Some(at("2026-11-18T14:00:00")),
            panel_root: Some(&panel),
            ..req(SLUG)
        };
        let (rc, text) = resume(&d, &early);
        assert_eq!(rc, 1);
        assert!(text.starts_with(&format!(
            "EC-016 O quê: SP {SLUG} em pausa até 2026-11-18T15:00:00"
        )));
        assert!(text.contains("Estado guardado: checkpoint e journal intactos"));
        assert!(text.contains(&format!("kf sp-resume {SLUG}")));
        let late = Request {
            now: Some(at("2026-11-18T15:00:01")),
            panel_root: Some(&panel),
            ..req(SLUG)
        };
        let (rc, text) = resume(&d, &late);
        assert_eq!(rc, 0);
        assert!(text.contains("retomar"));
    }

    #[test]
    fn network_pause_uses_its_own_ec() {
        let d = tmp("pause-net");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let panel = d.join("filas");
        paused(
            &panel,
            "EC-014 rede indisponível: ECONNRESET",
            Some("2026-11-18T15:00:00"),
        );
        let early = Request {
            now: Some(at("2026-11-18T14:00:00")),
            panel_root: Some(&panel),
            ..req(SLUG)
        };
        let (rc, text) = resume(&d, &early);
        assert_eq!(rc, 1);
        assert!(text.starts_with("EC-014 "));
    }

    #[test]
    fn expired_session_without_resume_time_can_resume() {
        let d = tmp("pause-session");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let panel = d.join("filas");
        paused(&panel, "EC-056 sessão/login do modelo expirado", None);
        let r = Request {
            now: Some(at("2026-11-18T14:00:00")),
            panel_root: Some(&panel),
            ..req(SLUG)
        };
        assert_eq!(resume(&d, &r).0, 0);
    }

    #[test]
    fn a_block_that_is_not_a_pause_does_not_stop_resume() {
        let d = tmp("pause-gate");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let panel = d.join("filas");
        paused(&panel, "gate vermelho", Some("2099-01-01T00:00:00"));
        let r = Request {
            now: Some(at("2026-11-18T14:00:00")),
            panel_root: Some(&panel),
            ..req(SLUG)
        };
        assert_eq!(resume(&d, &r).0, 0);
    }

    #[test]
    fn refusals_use_the_four_part_format() {
        let d = tmp("refusals");
        let panel = d.join("filas");
        let no = || false;
        let cases: Vec<(Request, &str)> = vec![
            (
                Request {
                    slug: "a/b",
                    panel_root: Some(&panel),
                    ..req(SLUG)
                },
                "EC-046",
            ),
            (
                Request {
                    from: Some("x"),
                    panel_root: Some(&panel),
                    ..req(SLUG)
                },
                "EC-046",
            ),
            (
                Request {
                    restart: true,
                    from: Some("dp"),
                    panel_root: Some(&panel),
                    ..req(SLUG)
                },
                "EC-046",
            ),
            (
                Request {
                    panel_root: Some(&panel),
                    ..req(SLUG)
                },
                "EC-032",
            ),
            (
                Request {
                    restart: true,
                    confirm: Some(&no),
                    panel_root: Some(&panel),
                    ..req(SLUG)
                },
                "EC-005",
            ),
        ];
        for (r, ec) in cases {
            let (rc, text) = resume(&d, &r);
            let read = kf_errors::read(&text).expect(&text);
            assert!(rc == 1 || rc == 2);
            assert_eq!(read.ec, ec);
        }
    }

    #[test]
    fn done_sp_is_not_resumed() {
        let d = tmp("done");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let done = d.join("knowledge/projects/x/sp/Done");
        std::fs::create_dir_all(&done).unwrap();
        std::fs::write(done.join(format!("{SLUG}.md")), "x").unwrap();
        let (rc, text) = resume(&d, &req(SLUG));
        assert_eq!(rc, 1);
        assert!(text.contains("já está em Done"));
    }

    #[test]
    fn cli_resume_warns_with_the_preflight_without_changing_rc() {
        let d = tmp("preflight");
        steps(&d, SLUG, &[("dp", "p1", "inicio")]);
        let (out, _, rc) = call(&[SLUG, "--raiz", &root_arg(&d)]);
        assert_eq!(rc, 0);
        assert!(out.contains("retomar sp-r em dp"));
    }

    #[test]
    fn candidates_exclui_slug_com_heartbeat_recente() {
        let d = tmp("hb");
        std::fs::create_dir_all(d.join(".kaizen/estado")).unwrap();
        std::fs::write(
            d.join(".kaizen/estado/zz-heartbeat.json"),
            "{\"slug\": \"zz-heartbeat\", \"estado\": \"a-correr\"}",
        )
        .unwrap();
        std::fs::create_dir_all(d.join("fila-teste")).unwrap();
        std::fs::write(
            d.join("fila-teste/fila.json"),
            "{\"fila\": \"fila-teste\", \"criada\": \"2026-06-15T09:00:00\"}",
        )
        .unwrap();
        let sp_path = d.join("fila-teste/zz-heartbeat.json");
        std::env::set_var("SP_FILA_ROOT", d.to_str().unwrap());
        let agora = chrono::Utc::now();
        std::fs::write(
            &sp_path,
            format!(
                "{{\"slug\": \"zz-heartbeat\", \"estado\": \"a-correr\", \"vivo\": \"{}\"}}",
                agora.format("%Y-%m-%dT%H:%M:%S")
            ),
        )
        .unwrap();
        assert!(candidates(&d).is_empty());
        let velho = chrono::DateTime::from_timestamp(agora.timestamp() - 2000, 0).unwrap();
        std::fs::write(
            &sp_path,
            format!(
                "{{\"slug\": \"zz-heartbeat\", \"estado\": \"a-correr\", \"vivo\": \"{}\"}}",
                velho.format("%Y-%m-%dT%H:%M:%S")
            ),
        )
        .unwrap();
        assert_eq!(candidates(&d), ["zz-heartbeat"]);
        std::env::remove_var("SP_FILA_ROOT");
    }
}
