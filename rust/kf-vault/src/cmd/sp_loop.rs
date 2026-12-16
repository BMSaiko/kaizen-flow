use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use kf_core::pending_handoff;
use kf_sp::sp_cache as cache;
use kf_sp::sp_list::{collect, Sp};

use crate::cli;
use crate::loop_state as ls;
use crate::root;
use crate::sp_loop::{self as lp, Next, Phase, Selection, State};
use crate::tempo;

#[cfg(test)]
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const USAGE: &str = "usage: kf sp-loop {start|next|fail|unblock|status|resume|stop|add|remove|check|list|tick-arm} ...\n  start (--sps a,b,c | --program <slug> | --count N) [--max-attempts N]\n  next | status | resume | stop | check\n  fail <slug> [--reason <text>] [--block]\n  unblock <slug>\n  add <slug>[,<slug>...]\n  remove <slug>[,<slug>...]\n  list\n  tick-arm --harness pi|claude [--delay N] [--dry-run] (pi: KF_PI_TICK_CMD or herdr pane default)\ncommon flags: --id <name> (default: default) --root <sp root> --state-dir <dir>";

const DEFAULT_TICK_DELAY: i64 = 60;
const DEFAULT_PI_TICK_CMD: &str = "herdr pane run \"$HERDR_PANE_ID\" \"{prompt}\"";
const LOOP_WINDOW_SECONDS: i64 = 12 * 3600;

