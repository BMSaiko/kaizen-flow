use std::collections::HashSet;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use kf_core::pending_handoff;
use kf_sp::sp_cache as cache;
use kf_sp::sp_list::{collect, Sp};
use serde_json::Value;

use crate::cli;
use crate::json::Json;
use crate::loop_state as ls;
use crate::root;
use crate::sp_loop::{self as lp, Next, Phase, Selection, State};
use crate::time;

pub const USAGE: &str = "usage: kf sp-loop {start|next|fail|unblock|status|resume|stop|add|check|list|finish|tick-arm|tick-check|wait} ...\n  start (--sps a,b,c | --program <slug> | --count N) [--max-attempts N]\n  next | status | resume | stop | check\n  fail <slug> [--reason <text>] [--block]\n  unblock <slug>\n  add <slug>[,<slug>...] | add --sps a,b\n  finish\n  list\n  tick-check (one line: 'active' or 'closed; tick dropped'; rc 0; rearm only on active)\n  wait --delay N (arm a wakeup marker; check stays silent until it expires)\n  tick-arm --harness pi|claude [--delay N] [--dry-run] (pi: KF_PI_TICK_CMD or herdr pane default)\ncommon flags: --id <name> (default: default) --root <sp root> --state-dir <dir> --report-dir <dir>";

const DEFAULT_TICK_DELAY: i64 = 60;
const DEFAULT_PI_TICK_CMD: &str = "herdr pane run \"$HERDR_PANE_ID\" \"{prompt}\"";
const LOOP_WINDOW_SECONDS: i64 = 12 * 3600;

const VALUE_FLAGS: [&str; 11] = [
    "--id",
    "--harness",
    "--delay",
    "--sps",
    "--program",
    "--count",
    "--max-attempts",
    "--reason",
    "--root",
    "--state-dir",
    "--report-dir",
];

fn fail(msg: &str) -> u8 {
    eprintln!("error: {msg}");
    1
}

fn positionals(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if VALUE_FLAGS.contains(&a.as_str()) {
            skip = true;
        } else if !a.starts_with("--") {
            out.push(a.clone());
        }
    }
    out
}

fn state_dir(args: &[String]) -> PathBuf {
    let id = cli::valor(args, "--id").unwrap_or_else(|| lp::DEFAULT_ID.to_string());
    cli::valor(args, "--state-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| loop_dir(&id))
}

fn local_dir() -> PathBuf {
    kf_disco::state_local(&root::vault_root())
}

fn loop_dir(id: &str) -> PathBuf {
    let global = kf_disco::state_global();
    let local = local_dir();
    if !lp::state_file(&global, id).exists() && lp::state_file(&local, id).exists() {
        local
    } else {
        global
    }
}

fn state_dirs(args: &[String]) -> Vec<PathBuf> {
    if let Some(dir) = cli::valor(args, "--state-dir") {
        return vec![PathBuf::from(dir)];
    }
    let mut dirs = vec![kf_disco::state_global()];
    let local = local_dir();
    if local.is_dir() && !dirs.contains(&local) {
        dirs.push(local);
    }
    dirs
}

fn all_loops(args: &[String]) -> Vec<(PathBuf, String)> {
    let mut seen = HashSet::new();
    state_dirs(args)
        .into_iter()
        .flat_map(|dir| {
            lp::list_ids(&dir)
                .into_iter()
                .map(move |id| (dir.clone(), id))
        })
        .filter(|(_, id)| seen.insert(id.clone()))
        .collect()
}

fn report_dir(args: &[String]) -> PathBuf {
    cli::valor(args, "--report-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            root::vault_root()
                .join("knowledge")
                .join("infra")
                .join("reports")
                .join("sp-loop")
        })
}

fn git_ok(dir: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn clean_entry_worktrees(root: &Path, slugs: &[String]) -> Vec<(String, String)> {
    slugs
        .iter()
        .map(|slug| clean_one_worktree(root, slug))
        .collect()
}

fn clean_one_worktree(root: &Path, slug: &str) -> (String, String) {
    let kept = |reason: &str| (slug.to_string(), format!("kept: {reason}"));
    let Ok(Some(wt)) = kf_wt::sb_worktree::worktree_for_slug(root, slug) else {
        return (slug.to_string(), "none".to_string());
    };
    let dirty = git_ok(&wt, &["status", "--porcelain"])
        .map(|s| !s.is_empty())
        .unwrap_or(true);
    if dirty {
        return kept("dirty");
    }
    let Some(branch) = git_ok(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]) else {
        return kept("unknown branch");
    };
    let merged = kf_wt::sb_worktree::main_worktree(root)
        .and_then(|main| {
            git_ok(&main, &["merge-base", "--is-ancestor", &branch, "HEAD"]).map(|_| true)
        })
        .unwrap_or(false);
    if !merged {
        return kept("not merged");
    }
    match git_ok(root, &["worktree", "remove", &wt.to_string_lossy()]) {
        Some(_) => {
            let _ = git_ok(root, &["branch", "-D", &branch]);
            (slug.to_string(), "removed".to_string())
        }
        None => kept("remove failed"),
    }
}

fn close_entry_panels(
    root: &Path,
    slugs: &[String],
    close: &mut dyn FnMut(&str, &str, &str) -> bool,
) -> Vec<String> {
    let entries = kf_sp::pane_names::list(None, Some(root)).unwrap_or_default();
    let current = kf_orq::pane_backend::current_pane(&|k| std::env::var(k).ok()).map(|(_, id)| id);
    let mut closed = Vec::new();
    for v in &entries {
        let slug = v.get("slug").and_then(Value::as_str).unwrap_or("");
        if !slugs.iter().any(|s| s == slug) {
            continue;
        }
        let name = v.get("nome").and_then(Value::as_str).unwrap_or("");
        let pane = v.get("pane").and_then(Value::as_str).unwrap_or("");
        let backend = v.get("backend").and_then(Value::as_str).unwrap_or("");
        if current
            .as_deref()
            .is_some_and(|c| !c.is_empty() && c == pane)
        {
            continue;
        }
        if close(name, pane, backend) {
            let _ = kf_sp::pane_names::remove(name, Some(root));
            closed.push(name.to_string());
        }
    }
    closed
}

fn close_panel_real(_name: &str, pane: &str, backend: &str) -> bool {
    use std::rc::Rc;
    use std::time::Duration;
    let runner = Rc::new(kf_orq::pane_backend::SystemRunner::new(
        Duration::from_secs(10),
    ));
    let opts = kf_orq::pane_backend::HerdrOptions {
        max_panes: 3,
        workspace_per_project: true,
    };
    kf_orq::pane_backend::by_name(backend, runner, None, opts)
        .ok()
        .and_then(|b| b.close(pane).ok())
        .unwrap_or(false)
}

