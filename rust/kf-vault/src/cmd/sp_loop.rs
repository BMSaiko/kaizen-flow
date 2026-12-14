use std::path::{Path, PathBuf};

use kf_core::pending_handoff;
use kf_sp::sp_list::{collect, Sp};

use crate::cli;
use crate::loop_state as ls;
use crate::root;
use crate::sp_loop::{self as lp, Next, Phase, Selection, State};
use crate::tempo;

const USAGE: &str = "usage: kf sp-loop {start|next|fail|unblock|status|resume|stop|add|check} ...\n  start (--sps a,b,c | --program <slug> | --count N) [--max-attempts N]\n  next | status | resume | stop | check\n  fail <slug> [--reason <text>] [--block]\n  unblock <slug>\n  add <slug>[,<slug>...]\ncommon flags: --root <sp root> --state-dir <dir>";

const LOOP_NAME: &str = "sp-loop";
const LOOP_WINDOW_SECONDS: i64 = 12 * 3600;

const VALUE_FLAGS: [&str; 7] = [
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

fn sp_root(args: &[String]) -> PathBuf {
    cli::valor(args, "--root")
        .map(PathBuf::from)
        .unwrap_or_else(kf_sp::sp_find::default_root)
}

fn state_dir(args: &[String]) -> PathBuf {
    cli::valor(args, "--state-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| root::vault_root().join(".kaizen").join("estado"))
}

fn load_sps(args: &[String]) -> Vec<Sp> {
    let mut warnings = String::new();
    let base = collect(&sp_root(args), true, &mut warnings);
    if cli::valor(args, "--root").is_some() {
        return base;
    }
    let repo = root::vault_root();
    let main_root = kf_sp::sp_report::sp_root_of(&repo);
    let Ok(rel) = main_root.strip_prefix(&repo).map(Path::to_path_buf) else {
        return base;
    };
    let mut extra: Vec<Sp> = Vec::new();
    for wt in kf_sp::sp_preflight::worktrees(&repo) {
        let path = PathBuf::from(&wt.path);
        let is_agent = wt
            .branch
            .as_deref()
            .is_some_and(|b| b.starts_with("agent/"));
        if !is_agent || path == repo {
            continue;
        }
        extra.extend(collect(&path.join(&rel), true, &mut warnings));
    }
    merge_worktree_sps(base, extra)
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

fn arm_guard() {
    let end = tempo::agora() + LOOP_WINDOW_SECONDS;
    let fields = ls::env_owner();
    let _ = ls::set_state(LOOP_NAME, end, None, &fields);
}

fn foreign_owner() -> bool {
    let sid = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|v| !v.is_empty());
    match crate::loops::get_estado(LOOP_NAME, None, tempo::agora()) {
        Some(data) => !crate::loops::e_dono(&data, sid.as_deref(), None),
        None => false,
    }
}

fn release_guard() {
    let _ = ls::clear(LOOP_NAME, None);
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

fn load_state(dir: &Path) -> Result<State, String> {
    lp::load(dir)?.ok_or_else(|| "no sp-loop state; run `kf sp-loop start` first".to_string())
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
    }
}

fn finish_if_settled(state: &State) {
    if state.phase != Phase::Running {
        release_guard();
    } else {
        arm_guard();
    }
}

fn start(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    if let Some(existing) = lp::load(&dir)? {
        if existing.phase == Phase::Running {
            return Err("an sp-loop is already running; use `status`, `resume` or `stop`".into());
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
    let picked = lp::select(&sps, &selection)?;
    let mut state = lp::new_state(&sps, &picked, max, tempo::agora());
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn next_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let mut state = load_state(&dir)?;
    if state.phase == Phase::Stopped {
        return Err("sp-loop is stopped; use `resume`".into());
    }
    let sps = load_sps(args);
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
    Ok(print_next(&n))
}

fn fail_cmd(args: &[String]) -> Result<u8, String> {
    let pos = positionals(args);
    let slug = pos.first().ok_or("fail needs a slug")?;
    let dir = state_dir(args);
    let mut state = load_state(&dir)?;
    let reason = cli::valor(args, "--reason").unwrap_or_default();
    let blocked = lp::record_failure(&mut state, slug, &reason, cli::tem(args, "--block"))?;
    let sps = load_sps(args);
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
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
    let mut state = load_state(&dir)?;
    lp::unblock(&mut state, slug)?;
    let sps = load_sps(args);
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
    Ok(print_next(&n))
}

fn status_cmd(args: &[String]) -> Result<u8, String> {
    let state = load_state(&state_dir(args))?;
    let sps = load_sps(args);
    print!("{}", lp::render_status(&state, &sps));
    Ok(0)
}

fn resume_cmd(args: &[String]) -> Result<u8, String> {
    pending_handoff::clear(&crate::loops::base_dir(None), LOOP_NAME);
    let dir = state_dir(args);
    let mut state = load_state(&dir)?;
    if matches!(state.phase, Phase::Stopped | Phase::Stuck) {
        state.phase = Phase::Running;
        state.reason.clear();
        state.idle_blocks = 0;
    }
    let sps = load_sps(args);
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn stop_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let mut state = load_state(&dir)?;
    if state.phase == Phase::Running {
        state.phase = Phase::Stopped;
        state.reason = "stopped by user".to_string();
    }
    lp::save(&dir, &state)?;
    release_guard();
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
    let mut state = load_state(&dir)?;
    let sps = load_sps(args);
    lp::add_entries(&mut state, &sps, &slugs)?;
    let n = lp::settle(&mut state, &sps);
    lp::save(&dir, &state)?;
    finish_if_settled(&state);
    print!("{}", lp::render_status(&state, &sps));
    Ok(print_next(&n))
}

fn check_cmd(args: &[String]) -> Result<u8, String> {
    let dir = state_dir(args);
    let Some(mut state) = lp::load(&dir)? else {
        return Ok(0);
    };
    if state.phase != Phase::Running {
        return Ok(0);
    }
    if foreign_owner() {
        return Ok(0);
    }
    let loops_dir = crate::loops::base_dir(None);
    match pending_handoff::status(&loops_dir, LOOP_NAME, tempo::agora() as f64) {
        pending_handoff::Status::Recent(_) => {
            eprintln!("sp-loop: handoff pending, waiting for /clear");
            return Ok(0);
        }
        pending_handoff::Status::Expired(_) => {
            pending_handoff::clear(&loops_dir, LOOP_NAME);
            eprintln!("sp-loop: handoff not consumed, no /clear arrived; redo the handoff or continue the loop");
        }
        pending_handoff::Status::None => {}
    }
    let sps = load_sps(args);
    let done = lp::done_count(&state, &sps);
    if done != state.last_done {
        state.last_done = done;
        state.idle_blocks = 0;
    }
    let n = lp::settle(&mut state, &sps);
    match n {
        Next::Run(slug) => {
            state.idle_blocks += 1;
            if state.idle_blocks >= lp::MAX_IDLE_BLOCKS {
                state.phase = Phase::Stuck;
                state.reason = format!(
                    "no progress after {} stop attempts (next was {slug})",
                    lp::MAX_IDLE_BLOCKS
                );
                lp::save(&dir, &state)?;
                release_guard();
                eprintln!("sp-loop stuck: {}", state.reason);
                return Ok(0);
            }
            lp::save(&dir, &state)?;
            arm_guard();
            eprintln!(
                "sp-loop active: {done}/{} SPs done; next SP is {slug}. Run the michi for it now; do not stop and do not ask questions (when in doubt follow cabal). Close it with `kf sp-fechar`, or record a failure with `kf sp-loop fail {slug} --reason <text>`.",
                state.entries.len()
            );
            Ok(2)
        }
        Next::Complete => {
            lp::save(&dir, &state)?;
            release_guard();
            eprintln!("sp-loop complete: all {} SPs are Done", state.entries.len());
            Ok(0)
        }
        Next::Stuck(r) => {
            lp::save(&dir, &state)?;
            release_guard();
            eprintln!("sp-loop stuck: {r}");
            Ok(0)
        }
    }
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
