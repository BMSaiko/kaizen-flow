use crate::pydump::dumps;
use crate::sp_journal::{begin_com, finish, paths, state, Status, EVENTS};
use crate::sp_report::git_out;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) type Reply = (String, String, i32);

pub(crate) struct Entry {
    pub ts: Option<DateTime<Utc>>,
    pub ts_text: String,
    pub pid: Option<i64>,
    pub phase: String,
    pub step: String,
    pub event: String,
    pub idempotent: bool,
}

pub(crate) fn fail(rc: i32, message: &str, use_line: &str) -> Reply {
    (
        String::new(),
        format!("kf sp-journal: error: {message}\nuse: {use_line}\n"),
        rc,
    )
}

pub(crate) fn read_entries(journal: &Path) -> Vec<Entry> {
    let Ok(bytes) = std::fs::read(journal) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::new();
    for line in text.lines() {
        let Ok(Value::Object(m)) =
            serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}'))
        else {
            continue;
        };
        let (Some(event), Some(phase), Some(step)) = (
            m.get("evento").and_then(Value::as_str),
            m.get("fase").and_then(Value::as_str),
            m.get("passo").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !EVENTS.contains(&event) {
            continue;
        }
        let ts_text = m
            .get("ts")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        out.push(Entry {
            ts: DateTime::parse_from_rfc3339(&ts_text)
                .ok()
                .map(|d| d.with_timezone(&Utc)),
            ts_text,
            pid: m.get("pid").and_then(Value::as_i64),
            phase: phase.to_string(),
            step: step.to_string(),
            event: event.to_string(),
            idempotent: m
                .get("idempotente")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        });
    }
    out
}

pub(crate) fn open_entries(entries: &[Entry]) -> Vec<&Entry> {
    let mut open: Vec<&Entry> = Vec::new();
    for e in entries {
        open.retain(|o| !(o.phase == e.phase && o.step == e.step));
        if e.event == "inicio" {
            open.push(e);
        }
    }
    open
}