fn load_sps(args: &[String]) -> Vec<Sp> {
    let cache = cache_dir(args);
    cache::prune_orphans(&cache);
    let base = kf_sp::sp_resolve::central_sps_cached(&cache);
    if cli::valor(args, "--root").is_some() {
        return base;
    }
    let repo = root::vault_root();
    let main_root = kf_sp::sp_report::sp_root_of(&repo);
    let Ok(rel) = main_root.strip_prefix(&repo).map(Path::to_path_buf) else {
        return base;
    };
    let main_rel = repo.join(&rel);
    let jobs: Vec<PathBuf> = kf_sp::sp_preflight::worktrees(&repo)
        .into_iter()
        .filter(|wt| {
            wt.branch
                .as_deref()
                .is_some_and(|b| b.starts_with("agent/"))
        })
        .map(|wt| PathBuf::from(wt.path).join(&rel))
        .filter(|path| path != &main_rel && path.is_dir())
        .collect();
    let cache = cache_dir(args);
    let (tx, rx) = std::sync::mpsc::channel();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(jobs.len().max(1));
    let chunk = jobs.len().div_ceil(workers).max(1);
    std::thread::scope(|s| {
        for chunk in jobs.chunks(chunk) {
            let tx = tx.clone();
            let cache = cache.clone();
            s.spawn(move || {
                let mut warnings = String::new();
                for path in chunk {
                    for sp in collect_worktree(&cache, path, &mut warnings) {
                        let _ = tx.send(sp);
                    }
                }
            });
        }
        drop(tx);
    });
    merge_worktree_sps(base, rx.into_iter().collect())
}

fn cache_dir(args: &[String]) -> PathBuf {
    state_dir(args).join("cache")
}

#[cfg(test)]
fn cache_file(dir: &Path, path: &Path) -> PathBuf {
    cache::cache_file(dir, path)
}

fn collect_worktree(cache: &Path, path: &Path, avisos: &mut String) -> Vec<Sp> {
    let Some(hash) = cache::listing_hash(path) else {
        return collect(path, true, avisos);
    };
    let file = cache::cache_file(cache, path);
    if let Ok(texto) = fs::read_to_string(&file) {
        if let Some((h, _, sps, w)) = cache::cache_parse(&texto) {
            if h == hash {
                *avisos = w;
                return sps;
            }
        }
    }
    let mut warnings = String::new();
    let sps = collect(path, true, &mut warnings);
    cache::write_cache(cache, path, hash, &warnings, &sps);
    *avisos = warnings;
    sps
}

fn status_rank(status: &str) -> u8 {
    match status {
        "Done" => 3,
        "Doing" => 2,
        _ => 1,
    }
}

fn merge_worktree_sps(mut base: Vec<Sp>, extra: Vec<Sp>) -> Vec<Sp> {
    for sp in extra {
        match base.iter().position(|b| b.slug == sp.slug) {
            Some(i) => {
                if status_rank(&sp.status) > status_rank(&base[i].status) {
                    base[i] = sp;
                }
            }
            None => base.push(sp),
        }
    }
    base
}

fn loop_id(args: &[String]) -> Result<String, String> {
    let id = cli::valor(args, "--id").unwrap_or_else(|| lp::DEFAULT_ID.to_string());
    if !lp::valid_id(&id) {
        return Err(format!(
            "invalid --id '{id}': use lowercase letters, digits and '-' (max 32)"
        ));
    }
    Ok(id)
}

fn arm_guard(id: &str) {
    let key = lp::loop_key(id);
    let now = time::agora();
    let mut end = now + LOOP_WINDOW_SECONDS;
    let mut fields = Vec::new();
    if let Some(data) = crate::loops::get_state(&key, None, now) {
        for name in ["perm", "acao", "alvos"] {
            if let Some(value) = data.get(name) {
                fields.push((name, value.clone()));
            }
        }
        if !fields.is_empty() {
            if let Some(Json::Int(current)) = data.get("fim") {
                end = *current;
            }
        }
    }
    fields.extend(ls::env_owner());
    let _ = ls::set_state(&key, end, None, &fields);
}

fn current_session() -> Option<String> {
    crate::loops::session_id()
}

fn has_guard(id: &str) -> bool {
    crate::loops::get_state(&lp::loop_key(id), None, time::agora()).is_some()
}

fn foreign_owner(id: &str) -> bool {
    let sid = current_session();
    match crate::loops::get_state(&lp::loop_key(id), None, time::agora()) {
        Some(data) => {
            !crate::loops::ownerless(&data) && !crate::loops::e_dono(&data, sid.as_deref(), None)
        }
        None => false,
    }
}

fn owns_guard(id: &str) -> bool {
    let sid = current_session();
    match crate::loops::get_state(&lp::loop_key(id), None, time::agora()) {
        Some(data) => {
            crate::loops::ownerless(&data) || crate::loops::e_dono(&data, sid.as_deref(), None)
        }
        None => false,
    }
}

fn release_guard(id: &str) {
    let _ = ls::clear(&lp::loop_key(id), None);
}

fn tick_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("sp-loop.{id}.tick"))
}

pub fn note_merged(dir: &Path, slug: &str, pr: &str) -> usize {
    let mut touched = 0;
    for id in lp::list_ids(dir) {
        let Ok(Some(mut state)) = lp::load(dir, &id) else {
            continue;
        };
        let mut changed = false;
        for e in state.entries.iter_mut().filter(|e| e.slug == slug) {
            if e.blocked.is_some() {
                e.blocked = Some(format!(
                    "PR {pr} merged; close with `kf sp-fechar {slug} --auto-evidencia`"
                ));
                changed = true;
            }
        }
        if changed && lp::save(dir, &id, &state).is_ok() {
            touched += 1;
        }
    }
    touched
}

pub fn note_merged_default(slug: &str, pr: &str) -> usize {
    state_dirs(&[])
        .iter()
        .map(|dir| note_merged(dir, slug, pr))
        .sum()
}

fn wake_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("sp-loop.{id}.wake"))
}

fn arm_wake(dir: &Path, id: &str, delay: i64) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot arm wakeup: {e}"))?;
    let at = time::agora() + delay;
    fs::write(wake_file(dir, id), at.to_string()).map_err(|e| format!("cannot arm wakeup: {e}"))
}

fn wake_remaining(dir: &Path, id: &str) -> Option<i64> {
    let text = fs::read_to_string(wake_file(dir, id)).ok()?;
    let at: i64 = text.trim().parse().ok()?;
    let left = at - time::agora();
    (left > 0).then_some(left)
}

fn heartbeat_claims(dir: &Path, id: &str) {
    let owner = lp::loop_key(id);
    let Ok(Some(state)) = lp::load(dir, id) else {
        return;
    };
    for e in &state.entries {
        let repo = claim_repo(&e.slug);
        if ls::lock_owner(&repo, None).as_deref() == Some(owner.as_str()) {
            let _ = ls::heartbeat(&owner, &repo, None, time::agora());
        }
    }
}

fn wait_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    let dir = state_dir(args);
    let delay: i64 = cli::valor(args, "--delay")
        .ok_or("wait needs --delay N")?
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or("--delay needs an integer >= 1")?;
    arm_wake(&dir, &id, delay)?;
    heartbeat_claims(&dir, &id);
    println!("sp-loop {id}: wakeup armed for {delay}s");
    Ok(0)
}