const VALUE_FLAGS: [&str; 10] = [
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
    cli::valor(args, "--state-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| root::vault_root().join(".kaizen").join("estado"))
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
    let end = tempo::agora() + LOOP_WINDOW_SECONDS;
    let fields = ls::env_owner();
    let _ = ls::set_state(&lp::loop_key(id), end, None, &fields);
}

fn current_session() -> Option<String> {
    crate::loops::session_id()
}

fn foreign_owner(id: &str) -> bool {
    let sid = current_session();
    match crate::loops::get_estado(&lp::loop_key(id), None, tempo::agora()) {
        Some(data) => {
            !crate::loops::ownerless(&data) && !crate::loops::e_dono(&data, sid.as_deref(), None)
        }
        None => false,
    }
}

fn owns_guard(id: &str) -> bool {
    let sid = current_session();
    match crate::loops::get_estado(&lp::loop_key(id), None, tempo::agora()) {
        Some(data) => {
            crate::loops::ownerless(&data) || crate::loops::e_dono(&data, sid.as_deref(), None)
        }
        None => false,
    }
}

fn release_guard(id: &str) {
    let _ = ls::clear(&lp::loop_key(id), None);
}

fn claim_repo(slug: &str) -> String {
    format!("sp-{slug}")
}

fn claim(id: &str, slug: &str) -> bool {
    ls::lock(&lp::loop_key(id), &claim_repo(slug), None, tempo::agora()).unwrap_or(false)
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

fn others_slugs(dir: &Path, id: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for other in lp::list_ids(dir) {
        if other == id {
            continue;
        }
        if let Ok(Some(st)) = lp::load(dir, &other) {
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

fn load_state(dir: &Path, id: &str) -> Result<State, String> {
    lp::load(dir, id)?.ok_or_else(|| {
        format!("no sp-loop state for id '{id}'; run `kf sp-loop start --id {id}` first")
    })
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
    if state.phase != Phase::Running {
        release_guard(id);
    } else {
        arm_guard(id);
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
    let picked = lp::select_with(&sps, &selection, &others_slugs(&dir, &id))?;
    let mut state = lp::new_state(&sps, &picked, max, tempo::agora());
    arm_guard(&id);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn next_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(&dir, &id)?;
    if state.phase == Phase::Stopped {
        return Err("sp-loop is stopped; use `resume`".into());
    }
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    Ok(print_next(&n))
}

fn fail_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let slug = pos.first().ok_or("fail needs a slug")?;
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(&dir, &id)?;
    let reason = cli::valor(args, "--reason").unwrap_or_default();
    let blocked = lp::record_failure(&mut state, slug, &reason, cli::tem(args, "--block"))?;
    unclaim(&id, slug);
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    println!(
        "{slug}: failure recorded{}",
        if blocked { " (blocked)" } else { "" }
    );
    Ok(print_next(&n))
}

fn unblock_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let slug = pos.first().ok_or("unblock needs a slug")?;
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(&dir, &id)?;
    lp::unblock(&mut state, slug)?;
    let sps = load_sps(args);
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    Ok(print_next(&n))
}

fn status_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    let state = load_state(&state_dir(args), &id)?;
    let sps = load_sps(args);
    print!("{}", lp::render_status(&state, &sps));
    Ok(0)
}

fn resume_cmd(args: &[String]) -> Result<u8, String> {
    let id = loop_id(args)?;
    pending_handoff::clear(&crate::loops::base_dir(None), &lp::loop_key(&id));
    let dir = state_dir(args);
    let mut state = load_state(&dir, &id)?;
    if matches!(state.phase, Phase::Stopped | Phase::Stuck) {
        state.phase = Phase::Running;
        state.reason.clear();
        state.idle_blocks = 0;
    }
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
    let mut state = load_state(&dir, &id)?;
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
    println!("sp-loop {}", state.phase.as_str());
    Ok(0)
}

fn add_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let raw = pos.first().ok_or("add needs one or more slugs")?;
    let slugs: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(&dir, &id)?;
    let sps = load_sps(args);
    lp::add_entries_with(&mut state, &sps, &slugs, &others_slugs(&dir, &id))?;
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn remove_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let raw = pos.first().ok_or("remove needs one or more slugs")?;
    let slugs: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let dir = state_dir(args);
    let id = loop_id(args)?;
    let mut state = load_state(&dir, &id)?;
    let sps = load_sps(args);
    lp::remove_entries_with(&mut state, &sps, &slugs, &others_slugs(&dir, &id))?;
    for slug in &slugs {
        unclaim(&id, slug);
    }
    let n = settle_claimed(&id, &mut state, &sps);
    lp::save(&dir, &id, &state)?;
    finish_if_settled(&id, &state, &sps);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn check_ids(args: &[String], dir: &Path) -> Result<Vec<String>, String> {
    if cli::valor(args, "--id").is_some() {
        return Ok(vec![loop_id(args)?]);
    }
    let ids = lp::list_ids(dir);
    if ids.len() <= 1 {
        return Ok(ids.into_iter().filter(|i| !foreign_owner(i)).collect());
    }
    Ok(ids.into_iter().filter(|i| owns_guard(i)).collect())
}

fn check_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    for id in check_ids(args, &dir)? {
        let rc = check_one(args, &dir, &id)?;
        if rc != 0 {
            return Ok(rc);
        }
    }
    Ok(0)
}

fn check_one(args: &[String], dir: &Path, id: &str) -> Result<u8, String> {
    let Some(mut state) = lp::load(dir, id)? else {
        return Ok(0);
    };
    if state.phase != Phase::Running {
        return Ok(0);
    }
    if foreign_owner(id) {
        return Ok(0);
    }
    let key = lp::loop_key(id);
    let loops_dir = crate::loops::base_dir(None);
    match pending_handoff::status(&loops_dir, &key, tempo::agora() as f64) {
        pending_handoff::Status::Recent(_) => {
            eprintln!("sp-loop {id}: handoff pending, waiting for /new");
            return Ok(0);
        }
        pending_handoff::Status::Expired(_) => {
            pending_handoff::clear(&loops_dir, &key);
            eprintln!("sp-loop {id}: handoff not consumed, no /new arrived; redo the handoff or continue the loop");
        }
        pending_handoff::Status::None => {}
    }
    let sps = load_sps(args);
    let done = lp::done_count(&state, &sps);
    if done != state.last_done {
        state.last_done = done;
        state.idle_blocks = 0;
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
    let dir = state_dir(args);
    let sps = load_sps(args);
    let ids = lp::list_ids(&dir);
    if ids.is_empty() {
        println!("no sp-loops");
        return Ok(0);
    }
    for id in ids {
        let Some(state) = lp::load(&dir, &id)? else {
            continue;
        };
        let done = lp::done_count(&state, &sps);
        let owner = crate::loops::get_estado(&lp::loop_key(&id), None, tempo::agora())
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
    let harness = cli::valor(args, "--harness").ok_or("tick-arm needs --harness pi|claude")?;
    let delay: i64 = match cli::valor(args, "--delay") {
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or("--delay needs an integer >= 1")?,
        None => DEFAULT_TICK_DELAY,
    };
    let prompt = format!("/sp-loop --tick --id {id}");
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
                None => println!("action=none (set KF_PI_TICK_CMD with a {{prompt}} placeholder, or run inside a herdr pane)"),
                Some(template) => {
                    if template.contains("HERDR_PANE_ID") && pane.is_none() {
                        return Err("HERDR_PANE_ID not set; the tick command targets a herdr pane".to_string());
                    }
                    let command = template.replace("{prompt}", &prompt);
                    println!("action=sh -c 'sleep {delay}; {command}'");
                    if !cli::tem(args, "--dry-run") {
                        spawn_tick(delay, &command)?;
                    }
                }
            }
        }
        other => return Err(format!("unknown harness '{other}'; use pi or claude")),
    }
    Ok(0)
}

fn spawn_tick(delay: i64, command: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    Command::new("sh")
        .arg("-c")
        .arg(format!("sleep {delay}; {command}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot schedule tick: {e}"))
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
        "remove" => remove_cmd(rest),
        "check" => check_cmd(rest),
        "list" => list_cmd(rest),
        "tick-arm" => tick_arm_cmd(rest),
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
mod remove_tests {
    use super::*;

    fn with_env(root: &Path, loops: &Path, f: impl Fn()) {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let restore = [
            ("KF_SP_ROOT", std::env::var("KF_SP_ROOT").ok()),
            ("SB_LOOPS_DIR", std::env::var("SB_LOOPS_DIR").ok()),
            (
                "CLAUDE_CODE_SESSION_ID",
                std::env::var("CLAUDE_CODE_SESSION_ID").ok(),
            ),
            ("PI_SESSION_ID", std::env::var("PI_SESSION_ID").ok()),
        ];
        std::env::set_var("KF_SP_ROOT", root);
        std::env::set_var("SB_LOOPS_DIR", loops);
        std::env::set_var("PI_SESSION_ID", "remove-test");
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

    fn write_sp(root: &Path, folder: &str, slug: &str, extra: &str) {
        let dir = root.join("proj").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n{extra}---\n# {slug}\n"
        );
        fs::write(dir.join(format!("{slug}.md")), text).unwrap();
    }

    fn setup() -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
        let central = tempfile::tempdir().unwrap();
        let loops = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        write_sp(central.path(), "TODO", "a", "");
        write_sp(central.path(), "TODO", "b", "depends_on: [a]\n");
        write_sp(central.path(), "TODO", "c", "");
        (central, loops, state)
    }

    fn make_state(state: &Path) {
        let sps = kf_sp::sp_resolve::central_sps();
        let mut picked: Vec<usize> = Vec::new();
        for slug in ["a", "b", "c"] {
            picked.push(sps.iter().position(|s| s.slug == slug).unwrap());
        }
        let st = lp::new_state(&sps, &picked, 3, 0);
        lp::save(state, "default", &st).unwrap();
    }

    fn args_for(central: &Path, state: &Path, slug_arg: &str) -> Vec<String> {
        vec![
            slug_arg.to_string(),
            "--root".to_string(),
            central.display().to_string(),
            "--state-dir".to_string(),
            state.display().to_string(),
        ]
    }

    #[test]
    fn remove_cmd_removes_entries_and_settles() {
        let (central, loops, state) = setup();
        with_env(central.path(), loops.path(), || {
            make_state(state.path());
            let args = args_for(central.path(), state.path(), "a,b");
            let rc = remove_cmd(&args).unwrap();
            assert_eq!(rc, 0);
            let st = lp::load(state.path(), "default").unwrap().unwrap();
            assert_eq!(st.entries.len(), 1);
            assert_eq!(st.entries[0].slug, "c");
        });
    }

    #[test]
    fn remove_cmd_unknown_slug_fails_without_changes() {
        let (central, loops, state) = setup();
        with_env(central.path(), loops.path(), || {
            make_state(state.path());
            let args = args_for(central.path(), state.path(), "zz");
            let err = remove_cmd(&args).unwrap_err();
            assert!(err.contains("SP not in the loop: zz"), "{err}");
            let st = lp::load(state.path(), "default").unwrap().unwrap();
            assert_eq!(st.entries.len(), 3);
        });
    }

    #[test]
    fn remove_cmd_validate_failure_leaves_state_untouched() {
        let (central, loops, state) = setup();
        with_env(central.path(), loops.path(), || {
            make_state(state.path());
            let args = args_for(central.path(), state.path(), "a");
            let err = remove_cmd(&args).unwrap_err();
            assert!(err.contains("neither Done nor in the selection"), "{err}");
            let st = lp::load(state.path(), "default").unwrap().unwrap();
            assert_eq!(st.entries.len(), 3);
        });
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
            let data = ls::get_state(&lp::loop_key("t3"), None, tempo::agora()).unwrap();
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

    fn with_central(root: &Path, f: impl Fn()) {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let restore = std::env::var("KF_SP_ROOT").ok();
        std::env::set_var("KF_SP_ROOT", root);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        match restore {
            Some(v) => std::env::set_var("KF_SP_ROOT", v),
            None => std::env::remove_var("KF_SP_ROOT"),
        }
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