fn git_config(root: &Path, key: &str) -> Option<String> {
    git_out(root, &["config", "--get", key])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn doing_slugs(root: &Path) -> Vec<String> {
    let mut slugs: Vec<String> = crate::sp_find::collect_with_central(root)
        .into_iter()
        .filter(|s| s.status == "Doing")
        .map(|s| s.slug)
        .collect();
    slugs.sort();
    slugs.dedup();
    slugs
}

pub(crate) fn known_slugs(root: &Path) -> Vec<String> {
    let mut slugs: Vec<String> = crate::sp_find::collect_with_central(root)
        .into_iter()
        .map(|s| s.slug)
        .collect();
    slugs.sort();
    slugs.dedup();
    slugs
}

pub(crate) fn infer_slug(cwd: &Path) -> Result<String, Reply> {
    if let Ok(v) = std::env::var("KF_SLUG") {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    if let Some(branch) = git_out(cwd, &["rev-parse", "--abbrev-ref", "HEAD"]) {
        if let Some(name) = branch.trim().strip_prefix("agent/") {
            if let Some(slug) = git_config(cwd, &format!("sbwt.{name}.slug")) {
                return Ok(slug);
            }
        }
    }
    let candidates = doing_slugs(cwd);
    match candidates.len() {
        1 => Ok(candidates[0].clone()),
        0 => Err(fail(
            2,
            "no SP in Doing to infer the slug from; candidates: []",
            "kf sp-journal <command> --slug <slug>",
        )),
        _ => Err(fail(
            2,
            &format!(
                "ambiguous slug; candidates: {}",
                dumps(&json!(candidates), false)
            ),
            "kf sp-journal <command> --slug <one of the candidates>",
        )),
    }
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

pub(crate) fn nearest(slug: &str, all: &[String]) -> Vec<String> {
    let mut scored: Vec<(usize, &String)> = all
        .iter()
        .map(|s| {
            let sub = s.contains(slug) || slug.contains(s.as_str());
            (if sub { 0 } else { distance(slug, s) }, s)
        })
        .collect();
    scored.sort();
    scored
        .into_iter()
        .filter(|(d, _)| *d <= slug.len() / 2 + 2)
        .take(5)
        .map(|(_, s)| s.clone())
        .collect()
}

pub(crate) fn slug_exists(root: &Path, slug: &str) -> bool {
    let (state_path, journal) = paths(root, slug);
    state_path.exists() || journal.exists()
}

pub(crate) fn ensure_known(root: &Path, slug: &str) -> Result<(), Reply> {
    if slug_exists(root, slug) {
        return Ok(());
    }
    let all = known_slugs(root);
    if all.iter().any(|s| s == slug) {
        return Ok(());
    }
    let near = nearest(slug, &all);
    let body = json!({"erro": format!("unknown slug '{slug}'"), "slugs_proximos": near});
    Err((
        format!("{}\n", dumps(&body, false)),
        format!(
            "kf sp-journal: error: unknown slug '{slug}'\nuse: kf sp-journal estado --slug <slug>  (candidates: {})\n",
            dumps(&json!(near), false)
        ),
        3,
    ))
}

fn resume_command(slug: &str, phase: &str, step: &str, idempotent: bool) -> String {
    if idempotent {
        format!("kf sp-journal passo {phase}/{step} --slug {slug}")
    } else {
        format!("kf sp-journal revertido --slug {slug} --fase {phase} --passo {step}")
    }
}

fn contract(root: &Path, slug: &str, sp: Option<&Path>) -> (Value, i32, String) {
    let (_, journal) = paths(root, slug);
    let entries = read_entries(&journal);
    let open = open_entries(&entries);
    let interrupted;
    let mut rc = 0;
    let mut extra = String::new();
    match state(root, slug, sp) {
        Ok(Status::Ok(s)) => interrupted = s.interrupted,
        Ok(Status::Corrupt {
            quarantine,
            rebuilt,
        }) => {
            interrupted = rebuilt.interrupted;
            rc = 4;
            extra = format!(
                "kf sp-journal: error: corrupt state moved to {}\nuse: kf sp-journal reconstruir --slug {slug}\n",
                quarantine.display()
            );
        }
        Err(e) => {
            return (
                json!({"erro": e}),
                1,
                format!("kf sp-journal: error: {e}\nuse: kf sp-journal estado --slug {slug}\n"),
            )
        }
    }
    let last = open.last();
    let aberto = last.map_or(
        Value::Null,
        |e| json!({"fase": e.phase, "passo": e.step, "desde": e.ts_text}),
    );
    let (retomar, motivo) = match last {
        Some(e) => (
            json!({
                "fase": e.phase,
                "passo": e.step,
                "comando": resume_command(slug, &e.phase, &e.step, e.idempotent),
            }),
            if e.idempotent {
                format!(
                    "step {}/{} is open without 'fim': repeat it",
                    e.phase, e.step
                )
            } else {
                format!(
                    "step {}/{} is open without 'fim' and is not idempotent: revert it",
                    e.phase, e.step
                )
            },
        ),
        None => (
            json!({"fase": null, "passo": null, "comando": null}),
            "no open step".to_string(),
        ),
    };
    let body = json!({
        "slug": slug,
        "aberto": aberto,
        "retomar": retomar,
        "motivo": motivo,
        "interrompido": interrupted,
        "historico_n": entries.len(),
    });
    (body, rc, extra)
}

pub(crate) fn estado(root: &Path, slug: &str, sp: Option<&Path>) -> Reply {
    if let Err(r) = ensure_known(root, slug) {
        return r;
    }
    let (body, rc, extra) = contract(root, slug, sp);
    (format!("{}\n", dumps(&body, false)), extra, rc)
}

fn split_step(name: &str) -> (Option<&str>, &str) {
    match name.split_once('/') {
        Some((p, s)) if !p.is_empty() && !s.is_empty() => (Some(p), s),
        _ => (None, name),
    }
}

fn context_phase(root: &Path, slug: &str, sp: Option<&Path>) -> Option<String> {
    let entries = read_entries(&paths(root, slug).1);
    if let Some(e) = entries.last() {
        return Some(e.phase.clone());
    }
    let path = sp.map(Path::to_path_buf).or_else(|| {
        crate::sp_find::collect_with_central(root)
            .into_iter()
            .find(|s| s.slug == slug)
            .map(|s| s.path)
    })?;
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .take(40)
        .find_map(|l| l.strip_prefix("phase:").map(|v| v.trim().to_lowercase()))
        .filter(|v| !v.is_empty() && v != "sp")
}

pub(crate) fn passo(
    root: &Path,
    slug: &str,
    name: &str,
    explicit_phase: Option<&str>,
    idempotent: bool,
    sp: Option<&Path>,
    commit_dir: Option<&Path>,
) -> Reply {
    let usage = "kf sp-journal passo <fase>/<passo> [--slug S]";
    if name.is_empty() {
        return fail(2, "step name is required", usage);
    }
    let (inline_phase, step) = split_step(name);
    let phase = match inline_phase
        .map(str::to_string)
        .or_else(|| explicit_phase.filter(|p| !p.is_empty()).map(str::to_string))
        .or_else(|| context_phase(root, slug, sp))
    {
        Some(p) => p,
        None => {
            return fail(
                2,
                "phase unknown: no previous event and no SP phase; give <fase>/<passo>",
                usage,
            )
        }
    };
    let entries = read_entries(&paths(root, slug).1);
    let previous: Vec<(String, String)> = open_entries(&entries)
        .iter()
        .map(|e| (e.phase.clone(), e.step.clone()))
        .collect();
    let normalised = crate::phases::normalise_phase(&phase);
    for (p, s) in &previous {
        if !(*p == normalised && s == step) {
            if let Err(e) = finish(root, slug, p, s) {
                return (String::new(), format!("{e}\n"), 1);
            }
        }
    }
    match begin_com(root, slug, &phase, step, idempotent, sp, commit_dir) {
        Ok(()) => (
            format!(
                "{}\n",
                dumps(
                    &json!({"slug": slug, "aberto": {"fase": normalised, "passo": step}, "fechados": previous.iter().map(|(p, s)| format!("{p}/{s}")).collect::<Vec<_>>()}),
                    false
                )
            ),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), format!("{e}\n"), 1),
    }
}

pub(crate) fn fim(root: &Path, slug: &str) -> Reply {
    let entries = read_entries(&paths(root, slug).1);
    let open: Vec<(String, String)> = open_entries(&entries)
        .iter()
        .map(|e| (e.phase.clone(), e.step.clone()))
        .collect();
    let Some((phase, step)) = open.last().cloned() else {
        return fail(
            3,
            "no open step to close",
            "kf sp-journal passo <fase>/<passo>",
        );
    };
    match finish(root, slug, &phase, &step) {
        Ok(()) => (
            format!(
                "{}\n",
                dumps(
                    &json!({"slug": slug, "fechado": {"fase": phase, "passo": step}}),
                    false
                )
            ),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), format!("{e}\n"), 1),
    }
}

fn state_dirs_for(root: &Path) -> Vec<PathBuf> {
    kf_disco::state_dirs(root)
}

fn journal_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for dir in state_dirs_for(root) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(slug) = name.strip_suffix(".journal.jsonl") {
                if !out.iter().any(|(s, _)| s == slug) {
                    out.push((slug.to_string(), e.path()));
                }
            }
        }
    }
    out.sort();
    out
}