fn cancel_tick(dir: &Path, id: &str) {
    let path = tick_file(dir, id);
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            let _ = std::process::Command::new("kill")
                .arg(pid.to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    let _ = fs::remove_file(path);
}

fn tick_active(dir: &Path, id: &str) -> bool {
    match lp::load(dir, id) {
        Ok(Some(state)) => {
            state.phase == Phase::Running
                && ls::get_state(&lp::loop_key(id), None, time::agora()).is_some()
        }
        _ => false,
    }
}

fn tick_check_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    if tick_active(&dir, &id) {
        println!("sp-loop {id} active");
    } else {
        cancel_tick(&dir, &id);
        println!("sp-loop {id} closed; tick dropped");
    }
    Ok(0)
}

fn claim_repo(slug: &str) -> String {
    format!("sp-{slug}")
}

fn claim(id: &str, slug: &str) -> bool {
    ls::lock(&lp::loop_key(id), &claim_repo(slug), None, time::agora()).unwrap_or(false)
}

fn unclaim(id: &str, slug: &str) {
    let _ = ls::unlock(&lp::loop_key(id), &claim_repo(slug), None);
}

fn release_claims(id: &str, state: &State, sps: &[Sp]) {
    let running = state.phase == Phase::Running;
    let views = lp::views(state, sps);
    for (e, v) in state.entries.iter().zip(&views) {
        if !running || v.done {
            unclaim(id, &e.slug);
        }
    }
}

fn others_slugs(args: &[String], id: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for (dir, other) in all_loops(args) {
        if other == id {
            continue;
        }
        if let Ok(Some(st)) = lp::load(&dir, &other) {
            if st.phase == Phase::Running {
                out.extend(st.entries.into_iter().map(|e| e.slug));
            }
        }
    }
    out
}

fn settle_claimed(id: &str, state: &mut State, sps: &[Sp]) -> Next {
    let mut c = |slug: &str| claim(id, slug);
    lp::settle_with(state, sps, &mut c)
}

fn parse_selection(args: &[String]) -> Result<Selection, String> {
    let sps = cli::valor(args, "--sps");
    let program = cli::valor(args, "--program");
    let count = cli::valor(args, "--count");
    let given = [sps.is_some(), program.is_some(), count.is_some()]
        .iter()
        .filter(|b| **b)
        .count();
    if given != 1 {
        return Err("give exactly one of --sps, --program, --count".to_string());
    }
    if let Some(s) = sps {
        return Ok(Selection::Slugs(
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
        ));
    }
    if let Some(p) = program {
        return Ok(Selection::Program(p));
    }
    let n: usize = count
        .unwrap_or_default()
        .parse()
        .map_err(|_| "--count needs a positive integer".to_string())?;
    Ok(Selection::Count(n))
}

fn load_state(args: &[String], dir: &Path, id: &str) -> Result<State, String> {
    lp::load(dir, id)?.ok_or_else(|| {
        let report = report_dir(args).join(format!("{id}.md"));
        if report.is_file() {
            format!("sp-loop '{id}' is closed; report at {}", report.display())
        } else {
            format!("sp-loop '{id}' has no state; start one with `kf sp-loop start --id {id}`")
        }
    })
}

fn finish_core(
    args: &[String],
    dir: &Path,
    id: &str,
    state: &mut State,
    sps: &[Sp],
) -> Result<u8, String> {
    let vs = lp::views(state, sps);
    let slugs: Vec<String> = state.entries.iter().map(|e| e.slug.clone()).collect();
    let vault = root::vault_root();
    let worktrees = clean_entry_worktrees(&vault, &slugs);
    let panels = close_entry_panels(&vault, &slugs, &mut close_panel_real);
    let report = lp::render_report(id, state, &vs, time::agora(), &worktrees, &panels);
    let out_dir = report_dir(args);
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    let path = out_dir.join(format!("{id}.md"));
    fs::write(&path, report).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let _ = fs::remove_file(lp::state_file(dir, id));
    cancel_tick(dir, id);
    state.phase = Phase::Done;
    release_claims(id, state, sps);
    release_guard(id);
    pending_handoff::clear(&crate::loops::base_dir(None), &lp::loop_key(id));
    let done = vs.iter().filter(|v| v.done).count();
    let blocked = vs.iter().filter(|v| v.blocked.is_some()).count();
    let summary = format!(
        "{done}/{} SPs done, {blocked} blocked; report at {}",
        vs.len(),
        path.display()
    );
    print!("{}", lp::render_status(state, sps));
    eprintln!("sp-loop {id} done: {summary}");
    Ok(0)
}

fn finish_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let Some(mut state) = lp::load(&dir, &id)? else {
        println!("sp-loop {id} closed");
        return Ok(0);
    };
    let sps = load_sps(args);
    if !lp::all_settled(&lp::views(&state, &sps)) {
        return Err(format!(
            "sp-loop '{id}' is not settled; every SP must be Done or blocked"
        ));
    }
    finish_core(args, &dir, &id, &mut state, &sps)
}

fn print_next(n: &Next) -> u8 {
    match n {
        Next::Run(slug) => {
            println!("RUN {slug}");
            0
        }
        Next::Complete => {
            println!("COMPLETE");
            0
        }
        Next::Stuck(r) => {
            println!("STUCK {r}");
            3
        }
        Next::Busy(r) => {
            println!("BUSY {r}");
            4
        }
    }
}

fn finish_if_settled(id: &str, state: &State, sps: &[Sp]) {
    release_claims(id, state, sps);
    match state.phase {
        Phase::Running if has_guard(id) => arm_guard(id),
        Phase::Running | Phase::Stuck => {}
        _ => release_guard(id),
    }
}

fn start(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    if let Some(existing) = lp::load(&dir, &id)? {
        if existing.phase == Phase::Running {
            return Err(format!(
                "sp-loop '{id}' is already running; use `status`, `resume` or `stop`"
            ));
        }
    }
    let selection = parse_selection(args)?;
    let max = match cli::valor(args, "--max-attempts") {
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or("--max-attempts needs an integer >= 1")?,
        None => lp::DEFAULT_MAX_ATTEMPTS,
    };
    let sps = load_sps(args);
    let picked = lp::select_with(&sps, &selection, &others_slugs(args, &id))?;
    for (program, child) in lp::unseen_children(&sps, &picked) {
        eprintln!("warning: {program} lists child {child}, which has no SP file");
    }
    let mut state = lp::new_state(&sps, &picked, max, time::agora());
    state.ordered = matches!(selection, Selection::Program(_));
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    if let Next::Run(slug) = &n {
        start_sp(&sps, slug);
    }
    Ok(print_next(&n))
}

fn next_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(args, &dir, &id)?;
    if state.phase == Phase::Stopped {
        return Err("sp-loop is stopped; use `resume`".into());
    }
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    if let Next::Run(slug) = &n {
        if let Some(msg) = cuts_preflight(&sps, slug) {
            unclaim(&id, slug);
            return Err(msg);
        }
    }
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    if let Next::Run(slug) = &n {
        start_sp(&sps, slug);
    }
    Ok(print_next(&n))
}

fn start_sp(sps: &[Sp], slug: &str) {
    let Some(sp) = sps.iter().find(|s| s.slug == slug && s.status == "TODO") else {
        return;
    };
    let central = kf_sp::sp_resolve::central_sps();
    let Some(path) = central
        .iter()
        .find(|s| s.slug == sp.slug && s.project == sp.project)
        .map(|s| &s.path)
    else {
        eprintln!("warning: {slug} not moved to Doing: no SP file in the central folder");
        return;
    };
    let pending = fs::read_to_string(path)
        .ok()
        .and_then(|t| kf_sp::frontmatter::parse(&t).ok())
        .is_none_or(|fm| {
            kf_sp::sp_approval::pending(fm.texto("date"), fm.texto("aprovado"), fm.texto("origem"))
        });
    if pending {
        eprintln!(
            "warning: {slug} not moved to Doing: not approved (kf sp-aprovar {slug} --verificar)"
        );
        return;
    }
    let args = [slug, "--start", "--project", &sp.project].map(String::from);
    let (output, error, rc) = kf_orq::sp_move::run(&args);
    if rc != 0 {
        let reason = if error.trim().is_empty() {
            output
        } else {
            error
        };
        eprintln!("warning: {slug} not moved to Doing: {}", reason.trim());
    }
}

fn cuts_preflight(sps: &[Sp], slug: &str) -> Option<String> {
    let sp = sps.iter().find(|s| s.slug == slug)?;
    let text = std::fs::read_to_string(&sp.path).ok()?;
    let dirs = kf_sp::plan_cuts::plan_dirs_for(&root::vault_root(), slug);
    let gap = kf_sp::plan_cuts::cuts_gap(&text, &dirs, slug)?;
    if gap.blocking {
        return Some(gap.detailed());
    }
    eprintln!("warning: {}", gap.detailed());
    None
}

fn fail_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let slug = pos.first().ok_or("fail needs a slug")?;
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(args, &dir, &id)?;
    let reason = cli::valor(args, "--reason").unwrap_or_default();
    let explicit = cli::tem(args, "--block");
    let blocked = lp::record_failure(&mut state, slug, &reason, explicit)?;
    unclaim(&id, slug);
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    println!(
        "{slug}: failure recorded{}",
        if blocked { " (blocked)" } else { "" }
    );
    if lp::all_settled(&lp::views(&state, &sps)) && !matches!(n, Next::Stuck(_)) {
        return finish_core(args, &dir, &id, &mut state, &sps);
    }
    if let Next::Stuck(r) = &n {
        let attempts = state
            .entries
            .iter()
            .find(|e| e.slug == *slug)
            .map(|e| e.attempts)
            .unwrap_or(0);
        if blocked && !explicit && attempts == 1 {
            println!("STUCK {r}");
            return Ok(0);
        }
    }
    Ok(print_next(&n))
}

fn unblock_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let slug = pos.first().ok_or("unblock needs a slug")?;
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(args, &dir, &id)?;
    lp::unblock(&mut state, slug)?;
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    Ok(print_next(&n))
}

fn status_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    let state = load_state(args, &state_dir(args), &id)?;
    let sps = load_sps(args);
    print!("{}", lp::render_status(&state, &sps));
    Ok(0)
}

fn resume_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    pending_handoff::clear(&crate::loops::base_dir(None), &lp::loop_key(&id));
    let dir = state_dir(args);
    lp::clean_orphan_tmp(&dir, &id);
    let mut state = load_state(args, &dir, &id)?;
    if matches!(state.phase, Phase::Stopped | Phase::Stuck) {
        state.phase = Phase::Running;
        state.reason.clear();
        state.idle_blocks = 0;
    }
    state.last_progress = time::agora();
    let sps = load_sps(args);
    arm_guard(&id);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn stop_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(args, &dir, &id)?;
    let sps = load_sps(args);
    if state.phase == Phase::Running {
        let mut probe = state.clone();
        lp::settle_with(&mut probe, &sps, &mut |_| false);
        if probe.phase == Phase::Complete {
            state = probe;
        }
    }
    if state.phase == Phase::Running {
        state.phase = Phase::Stopped;
        state.reason = "stopped by user".to_string();
    }
    lp::save(&dir, &id, &state)?;
    release_claims(&id, &state, &sps);
    release_guard(&id);
    cancel_tick(&dir, &id);
    println!("sp-loop {}", state.phase.as_str());
    Ok(0)
}

fn add_cmd(args: &[String]) -> Result<u8, String> {
    let raw = cli::valor(args, "--sps")
        .or_else(|| positionals(args).first().cloned())
        .ok_or("add needs one or more slugs")?;
    let slugs: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(args, &dir, &id)?;
    let sps = load_sps(args);
    lp::add_entries_with(&mut state, &sps, &slugs, &others_slugs(args, &id))?;
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn check_ids(args: &[String]) -> Result<Vec<(PathBuf, String)>, String> {
    if cli::valor(args, "--id").is_some() {
        return Ok(vec![(state_dir(args), loop_id(args)?)]);
    }
    let all = all_loops(args);
    let single = all.len() <= 1;
    Ok(all
        .into_iter()
        .filter(|(_, i)| {
            if single {
                !foreign_owner(i)
            } else {
                owns_guard(i)
            }
        })
        .collect())
}

fn check_cmd(args: &[String]) -> Result<u8, String> {
    let hook = stop_hook_input();
    for (dir, id) in check_ids(args)? {
        let rc = check_one(args, &dir, &id, &hook)?;
        if rc != 0 {
            return Ok(rc);
        }
    }
    Ok(0)
}

fn stop_hook_input() -> Value {
    if std::io::stdin().is_terminal() {
        return Value::Null;
    }
    serde_json::from_slice(&crate::stdin::read_bounded()).unwrap_or(Value::Null)
}

fn tick_prompt_for(prompt: &str, id: &str) -> bool {
    if !prompt.contains("/sp-loop") {
        return false;
    }
    let mut words = prompt.split_whitespace();
    match words.find(|w| *w == "--id") {
        Some(_) => words.next() == Some(id),
        None => id == lp::DEFAULT_ID,
    }
}

fn pending_work(hook: &Value, id: &str) -> Option<&'static str> {
    let items = |name: &str| hook[name].as_array().into_iter().flatten();
    if items("background_tasks").any(|t| t["status"] == "running") {
        return Some("background task running");
    }
    if items("session_crons").any(|c| c["prompt"].as_str().is_some_and(|p| tick_prompt_for(p, id)))
    {
        return Some("tick already scheduled");
    }
    None
}