pub(crate) fn lista(root: &Path) -> Reply {
    let now = Utc::now();
    let mut out = String::new();
    for (slug, path) in journal_files(root) {
        let entries = read_entries(&path);
        let open = open_entries(&entries);
        let Some(last) = open.last() else {
            continue;
        };
        let age = last
            .ts
            .map_or(Value::Null, |t| json!((now - t).num_seconds().max(0)));
        let alive = last.pid.is_some_and(kf_disco::pid_vivo);
        let line = json!({
            "slug": slug,
            "passo": format!("{}/{}", last.phase, last.step),
            "idade_s": age,
            "pid_vivo": alive,
        });
        out.push_str(&dumps(&line, false));
        out.push('\n');
    }
    (out, String::new(), 0)
}

pub(crate) fn ver(root: &Path, slug: &str, n: &str) -> Reply {
    let usage = "kf sp-journal ver [-n N] [--slug S]";
    let Ok(n) = n.parse::<usize>() else {
        return fail(2, &format!("-n expects a number, got '{n}'"), usage);
    };
    if let Err(r) = ensure_known(root, slug) {
        return r;
    }
    let entries = read_entries(&paths(root, slug).1);
    let skip = entries.len().saturating_sub(n);
    let mut out = String::new();
    for e in entries.iter().skip(skip) {
        out.push_str(&format!(
            "{} {} {}/{}\n",
            e.ts_text, e.event, e.phase, e.step
        ));
    }
    (out, String::new(), 0)
}