fn check_one(args: &[String], dir: &Path, id: &str, hook: &Value) -> Result<u8, String> {
    let Some(mut state) = lp::load(dir, id)? else {
        return Ok(0);
    };
    if foreign_owner(id) {
        return Ok(0);
    }
    let sps = load_sps(args);
    if lp::all_settled(&lp::views(&state, &sps)) {
        return finish_core(args, dir, id, &mut state, &sps);
    }
    if state.phase != Phase::Running {
        eprintln!(
            "sp-loop {id} {}: {}; run `kf sp-loop resume --id {id}` to continue",
            state.phase.as_str(),
            state.reason
        );
        return Ok(0);
    }
    if !has_guard(id) {
        return Ok(0);
    }
    let key = lp::loop_key(id);
    let loops_dir = crate::loops::base_dir(None);
    match pending_handoff::status(&loops_dir, &key, time::agora() as f64) {
        pending_handoff::Status::Recent(_) => {
            eprintln!("sp-loop {id}: handoff pending, waiting for /new");
            return Ok(0);
        }
        pending_handoff::Status::Expired(_) => {
            pending_handoff::clear(&loops_dir, &key);
            eprintln!("sp-loop {id}: handoff not consumed, no /new arrived; redo the handoff or continue the loop");
        }
        pending_handoff::Status::Unreadable(path) => {
            pending_handoff::clear(&loops_dir, &key);
            eprintln!(
                "sp-loop {id}: handoff marker unreadable ({path}); removed, continuing the loop"
            );
        }
        pending_handoff::Status::Future(file) => {
            pending_handoff::clear(&loops_dir, &key);
            eprintln!("sp-loop {id}: handoff marker timestamp is in the future ({file}); removed, continuing the loop");
        }
        pending_handoff::Status::None => {}
    }
    if let Some(left) = wake_remaining(dir, id) {
        eprintln!("sp-loop {id}: wakeup armed, {left}s left; not asking for the michi");
        return Ok(0);
    }
    if let Some(why) = pending_work(hook, id) {
        eprintln!("sp-loop {id}: {why}; not asking for the michi");
        return Ok(0);
    }
    let now = time::agora();
    let done = lp::done_count(&state, &sps);
    if done != state.last_done {
        state.last_done = done;
        state.idle_blocks = 0;
        state.last_progress = now;
    }
    if let Some(reason) = lp::stalled(&state, now, lp::stall_limit()).or_else(|| {
        let limite = kf_painel::limite_s();
        let v = lp::views(&state, &sps)
            .into_iter()
            .find(|v| !v.done && v.blocked.is_none() && !v.missing)?;
        if kf_painel::parado(
            &v.slug,
            cli::valor(args, "--root").as_deref(),
            None,
            now,
            limite,
        ) {
            Some(format!(
                "panel stopped: no heartbeat, git or file activity for {} (limit {}s)",
                v.slug, limite
            ))
        } else {
            None
        }
    }) {
        state.phase = Phase::Stuck;
        state.reason = reason.clone();
        lp::save(dir, id, &state)?;
        finish_if_settled(id, &state, &sps);
        eprintln!("sp-loop {id} {reason}; run `kf sp-loop resume --id {id}` to continue");
        return Ok(0);
    }
    let n = settle_claimed(id, &mut state, &sps);
    match n {
        Next::Run(slug) => {
            state.idle_blocks += 1;
            if state.idle_blocks >= lp::MAX_IDLE_BLOCKS {
                state.phase = Phase::Stuck;
                state.reason = format!(
                    "no progress after {} stop attempts (next was {slug})",
                    lp::MAX_IDLE_BLOCKS
                );
                lp::save(dir, id, &state)?;
                finish_if_settled(id, &state, &sps);
                eprintln!("sp-loop {id} stuck: {}", state.reason);
                return Ok(0);
            }
            lp::save(dir, id, &state)?;
            finish_if_settled(id, &state, &sps);
            if lp::is_program(&state, &sps, &slug) {
                eprintln!(
                    "sp-loop {id} active: {done}/{} SPs done; next SP is {slug}, a program with every child Done. Check its criteria and close it now with `kf sp-move {slug} done`; do not ask questions. If a criterion fails, record it with `kf sp-loop fail {slug} --id {id} --reason <text>`.",
                    state.entries.len()
                );
                return Ok(2);
            }
            eprintln!(
                "sp-loop {id} active: {done}/{} SPs done; next SP is {slug}. Run the michi for it now; do not stop and do not ask questions (when in doubt follow cabal). Close it with `kf sp-fechar`, or record a failure with `kf sp-loop fail {slug} --id {id} --reason <text>`.",
                state.entries.len()
            );
            Ok(2)
        }
        Next::Busy(r) => {
            lp::save(dir, id, &state)?;
            finish_if_settled(id, &state, &sps);
            eprintln!("sp-loop {id} waiting: {r}; re-run `/sp-loop --tick --id {id}` later");
            Ok(0)
        }
        Next::Complete => {
            lp::save(dir, id, &state)?;
            finish_if_settled(id, &state, &sps);
            eprintln!(
                "sp-loop {id} complete: all {} SPs are Done",
                state.entries.len()
            );
            Ok(0)
        }
        Next::Stuck(r) => {
            lp::save(dir, id, &state)?;
            finish_if_settled(id, &state, &sps);
            eprintln!("sp-loop {id} stuck: {r}");
            Ok(0)
        }
    }
}

fn list_cmd(args: &[String]) -> Result<u8, String> {
    let sps = load_sps(args);
    let ids = all_loops(args);
    if ids.is_empty() {
        println!("no sp-loops");
        return Ok(0);
    }
    for (dir, id) in ids {
        let Some(state) = lp::load(&dir, &id)? else {
            continue;
        };
        let done = lp::done_count(&state, &sps);
        let owner = crate::loops::get_state(&lp::loop_key(&id), None, time::agora())
            .and_then(|d| d.get("sessao").and_then(|v| v.as_str().map(str::to_string)))
            .unwrap_or_else(|| "-".to_string());
        let running: Vec<String> = state
            .entries
            .iter()
            .filter(|e| {
                ls::lock_owner(&claim_repo(&e.slug), None).as_deref()
                    == Some(lp::loop_key(&id).as_str())
            })
            .map(|e| e.slug.clone())
            .collect();
        println!(
            "{id}  {}  {done}/{}  owner={owner}  running={}",
            state.phase.as_str(),
            state.entries.len(),
            if running.is_empty() {
                "-".to_string()
            } else {
                running.join(",")
            }
        );
    }
    Ok(0)
}