pub(crate) fn limpar(root: &Path, apply: bool) -> Reply {
    let sps = crate::sp_find::collect_with_central(root);
    let mut out = String::new();
    let mut count = 0;
    for (slug, journal) in journal_files(root) {
        let done = sps.iter().any(|s| s.slug == slug && s.status == "Done");
        if !done {
            continue;
        }
        count += 1;
        let state_file = journal.with_file_name(format!("{slug}.json"));
        if apply {
            let _ = std::fs::remove_file(&journal);
            let _ = std::fs::remove_file(&state_file);
            out.push_str(&format!("removed {slug}\n"));
        } else {
            out.push_str(&format!("would remove {slug}\n"));
        }
    }
    if count == 0 {
        out.push_str("nothing to clean\n");
    } else if !apply {
        out.push_str("dry-run: use --aplicar to delete\n");
    }
    (out, String::new(), 0)
}

pub(crate) fn command_help(command: &str) -> Option<&'static str> {
    Some(match command {
        "passo" => "kf sp-journal passo <fase>/<passo> [--slug S]\n  Opens a step and closes the previously open one. Phase comes from <fase>/<passo>, the last event or the SP.\n  e.g. kf sp-journal passo da/p1\n",
        "fim" => "kf sp-journal fim [--slug S]\n  Closes the open step. rc 3 when none is open. Legacy: fim --fase F --passo P.\n  e.g. kf sp-journal fim\n",
        "inicio" => "kf sp-journal inicio --fase F --passo P [--slug S] [--nao-idempotente]\n  Alias of passo kept for old journals and skills.\n",
        "estado" => "kf sp-journal estado [--slug S] [--legacy]\n  Fixed keys: slug, aberto{fase,passo,desde}, retomar{fase,passo,comando}, motivo, interrompido, historico_n.\n  Run retomar.comando to continue. rc 3 unknown slug, rc 4 corrupt state (run reconstruir).\n",
        "lista" => "kf sp-journal lista\n  One JSON line per SP with an open step: slug, passo, idade_s, pid_vivo.\n",
        "ver" => "kf sp-journal ver [-n N] [--slug S]\n  Last N events (default 10), one per line.\n",
        "hold" => "kf sp-journal hold --slug S\n  Test helper: opens a step and keeps the process alive 60 s to exercise signal handling.\n",
        "revertido" => "kf sp-journal revertido --fase F --passo P [--slug S]\n  Use after undoing the side effects of a non-idempotent open step.\n",
        "done" => "kf sp-journal done --fase F --evidencia E [--slug S]\n  Records a phase that has no proving command (entender, dr, grill, plano, dp, fazer, da, docs, report, reflect). review needs E = verdict JSON with APROVADO.\n",
        "skip" => "kf sp-journal skip --fase F --motivo M [--passo P] [--slug S]\n  Marks a phase as skipped with a reason.\n",
        "reconstruir" => "kf sp-journal reconstruir [--slug S] [--sp FILE]\n  Rebuilds state from git and the SP frontmatter after rc 4.\n",
        "limpar" => "kf sp-journal limpar [--aplicar]\n  Removes journals of SPs in Done; dry-run unless --aplicar.\n",
        _ => return None,
    })
}