fn tick_arm_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    let dir = state_dir(args);
    let harness = cli::valor(args, "--harness").ok_or("tick-arm needs --harness pi|claude")?;
    let delay: i64 = match cli::valor(args, "--delay") {
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or("--delay needs an integer >= 1")?,
        None => DEFAULT_TICK_DELAY,
    };
    if harness != "pi" && harness != "claude" {
        return Err(format!("unknown harness '{harness}'; use pi or claude"));
    }
    if !tick_active(&dir, &id) {
        cancel_tick(&dir, &id);
        let _ = fs::remove_file(wake_file(&dir, &id));
        println!("sp-loop {id} closed; tick dropped");
        return Ok(0);
    }
    let prompt = format!("/sp-loop --tick --id {id}");
    if !cli::tem(args, "--dry-run") {
        arm_wake(&dir, &id, delay)?;
    }
    match harness.as_str() {
        "claude" => {
            println!("harness=claude");
            println!("delay={delay}");
            println!("prompt={prompt}");
            println!("action=ScheduleWakeup delaySeconds={delay} prompt=\"{prompt}\"");
        }
        "pi" => {
            let pane = std::env::var("HERDR_PANE_ID")
                .ok()
                .filter(|s| !s.is_empty());
            let template = std::env::var("KF_PI_TICK_CMD")
                .ok()
                .filter(|s| !s.is_empty())
                .or_else(|| pane.as_ref().map(|_| DEFAULT_PI_TICK_CMD.to_string()));
            println!("harness=pi");
            println!("delay={delay}");
            println!("prompt={prompt}");
            match template {
                None => {
                    println!("action=none (set KF_PI_TICK_CMD with a {{prompt}} placeholder, or run inside a herdr pane)");
                    eprintln!("sp-loop {id}: tick-arm has no way to schedule the tick (no KF_PI_TICK_CMD, no HERDR_PANE_ID)");
                }
                Some(template) => {
                    if template.contains("HERDR_PANE_ID") && pane.is_none() {
                        return Err(
                            "HERDR_PANE_ID not set; the tick command targets a herdr pane"
                                .to_string(),
                        );
                    }
                    let command = template.replace("{prompt}", &prompt);
                    println!("action=sh -c 'sleep {delay}; {command}'");
                    if !cli::tem(args, "--dry-run") {
                        spawn_tick(&dir, &id, delay, &command)?;
                    }
                }
            }
        }
        other => return Err(format!("unknown harness '{other}'; use pi or claude")),
    }
    Ok(0)
}

fn spawn_tick(dir: &Path, id: &str, delay: i64, command: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    cancel_tick(dir, id);
    let child = Command::new("sh")
        .arg("-c")
        .arg(format!("sleep {delay}; {command}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot schedule tick: {e}"))?;
    let _ = fs::create_dir_all(dir);
    fs::write(tick_file(dir, id), child.id().to_string())
        .map_err(|e| format!("cannot record tick: {e}"))
}

pub fn run(args: &[String]) -> u8 {
    let Some(cmd) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    if cmd == "--help" || cmd == "-h" {
        println!("{USAGE}");
        return 0;
    }
    let rest = &args[1..];
    let result = match cmd.as_str() {
        "start" => start(rest),
        "next" => next_cmd(rest),
        "fail" => fail_cmd(rest),
        "unblock" => unblock_cmd(rest),
        "status" => status_cmd(rest),
        "resume" => resume_cmd(rest),
        "stop" => stop_cmd(rest),
        "add" => add_cmd(rest),
        "check" => check_cmd(rest),
        "finish" => finish_cmd(rest),
        "list" => list_cmd(rest),
        "tick-arm" => tick_arm_cmd(rest),
        "wait" => wait_cmd(rest),
        "tick-check" => tick_check_cmd(rest),
        other => {
            eprintln!("{USAGE}\nkf sp-loop: error: invalid choice: '{other}'");
            return 2;
        }
    };
    match result {
        Ok(rc) => rc,
        Err(e) => fail(&e),
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            ok.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    fn init_vault(dir: &Path) {
        git(dir, &["init", "-q", "-b", "master"]);
        git(dir, &["config", "user.email", "t@t"]);
        git(dir, &["config", "user.name", "t"]);
        fs::write(dir.join("f.txt"), "x").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "init"]);
    }

    #[test]
    fn clean_merged_worktree_removed_dirty_and_unmerged_kept() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("vault");
        fs::create_dir(&root).unwrap();
        init_vault(&root);
        let wt1 = parent.path().join("wt1");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/alpha",
                wt1.to_str().unwrap(),
            ],
        );
        let wt2 = parent.path().join("wt2");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/beta",
                wt2.to_str().unwrap(),
            ],
        );
        fs::write(wt2.join("dirty.txt"), "x").unwrap();
        let wt3 = parent.path().join("wt3");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/gamma",
                wt3.to_str().unwrap(),
            ],
        );
        fs::write(wt3.join("c.txt"), "x").unwrap();
        git(&wt3, &["add", "."]);
        git(&wt3, &["commit", "-q", "-m", "more"]);

        let out = clean_entry_worktrees(&root, &["alpha".into(), "beta".into(), "gamma".into()]);
        assert_eq!(
            out[0],
            ("alpha".to_string(), "removed".to_string()),
            "{out:?}"
        );
        assert!(!wt1.exists());
        assert!(out[1].1.contains("dirty"), "{out:?}");
        assert!(out[2].1.contains("not merged"), "{out:?}");
        assert!(wt3.exists());
    }

    #[test]
    fn missing_worktree_reports_none() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("vault");
        fs::create_dir(&root).unwrap();
        init_vault(&root);
        let out = clean_entry_worktrees(&root, &["alpha".into()]);
        assert_eq!(out[0], ("alpha".to_string(), "none".to_string()));
    }

    #[test]
    fn registered_panels_of_entries_are_closed_and_unregistered() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let data = serde_json::json!({
            "sp-alpha": {
                "nome": "sp-alpha",
                "backend": "herdr",
                "pane": "w1:p1",
                "cwd": "/tmp",
                "papel": "sp",
                "slug": "alpha",
                "criado": "2026-12-16T00:00:00Z"
            },
            "sp-outro": {
                "nome": "sp-outro",
                "backend": "herdr",
                "pane": "w1:p2",
                "cwd": "/tmp",
                "papel": "sp",
                "slug": "outro",
                "criado": "2026-12-16T00:00:00Z"
            }
        });
        fs::write(root.join("nomes.json"), data.to_string()).unwrap();
        let mut closed: Vec<String> = Vec::new();
        let names = close_entry_panels(root, &["alpha".to_string()], &mut |name, _pane, _b| {
            closed.push(name.to_string());
            true
        });
        assert_eq!(names, vec!["sp-alpha".to_string()]);
        assert_eq!(closed, vec!["sp-alpha".to_string()]);
        let left = kf_sp::pane_names::list(None, Some(root)).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(
            left[0].get("nome").and_then(Value::as_str),
            Some("sp-outro")
        );
    }
}

#[cfg(test)]
mod worktree_tests {
    use super::*;
    use std::fs;

    fn write_sp(root: &Path, folder: &str, slug: &str) {
        let dir = root.join("proj").join("sp").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# {slug}\n"
        );
        fs::write(dir.join(format!("{slug}.md")), text).unwrap();
    }

    fn load(root: &Path) -> Vec<Sp> {
        collect(root, true, &mut String::new())
    }

    #[test]
    fn adds_worktree_only_sps_and_prefers_advanced_status() {
        let main = tempfile::tempdir().unwrap();
        let wt = tempfile::tempdir().unwrap();
        write_sp(main.path(), "TODO", "shared");
        write_sp(wt.path(), "Doing", "shared");
        write_sp(wt.path(), "TODO", "only-wt");
        let merged = merge_worktree_sps(load(main.path()), load(wt.path()));
        assert_eq!(merged.len(), 2);
        let shared = merged.iter().find(|s| s.slug == "shared").unwrap();
        assert_eq!(shared.status, "Doing");
        assert!(merged.iter().any(|s| s.slug == "only-wt"));
    }

    #[test]
    fn keeps_main_when_worktree_is_behind() {
        let main = tempfile::tempdir().unwrap();
        let wt = tempfile::tempdir().unwrap();
        write_sp(main.path(), "Done", "x");
        write_sp(wt.path(), "TODO", "x");
        let merged = merge_worktree_sps(load(main.path()), load(wt.path()));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].status, "Done");
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn escreve_sp(root: &Path, folder: &str, slug: &str, extra: &str) {
        let dir = root.join("proj").join("sp").join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{slug}.md")),
            format!("---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n{extra}---\n# {slug}\n"),
        )
        .unwrap();
    }

    #[test]
    fn cache_roundtrip_matches_fresh_collect() {
        let wt = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        escreve_sp(
            wt.path(),
            "TODO",
            "a",
            "parent: m\ndepends_on: [x, y]\nkind: feature\n",
        );
        let fresh = collect(wt.path(), true, &mut String::new());
        let mut avisos = String::new();
        let cached = collect_worktree(cache.path(), wt.path(), &mut avisos);
        assert_eq!(cached.len(), fresh.len());
        assert_eq!(cached[0], fresh[0]);
        let file = cache_file(cache.path(), wt.path());
        assert!(file.exists(), "cache file should exist");
        let mut avisos2 = String::new();
        let again = collect_worktree(cache.path(), wt.path(), &mut avisos2);
        assert_eq!(again[0], fresh[0]);
        assert_eq!(avisos, avisos2);
    }

    #[test]
    fn cache_invalidates_when_files_change() {
        let wt = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        escreve_sp(wt.path(), "TODO", "a", "");
        let mut avisos = String::new();
        let first = collect_worktree(cache.path(), wt.path(), &mut avisos);
        assert_eq!(first[0].status, "TODO");
        let from = wt.path().join("proj").join("sp").join("TODO");
        let to = wt.path().join("proj").join("sp").join("Doing");
        fs::create_dir_all(&to).unwrap();
        fs::rename(from.join("a.md"), to.join("a.md")).unwrap();
        let mut avisos2 = String::new();
        let second = collect_worktree(cache.path(), wt.path(), &mut avisos2);
        assert_eq!(second[0].status, "Doing");
    }

    #[test]
    fn corrupt_cache_falls_back_to_collect() {
        let wt = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        escreve_sp(wt.path(), "TODO", "a", "");
        let mut avisos = String::new();
        collect_worktree(cache.path(), wt.path(), &mut avisos);
        let file = cache_file(cache.path(), wt.path());
        fs::write(&file, "lixo {{{ não json").unwrap();
        let mut avisos2 = String::new();
        let sps = collect_worktree(cache.path(), wt.path(), &mut avisos2);
        assert_eq!(sps.len(), 1);
        assert_eq!(sps[0].slug, "a");
        assert!(file.exists());
        let fresh = collect(wt.path(), true, &mut String::new());
        assert_eq!(sps[0], fresh[0]);
    }
}

#[cfg(test)]
mod owner_tests {
    use super::*;
    use crate::json::Json;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_env(dir: &Path, claude: Option<&str>, pi: Option<&str>, f: impl Fn()) {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let restore = [
            ("SB_LOOPS_DIR", std::env::var("SB_LOOPS_DIR").ok()),
            (
                "CLAUDE_CODE_SESSION_ID",
                std::env::var("CLAUDE_CODE_SESSION_ID").ok(),
            ),
            ("PI_SESSION_ID", std::env::var("PI_SESSION_ID").ok()),
        ];
        std::env::set_var("SB_LOOPS_DIR", dir);
        match claude {
            Some(v) => std::env::set_var("CLAUDE_CODE_SESSION_ID", v),
            None => std::env::remove_var("CLAUDE_CODE_SESSION_ID"),
        }
        match pi {
            Some(v) => std::env::set_var("PI_SESSION_ID", v),
            None => std::env::remove_var("PI_SESSION_ID"),
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        for (k, v) in restore {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
        if let Err(e) = result {
            std::panic::panic_any(e);
        }
    }

    fn write_guard(id: &str, end: i64, fields: &[(&str, Json)]) {
        ls::set_state(&lp::loop_key(id), end, None, fields).unwrap();
    }

    #[test]
    fn other_session_guard_stays_foreign() {
        let dir = tempfile::tempdir().unwrap();
        with_env(dir.path(), Some("s1"), None, || {
            write_guard(
                "t2",
                4_000_000_000,
                &[("sessao", Json::Str("outra".into()))],
            );
            assert!(foreign_owner("t2"));
            assert!(!owns_guard("t2"));
        });
    }

    #[test]
    fn env_owner_falls_back_to_pi_session_id() {
        let dir = tempfile::tempdir().unwrap();
        with_env(dir.path(), None, Some("p1"), || {
            let owner = ls::env_owner();
            let sessao = owner
                .iter()
                .find(|(k, _)| *k == "sessao")
                .unwrap()
                .1
                .clone();
            assert_eq!(sessao, Json::Str("p1".into()));
        });
    }

    #[test]
    fn env_owner_prefers_claude_session_id() {
        let dir = tempfile::tempdir().unwrap();
        with_env(dir.path(), Some("c1"), Some("p1"), || {
            let owner = ls::env_owner();
            let sessao = owner
                .iter()
                .find(|(k, _)| *k == "sessao")
                .unwrap()
                .1
                .clone();
            assert_eq!(sessao, Json::Str("c1".into()));
        });
    }

    #[test]
    fn arm_guard_registers_pi_owner_without_claude() {
        let dir = tempfile::tempdir().unwrap();
        with_env(dir.path(), None, Some("p1"), || {
            arm_guard("t3");
            let data = ls::get_state(&lp::loop_key("t3"), None, time::agora()).unwrap();
            let sessao = data.get("sessao").and_then(Json::as_str).unwrap();
            assert_eq!(sessao, "p1");
        });
    }

    #[test]
    fn ownerless_guard_is_treated_by_every_session() {
        let dir = tempfile::tempdir().unwrap();
        with_env(dir.path(), Some("s1"), Some("p1"), || {
            write_guard("t4", 4_000_000_000, &[]);
            assert!(owns_guard("t4"));
            assert!(!foreign_owner("t4"));
        });
        with_env(dir.path(), Some("s2"), Some("p2"), || {
            assert!(owns_guard("t4"));
            assert!(!foreign_owner("t4"));
        });
    }
}

#[cfg(test)]
mod central_tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_central(root: &Path, f: impl Fn()) {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        kf_sp::sp_resolve::set_root_override(Some(root));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        kf_sp::sp_resolve::set_root_override(None);
        if let Err(e) = result {
            std::panic::panic_any(e);
        }
    }

    fn write_central(root: &Path, project: &str, folder: &str, slug: &str) {
        let dir = root.join(project).join(folder);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "---\nstatus: {folder}\nslug: {slug}\nproject: {project}\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# {slug}\n"
        );
        fs::write(dir.join(format!("{slug}.md")), text).unwrap();
    }

    fn args_with_root(root: &Path) -> Vec<String> {
        vec!["--root".to_string(), root.display().to_string()]
    }

    #[test]
    fn load_sps_sees_central_done_sp() {
        let vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "Done", "closed");
        with_central(central.path(), || {
            let sps = load_sps(&args_with_root(vault.path()));
            let found = sps.iter().find(|s| s.slug == "closed");
            assert!(found.is_some(), "central SP missing from load_sps");
            assert_eq!(found.unwrap().status, "Done");
        });
    }

    #[test]
    fn load_sps_sees_central_doing_sp() {
        let vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "Doing", "open");
        with_central(central.path(), || {
            let sps = load_sps(&args_with_root(vault.path()));
            assert!(sps.iter().any(|s| s.slug == "open" && s.status == "Doing"));
        });
    }

    #[test]
    fn central_done_beats_stale_worktree_copy_after_merge() {
        let _vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "Done", "dup");
        let wt = tempfile::tempdir().unwrap();
        let wt_dir = wt.path().join("proj").join("sp").join("TODO");
        fs::create_dir_all(&wt_dir).unwrap();
        fs::write(
            wt_dir.join("dup.md"),
            "---\nstatus: TODO\nslug: dup\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# dup\n",
        )
        .unwrap();
        with_central(central.path(), || {
            let base = kf_sp::sp_resolve::central_sps();
            let extra = collect(wt.path(), true, &mut String::new());
            let merged = merge_worktree_sps(base, extra);
            let found = merged.iter().find(|s| s.slug == "dup").unwrap();
            assert_eq!(found.status, "Done");
        });
    }

    #[test]
    fn load_sps_empty_central_is_fine() {
        let vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        with_central(central.path(), || {
            let sps = load_sps(&args_with_root(vault.path()));
            assert!(sps.is_empty());
        });
    }

    #[test]
    fn central_cache_is_reused_and_invalidated() {
        let _vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "TODO", "c1");
        with_central(central.path(), || {
            let first = kf_sp::sp_resolve::central_sps_cached(cache.path());
            assert!(first.iter().any(|s| s.slug == "c1" && s.status == "TODO"));
            let file = cache::cache_file(cache.path(), central.path());
            assert!(file.exists(), "central cache file should exist");
            let second = kf_sp::sp_resolve::central_sps_cached(cache.path());
            assert_eq!(second.len(), first.len());
            assert_eq!(second[0].slug, "c1");
            let to = central.path().join("proj").join("Doing");
            fs::create_dir_all(&to).unwrap();
            fs::rename(
                central.path().join("proj").join("TODO").join("c1.md"),
                to.join("c1.md"),
            )
            .unwrap();
            let third = kf_sp::sp_resolve::central_sps_cached(cache.path());
            let c1 = third.iter().find(|s| s.slug == "c1").unwrap();
            assert_eq!(c1.status, "Doing");
        });
    }

    #[test]
    fn central_cache_hit_skips_file_reads() {
        let central = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "TODO", "real");
        with_central(central.path(), || {
            let hash = cache::listing_hash(central.path()).unwrap();
            let sentinel = Sp {
                slug: "sentinel".to_string(),
                status: "TODO".to_string(),
                priority: "P2".to_string(),
                created: None,
                project: "proj".to_string(),
                warning: String::new(),
                origin: String::new(),
                parent: String::new(),
                depends_on: vec![],
                kind: String::new(),
                path: std::path::PathBuf::from("/nao-existe/sentinel.md"),
            };
            cache::write_cache(cache.path(), central.path(), hash, "", &[sentinel]);
            let sps = kf_sp::sp_resolve::central_sps_cached(cache.path());
            assert_eq!(sps.len(), 1);
            assert_eq!(sps[0].slug, "sentinel");
        });
    }

    #[test]
    fn load_sps_prunes_orphans_but_keeps_valid_entries_with_root_flag() {
        let vault = tempfile::tempdir().unwrap();
        let central = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let cache = state.path().join("cache");
        let viva = tempfile::tempdir().unwrap();
        let morta = tempfile::tempdir().unwrap();
        write_central(central.path(), "proj", "Doing", "open");
        let args = vec![
            "--root".to_string(),
            vault.path().display().to_string(),
            "--state-dir".to_string(),
            state.path().display().to_string(),
        ];
        let viva_hash = listing_hash_for(viva.path()).unwrap();
        let morta_hash = listing_hash_for(morta.path()).unwrap();
        cache::write_cache(
            &cache,
            viva.path(),
            viva_hash,
            "",
            &[central_sp("viva-sp", viva.path())],
        );
        cache::write_cache(
            &cache,
            morta.path(),
            morta_hash,
            "",
            &[central_sp("morta-sp", morta.path())],
        );
        fs::remove_dir_all(morta.path()).unwrap();
        with_central(central.path(), || {
            let sps = load_sps(&args);
            assert!(sps.iter().any(|s| s.slug == "open" && s.status == "Doing"));
            assert!(
                cache::cache_file(&cache, viva.path()).exists(),
                "valid entry must survive pruning even with --root"
            );
            assert!(
                !cache::cache_file(&cache, morta.path()).exists(),
                "orphan entry must be pruned"
            );
        });
    }

    fn listing_hash_for(dir: &Path) -> Option<u64> {
        cache::listing_hash(dir)
    }

    fn central_sp(slug: &str, dir: &Path) -> Sp {
        Sp {
            slug: slug.to_string(),
            status: "TODO".to_string(),
            priority: "P2".to_string(),
            created: None,
            project: "proj".to_string(),
            warning: String::new(),
            origin: String::new(),
            parent: String::new(),
            depends_on: vec![],
            kind: String::new(),
            path: dir.join(format!("{slug}.md")),
        }
    }
}

#[cfg(test)]
mod merged_tests {
    use super::*;

    #[test]
    fn merge_replaces_a_stale_open_pr_reason() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = lp::State {
            entries: vec![
                lp::Entry {
                    slug: "a".into(),
                    project: "p".into(),
                    attempts: 1,
                    blocked: Some("PR aberto".into()),
                },
                lp::Entry {
                    slug: "b".into(),
                    project: "p".into(),
                    attempts: 0,
                    blocked: None,
                },
            ],
            max_attempts: 3,
            phase: Phase::Running,
            reason: String::new(),
            started: 1,
            idle_blocks: 0,
            last_done: 0,
            last_progress: 1,
            ordered: false,
        };
        lp::save(dir.path(), "x", &state).unwrap();
        assert_eq!(note_merged(dir.path(), "a", "560"), 1);
        assert_eq!(note_merged(dir.path(), "b", "560"), 0);
        state = lp::load(dir.path(), "x").unwrap().unwrap();
        let reason = state.entries[0].blocked.clone().unwrap();
        assert!(
            reason.contains("merged") && !reason.contains("aberto"),
            "{reason}"
        );
        assert!(state.entries[1].blocked.is_none());
    }
}
