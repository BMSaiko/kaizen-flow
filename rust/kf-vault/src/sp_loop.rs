use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use kf_sp::chaining::{child_rank, listed_children_of};
use kf_sp::sp_list::{sort_idx, Sp};
use serde_json::{json, Value};

pub(crate) const DEFAULT_MAX_ATTEMPTS: i64 = 3;
pub(crate) const MAX_IDLE_BLOCKS: i64 = 20;
const LEGACY_FILE: &str = "sp-loop.json";
pub(crate) const DEFAULT_ID: &str = "default";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Phase {
    Running,
    Stopped,
    Complete,
    Stuck,
    Done,
}

impl Phase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Phase::Running => "running",
            Phase::Stopped => "stopped",
            Phase::Complete => "complete",
            Phase::Stuck => "stuck",
            Phase::Done => "done",
        }
    }

    fn parse(s: &str) -> Option<Phase> {
        match s {
            "running" => Some(Phase::Running),
            "stopped" => Some(Phase::Stopped),
            "complete" => Some(Phase::Complete),
            "stuck" => Some(Phase::Stuck),
            "done" => Some(Phase::Done),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub slug: String,
    pub project: String,
    pub attempts: i64,
    pub blocked: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    pub entries: Vec<Entry>,
    pub max_attempts: i64,
    pub phase: Phase,
    pub reason: String,
    pub started: i64,
    pub idle_blocks: i64,
    pub last_done: i64,
    pub last_progress: i64,
    pub ordered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Selection {
    Slugs(Vec<String>),
    Program(String),
    Count(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Next {
    Run(String),
    Complete,
    Stuck(String),
    Busy(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct View {
    pub slug: String,
    pub done: bool,
    pub missing: bool,
    pub blocked: Option<String>,
    pub attempts: i64,
    pub waiting_on: Vec<String>,
    pub exhausted: bool,
}

fn key(sp: &Sp) -> (String, String) {
    (sp.project.clone(), sp.slug.clone())
}

fn dep_key(sps: &[Sp], sp: &Sp, dep: &str) -> (String, String) {
    if let Some(found) = find_sp(sps, &sp.project, dep).or_else(|| find_sp(sps, "", dep)) {
        return key(found);
    }
    (sp.project.clone(), dep.to_string())
}

fn done_set(sps: &[Sp]) -> HashSet<(String, String)> {
    sps.iter().filter(|s| s.status == "Done").map(key).collect()
}

fn find_sp<'a>(sps: &'a [Sp], project: &str, slug: &str) -> Option<&'a Sp> {
    sps.iter()
        .find(|s| s.slug == slug && (project.is_empty() || s.project == project))
}

fn children_of<'a>(sps: &'a [Sp], program: &Sp) -> Vec<&'a Sp> {
    sps.iter()
        .filter(|s| s.parent == program.slug && s.project == program.project)
        .collect()
}

fn all_descendants(sps: &[Sp], program: &Sp, out: &mut Vec<usize>, seen: &mut HashSet<usize>) {
    let listed = listed_children_of(program);
    let children: Vec<usize> = sps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.parent == program.slug && s.project == program.project)
        .map(|(i, _)| i)
        .collect();
    let mut children = sort_idx(sps, &children, "priority", false);
    children.sort_by_key(|&i| child_rank(&listed, &sps[i].slug));
    for i in children {
        if seen.insert(i) {
            if sps[i].kind == "program" {
                all_descendants(sps, &sps[i], out, seen);
            }
            out.push(i);
        }
    }
}

pub(crate) fn unseen_children(sps: &[Sp], picked: &[usize]) -> Vec<(String, String)> {
    picked
        .iter()
        .map(|&i| &sps[i])
        .filter(|s| s.kind == "program")
        .flat_map(|p| {
            listed_children_of(p)
                .into_iter()
                .filter(|c| find_sp(sps, "", c).is_none())
                .map(|c| (p.slug.clone(), c))
        })
        .collect()
}

pub(crate) fn is_program(state: &State, sps: &[Sp], slug: &str) -> bool {
    state
        .entries
        .iter()
        .filter(|e| e.slug == slug)
        .filter_map(|e| find_sp(sps, &e.project, &e.slug))
        .any(|s| s.kind == "program")
}

fn unmet(sp: &Sp, sps: &[Sp], done: &HashSet<(String, String)>) -> Vec<String> {
    let mut missing: Vec<String> = sp
        .depends_on
        .iter()
        .filter(|d| !done.contains(&dep_key(sps, sp, d)))
        .cloned()
        .collect();
    if sp.kind == "program" {
        for c in children_of(sps, sp) {
            if c.status != "Done" && !missing.contains(&c.slug) {
                missing.push(c.slug.clone());
            }
        }
    }
    missing
}

#[cfg(test)]
pub(crate) fn select(sps: &[Sp], selection: &Selection) -> Result<Vec<usize>, String> {
    select_with(sps, selection, &HashSet::new())
}

pub(crate) fn select_with(
    sps: &[Sp],
    selection: &Selection,
    others: &HashSet<String>,
) -> Result<Vec<usize>, String> {
    let picked = match selection {
        Selection::Slugs(slugs) => {
            if let Some(taken) = slugs.iter().find(|s| others.contains(*s)) {
                return Err(format!("SP already in another running loop: {taken}"));
            }
            select_slugs(sps, slugs)?
        }
        Selection::Program(slug) => select_program(sps, slug)?,
        Selection::Count(n) => select_count(sps, *n, others)?,
    };
    validate(sps, &picked, others)?;
    Ok(picked)
}

fn select_slugs(sps: &[Sp], slugs: &[String]) -> Result<Vec<usize>, String> {
    if slugs.is_empty() {
        return Err("no SPs given".to_string());
    }
    let mut seen = HashSet::new();
    let mut picked = Vec::new();
    for slug in slugs {
        if !seen.insert(slug.clone()) {
            return Err(format!("duplicate SP in selection: {slug}"));
        }
        let hits: Vec<usize> = sps
            .iter()
            .enumerate()
            .filter(|(_, s)| &s.slug == slug)
            .map(|(i, _)| i)
            .collect();
        match hits.len() {
            0 => return Err(format!("SP not found: {slug}")),
            1 => {}
            _ => return Err(format!("ambiguous SP slug: {slug}")),
        }
        let sp = &sps[hits[0]];
        if sp.status == "Done" {
            return Err(format!("SP already Done: {slug}"));
        }
        picked.push(hits[0]);
    }
    Ok(picked)
}

fn select_program(sps: &[Sp], slug: &str) -> Result<Vec<usize>, String> {
    let hits: Vec<usize> = sps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.slug == slug && s.kind == "program")
        .map(|(i, _)| i)
        .collect();
    let Some(&mother) = hits.first() else {
        return Err(format!("program SP not found: {slug}"));
    };
    if hits.len() > 1 {
        return Err(format!("ambiguous program slug: {slug}"));
    }
    if sps[mother].status == "Done" {
        return Err(format!("program already Done: {slug}"));
    }
    let mut out = Vec::new();
    all_descendants(sps, &sps[mother], &mut out, &mut HashSet::from([mother]));
    if out.is_empty() {
        return Err(format!("program {slug} has no children"));
    }
    let mut picked: Vec<usize> = out
        .into_iter()
        .filter(|&i| sps[i].status != "Done")
        .collect();
    picked.push(mother);
    Ok(picked)
}

fn select_count(sps: &[Sp], n: usize, others: &HashSet<String>) -> Result<Vec<usize>, String> {
    if n == 0 {
        return Err("count must be at least 1".to_string());
    }
    let done = done_set(sps);
    let all: Vec<usize> = (0..sps.len()).collect();
    let order = sort_idx(sps, &all, "status", false);
    let mut picked: Vec<usize> = Vec::new();
    loop {
        let before = picked.len();
        for &i in &order {
            if picked.len() >= n {
                break;
            }
            let sp = &sps[i];
            if sp.status == "Done"
                || sp.kind == "program"
                || picked.contains(&i)
                || others.contains(&sp.slug)
            {
                continue;
            }
            let ok = sp.depends_on.iter().all(|d| {
                let k = dep_key(sps, sp, d);
                done.contains(&k) || picked.iter().any(|&p| key(&sps[p]) == k)
            });
            if ok {
                picked.push(i);
            }
        }
        if picked.len() >= n || picked.len() == before {
            break;
        }
    }
    if picked.len() < n {
        return Err(format!(
            "only {} SPs available, requested {n}",
            picked.len()
        ));
    }
    Ok(picked)
}

fn validate(sps: &[Sp], picked: &[usize], others: &HashSet<String>) -> Result<(), String> {
    let done = done_set(sps);
    let chosen: HashSet<(String, String)> = picked.iter().map(|&i| key(&sps[i])).collect();
    for &i in picked {
        let sp = &sps[i];
        for d in &sp.depends_on {
            let k = dep_key(sps, sp, d);
            if done.contains(&k) || chosen.contains(&k) || others.contains(d) {
                continue;
            }
            return if find_sp(sps, "", d).is_some() {
                Err(format!(
                    "{} depends on {d}, which is neither Done nor in the selection",
                    sp.slug
                ))
            } else {
                Err(format!("{} depends on unknown SP {d}", sp.slug))
            };
        }
    }
    if let Some(cycle) = find_cycle(sps, picked) {
        return Err(format!("dependency cycle: {}", cycle.join(" -> ")));
    }
    Ok(())
}

fn find_cycle(sps: &[Sp], picked: &[usize]) -> Option<Vec<String>> {
    let index: HashMap<(String, String), usize> =
        picked.iter().map(|&i| (key(&sps[i]), i)).collect();
    let mut state: HashMap<usize, u8> = HashMap::new();
    for &start in picked {
        let mut stack: Vec<usize> = Vec::new();
        if let Some(c) = visit(sps, &index, start, &mut state, &mut stack) {
            return Some(c);
        }
    }
    None
}

fn visit(
    sps: &[Sp],
    index: &HashMap<(String, String), usize>,
    node: usize,
    state: &mut HashMap<usize, u8>,
    stack: &mut Vec<usize>,
) -> Option<Vec<String>> {
    match state.get(&node) {
        Some(2) => return None,
        Some(1) => {
            let from = stack.iter().position(|&n| n == node).unwrap_or(0);
            let mut names: Vec<String> =
                stack[from..].iter().map(|&n| sps[n].slug.clone()).collect();
            names.push(sps[node].slug.clone());
            return Some(names);
        }
        _ => {}
    }
    state.insert(node, 1);
    stack.push(node);
    let sp = &sps[node];
    for d in &sp.depends_on {
        if let Some(&next) = index.get(&dep_key(sps, sp, d)) {
            if let Some(c) = visit(sps, index, next, state, stack) {
                return Some(c);
            }
        }
    }
    stack.pop();
    state.insert(node, 2);
    None
}

pub(crate) fn new_state(sps: &[Sp], picked: &[usize], max_attempts: i64, now: i64) -> State {
    State {
        entries: picked
            .iter()
            .map(|&i| Entry {
                slug: sps[i].slug.clone(),
                project: sps[i].project.clone(),
                attempts: 0,
                blocked: None,
            })
            .collect(),
        max_attempts,
        phase: Phase::Running,
        reason: String::new(),
        started: now,
        last_progress: now,
        idle_blocks: 0,
        last_done: 0,
        ordered: false,
    }
}

pub(crate) fn views(state: &State, sps: &[Sp]) -> Vec<View> {
    let done = done_set(sps);
    state
        .entries
        .iter()
        .map(|e| {
            let found = find_sp(sps, &e.project, &e.slug);
            let is_done = found.is_some_and(|s| s.status == "Done");
            let waiting_on = match found {
                Some(sp) if !is_done => unmet(sp, sps, &done),
                _ => Vec::new(),
            };
            View {
                slug: e.slug.clone(),
                done: is_done,
                missing: found.is_none(),
                blocked: e.blocked.clone(),
                attempts: e.attempts,
                waiting_on,
                exhausted: e.attempts >= state.max_attempts,
            }
        })
        .collect()
}

pub(crate) fn done_count(state: &State, sps: &[Sp]) -> i64 {
    views(state, sps).iter().filter(|v| v.done).count() as i64
}

pub(crate) fn all_settled(vs: &[View]) -> bool {
    !vs.is_empty() && vs.iter().all(|v| v.done || v.blocked.is_some())
}

pub(crate) fn render_report(
    id: &str,
    state: &State,
    vs: &[View],
    now: i64,
    worktrees: &[(String, String)],
    panels: &[String],
) -> String {
    let done = vs.iter().filter(|v| v.done).count();
    let blocked = vs.iter().filter(|v| v.blocked.is_some()).count();
    let duration = now.saturating_sub(state.started);
    let mut out = String::new();
    out.push_str(&format!("# sp-loop report: {id}\n\n"));
    out.push_str("- phase: done\n");
    out.push_str(&format!("- started: {}\n", state.started));
    out.push_str(&format!("- finished: {now}\n"));
    out.push_str(&format!("- duration: {duration}s\n"));
    out.push_str(&format!("- max attempts: {}\n", state.max_attempts));
    out.push_str(&format!(
        "- summary: {done}/{} done, {blocked} blocked\n",
        vs.len()
    ));
    out.push_str("\n## Entries\n");
    for v in vs {
        let label = if v.done {
            "done".to_string()
        } else if let Some(r) = &v.blocked {
            format!("blocked ({r})")
        } else if v.missing {
            "missing".to_string()
        } else {
            format!("pending (attempts {})", v.attempts)
        };
        out.push_str(&format!("- {}: {label}\n", v.slug));
    }
    out.push_str("\n## Worktrees\n");
    if worktrees.is_empty() {
        out.push_str("- none\n");
    }
    for (slug, outcome) in worktrees {
        out.push_str(&format!("- {slug}: {outcome}\n"));
    }
    out.push_str("\n## Panels\n");
    if panels.is_empty() {
        out.push_str("- none\n");
    }
    for name in panels {
        out.push_str(&format!("- closed: {name}\n"));
    }
    out
}

#[cfg(test)]
pub(crate) fn next(state: &State, sps: &[Sp]) -> Next {
    next_with(state, sps, &mut |_| true)
}

pub(crate) fn next_with(state: &State, sps: &[Sp], claim: &mut dyn FnMut(&str) -> bool) -> Next {
    let vs = views(state, sps);
    if !vs.is_empty() && vs.iter().all(|v| v.done) {
        return Next::Complete;
    }
    let ready: Vec<usize> = state
        .entries
        .iter()
        .zip(&vs)
        .filter(|(_, v)| {
            !v.done && !v.missing && v.blocked.is_none() && !v.exhausted && v.waiting_on.is_empty()
        })
        .filter_map(|(e, _)| {
            sps.iter()
                .position(|s| s.slug == e.slug && s.project == e.project)
        })
        .collect();
    if !ready.is_empty() {
        let order = if state.ordered {
            let mut listed = ready;
            listed.sort_by_key(|&i| sps[i].status != "Doing");
            listed
        } else {
            sort_idx(sps, &ready, "status", false)
        };
        let mut held: Vec<String> = Vec::new();
        for &i in &order {
            if claim(&sps[i].slug) {
                return Next::Run(sps[i].slug.clone());
            }
            held.push(sps[i].slug.clone());
        }
        return Next::Busy(format!("claimed by other loops: {}", held.join(", ")));
    }
    Next::Stuck(stuck_reason(&vs))
}

fn stuck_reason(vs: &[View]) -> String {
    let parts: Vec<String> = vs
        .iter()
        .filter(|v| !v.done)
        .map(|v| {
            if v.missing {
                format!("{}: SP file not found", v.slug)
            } else if let Some(r) = &v.blocked {
                format!("{}: blocked ({r})", v.slug)
            } else if v.exhausted {
                format!("{}: attempts exhausted", v.slug)
            } else {
                format!("{}: waiting on {}", v.slug, v.waiting_on.join(", "))
            }
        })
        .collect();
    format!("no eligible SP left; {}", parts.join("; "))
}

pub(crate) fn record_failure(
    state: &mut State,
    slug: &str,
    reason: &str,
    block_now: bool,
) -> Result<bool, String> {
    let max = state.max_attempts;
    let Some(e) = state.entries.iter_mut().find(|e| e.slug == slug) else {
        return Err(format!("SP not in the loop: {slug}"));
    };
    e.attempts += 1;
    let blocked = block_now || e.attempts >= max;
    if blocked {
        e.blocked = Some(if reason.is_empty() {
            "no reason given".to_string()
        } else {
            reason.to_string()
        });
    }
    Ok(blocked)
}

pub(crate) fn unblock(state: &mut State, slug: &str) -> Result<(), String> {
    let Some(e) = state.entries.iter_mut().find(|e| e.slug == slug) else {
        return Err(format!("SP not in the loop: {slug}"));
    };
    e.blocked = None;
    e.attempts = 0;
    if state.phase == Phase::Stuck {
        state.phase = Phase::Running;
        state.reason.clear();
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn add_entries(state: &mut State, sps: &[Sp], slugs: &[String]) -> Result<(), String> {
    add_entries_with(state, sps, slugs, &HashSet::new())
}

pub(crate) fn add_entries_with(
    state: &mut State,
    sps: &[Sp],
    slugs: &[String],
    others: &HashSet<String>,
) -> Result<(), String> {
    if let Some(taken) = slugs.iter().find(|s| others.contains(*s)) {
        return Err(format!("SP already in another running loop: {taken}"));
    }
    let picked = select_slugs(sps, slugs)?;
    for &i in &picked {
        if state.entries.iter().any(|e| e.slug == sps[i].slug) {
            return Err(format!("SP already in the loop: {}", sps[i].slug));
        }
    }
    let mut combined: Vec<usize> = state
        .entries
        .iter()
        .filter_map(|e| {
            sps.iter()
                .position(|s| s.slug == e.slug && s.project == e.project)
        })
        .collect();
    combined.extend(&picked);
    validate(sps, &combined, others)?;
    for &i in &picked {
        state.entries.push(Entry {
            slug: sps[i].slug.clone(),
            project: sps[i].project.clone(),
            attempts: 0,
            blocked: None,
        });
    }
    if matches!(state.phase, Phase::Complete | Phase::Stuck) {
        state.phase = Phase::Running;
        state.reason.clear();
        state.idle_blocks = 0;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn settle(state: &mut State, sps: &[Sp]) -> Next {
    settle_with(state, sps, &mut |_| true)
}

pub(crate) fn settle_with(
    state: &mut State,
    sps: &[Sp],
    claim: &mut dyn FnMut(&str) -> bool,
) -> Next {
    let n = next_with(state, sps, claim);
    if state.phase == Phase::Running {
        match &n {
            Next::Complete => {
                state.phase = Phase::Complete;
                state.reason.clear();
            }
            Next::Stuck(r) => {
                state.phase = Phase::Stuck;
                state.reason = r.clone();
            }
            Next::Run(_) | Next::Busy(_) => {}
        }
    }
    n
}

pub(crate) fn valid_id(id: &str) -> bool {
    let mut c = id.chars();
    match c.next() {
        Some(a) if a.is_ascii_lowercase() || a.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() <= 32 && c.all(|a| a.is_ascii_lowercase() || a.is_ascii_digit() || a == '-')
}

pub(crate) fn loop_key(id: &str) -> String {
    if id == DEFAULT_ID {
        "sp-loop".to_string()
    } else {
        format!("sp-loop-{id}")
    }
}

pub(crate) fn state_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("sp-loop.{id}.json"))
}

pub(crate) fn migrate_legacy(dir: &Path) -> Result<(), String> {
    let legacy = dir.join(LEGACY_FILE);
    let target = state_file(dir, DEFAULT_ID);
    if legacy.exists() && !target.exists() {
        fs::rename(&legacy, &target)
            .map_err(|e| format!("cannot migrate {}: {e}", legacy.display()))?;
    }
    Ok(())
}

pub(crate) fn list_ids(dir: &Path) -> Vec<String> {
    let _ = migrate_legacy(dir);
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = rd
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter_map(|f| {
            f.strip_prefix("sp-loop.")
                .and_then(|r| r.strip_suffix(".json"))
                .map(str::to_string)
        })
        .filter(|id| valid_id(id))
        .collect();
    ids.sort();
    ids
}

pub(crate) fn to_json(state: &State) -> Value {
    let entries: Vec<Value> = state
        .entries
        .iter()
        .map(|e| {
            json!({
                "slug": e.slug,
                "project": e.project,
                "attempts": e.attempts,
                "blocked": e.blocked,
            })
        })
        .collect();
    json!({
        "phase": state.phase.as_str(),
        "reason": state.reason,
        "started": state.started,
        "max_attempts": state.max_attempts,
        "idle_blocks": state.idle_blocks,
        "last_done": state.last_done,
        "last_progress": state.last_progress,
        "ordered": state.ordered,
        "entries": entries,
    })
}

pub(crate) fn from_json(v: &Value) -> Result<State, String> {
    let obj = v.as_object().ok_or("state is not an object")?;
    let phase = obj
        .get("phase")
        .and_then(Value::as_str)
        .and_then(Phase::parse)
        .ok_or("invalid phase")?;
    let mut entries = Vec::new();
    for e in obj
        .get("entries")
        .and_then(Value::as_array)
        .ok_or("missing entries")?
    {
        let slug = e
            .get("slug")
            .and_then(Value::as_str)
            .ok_or("entry without slug")?
            .to_string();
        entries.push(Entry {
            slug,
            project: e
                .get("project")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            attempts: e.get("attempts").and_then(Value::as_i64).unwrap_or(0),
            blocked: e.get("blocked").and_then(Value::as_str).map(str::to_string),
        });
    }
    let int = |k: &str, d: i64| obj.get(k).and_then(Value::as_i64).unwrap_or(d);
    Ok(State {
        entries,
        max_attempts: int("max_attempts", DEFAULT_MAX_ATTEMPTS).max(1),
        phase,
        reason: obj
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        started: int("started", 0),
        idle_blocks: int("idle_blocks", 0),
        last_done: int("last_done", 0),
        last_progress: int("last_progress", int("started", 0)),
        ordered: obj.get("ordered").and_then(Value::as_bool).unwrap_or(false),
    })
}

pub(crate) fn load(dir: &Path, id: &str) -> Result<Option<State>, String> {
    if id == DEFAULT_ID {
        migrate_legacy(dir)?;
    }
    let path = state_file(dir, id);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let parsed = serde_json::from_str::<Value>(&text)
        .map_err(|e| e.to_string())
        .and_then(|v| from_json(&v));
    match parsed {
        Ok(state) => Ok(Some(state)),
        Err(e) => {
            let copy = path.with_extension("json.corrupt");
            let kept = match fs::copy(&path, &copy) {
                Ok(_) => format!("copy kept at {}", copy.display()),
                Err(ce) => format!("copy failed: {ce}"),
            };
            Err(format!("corrupt state {}: {e} ({kept})", path.display()))
        }
    }
}

pub(crate) const DEFAULT_STALL_SECONDS: i64 = 10_800;

pub(crate) fn stall_limit() -> i64 {
    std::env::var("KF_LOOP_STALL_SECONDS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or(DEFAULT_STALL_SECONDS)
}

pub(crate) fn stalled(state: &State, now: i64, limit: i64) -> Option<String> {
    if state.phase != Phase::Running {
        return None;
    }
    let idle = now.saturating_sub(state.last_progress);
    if idle > limit {
        Some(format!("stalled: no progress for {idle}s (limit {limit}s)"))
    } else {
        None
    }
}

pub(crate) fn clean_orphan_tmp(dir: &Path, id: &str) -> usize {
    let prefix = format!("sp-loop.{id}.json.");
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        let Some(pid) = rest.strip_suffix(".tmp") else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        if pid != std::process::id()
            && !Path::new(&format!("/proc/{pid}")).exists()
            && fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

pub(crate) fn save(dir: &Path, id: &str, state: &State) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = state_file(dir, id);
    let tmp = dir.join(format!("sp-loop.{id}.json.{}.tmp", std::process::id()));
    let mut text = serde_json::to_string_pretty(&to_json(state)).map_err(|e| e.to_string())?;
    text.push('\n');
    fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
}

pub(crate) fn render_status(state: &State, sps: &[Sp]) -> String {
    let vs = views(state, sps);
    let done = vs.iter().filter(|v| v.done).count();
    let mut out = String::new();
    out.push_str(&format!(
        "sp-loop {} {}/{} done (max attempts {})\n",
        state.phase.as_str(),
        done,
        vs.len(),
        state.max_attempts
    ));
    for v in &vs {
        let label = if v.done {
            "done".to_string()
        } else if v.missing {
            "missing".to_string()
        } else if let Some(r) = &v.blocked {
            format!("blocked: {r}")
        } else if v.exhausted {
            "attempts exhausted".to_string()
        } else if !v.waiting_on.is_empty() {
            format!("waiting on {}", v.waiting_on.join(", "))
        } else {
            format!("pending (attempts {})", v.attempts)
        };
        out.push_str(&format!("  {}  {label}\n", v.slug));
    }
    if !state.reason.is_empty() {
        out.push_str(&format!("reason: {}\n", state.reason));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_sp(root: &Path, folder: &str, slug: &str, extra: &str) {
        let dir = root.join("proj").join("sp").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n{extra}---\n# {slug}\n"
        );
        fs::write(dir.join(format!("{slug}.md")), text).unwrap();
    }

    fn move_to_done(root: &Path, slug: &str) {
        let from = root.join("proj/sp/TODO").join(format!("{slug}.md"));
        let dir = root.join("proj/sp/Done");
        fs::create_dir_all(&dir).unwrap();
        let text = fs::read_to_string(&from)
            .unwrap()
            .replace("status: TODO", "status: Done");
        fs::remove_file(&from).unwrap();
        fs::write(dir.join(format!("{slug}.md")), text).unwrap();
    }

    fn load_sps(root: &Path) -> Vec<Sp> {
        let mut w = String::new();
        kf_sp::sp_list::collect(root, true, &mut w)
    }

    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "a", "");
        write_sp(t.path(), "TODO", "b", "depends_on: [a]\n");
        write_sp(t.path(), "TODO", "c", "");
        t
    }

    fn slugs(v: &[&str]) -> Selection {
        Selection::Slugs(v.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn select_rejects_unknown_duplicate_and_done() {
        let t = fixture();
        write_sp(t.path(), "Done", "d", "");
        let sps = load_sps(t.path());
        assert!(select(&sps, &slugs(&["zz"]))
            .unwrap_err()
            .contains("not found"));
        assert!(select(&sps, &slugs(&["a", "a"]))
            .unwrap_err()
            .contains("duplicate"));
        assert!(select(&sps, &slugs(&["d"]))
            .unwrap_err()
            .contains("already Done"));
        assert!(select(&sps, &slugs(&[])).is_err());
    }

    #[test]
    fn select_rejects_dependency_outside_selection() {
        let t = fixture();
        let sps = load_sps(t.path());
        let err = select(&sps, &slugs(&["b"])).unwrap_err();
        assert!(err.contains("neither Done nor in the selection"), "{err}");
        assert!(select(&sps, &slugs(&["a", "b"])).is_ok());
    }

    #[test]
    fn select_accepts_dependency_already_done() {
        let t = fixture();
        move_to_done(t.path(), "a");
        let sps = load_sps(t.path());
        assert_eq!(select(&sps, &slugs(&["b"])).unwrap().len(), 1);
    }

    #[test]
    fn select_resolves_dependency_in_another_project() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("other").join("sp").join("TODO");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("dep.md"),
            "---\nstatus: TODO\nslug: dep\nproject: other\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# dep\n",
        )
        .unwrap();
        write_sp(t.path(), "TODO", "user", "depends_on: [dep]\n");
        let sps = load_sps(t.path());
        assert!(select(&sps, &slugs(&["user"])).is_err());
        assert_eq!(select(&sps, &slugs(&["dep", "user"])).unwrap().len(), 2);
    }

    #[test]
    fn select_detects_cycle() {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "x", "depends_on: [y]\n");
        write_sp(t.path(), "TODO", "y", "depends_on: [x]\n");
        let sps = load_sps(t.path());
        let err = select(&sps, &slugs(&["x", "y"])).unwrap_err();
        assert!(err.contains("dependency cycle"), "{err}");
    }

    #[test]
    fn select_count_is_closed_under_dependencies() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &Selection::Count(3)).unwrap();
        assert_eq!(picked.len(), 3);
        let two = select(&sps, &Selection::Count(2)).unwrap();
        let names: Vec<&str> = two.iter().map(|&i| sps[i].slug.as_str()).collect();
        assert!(!names.contains(&"b") || names.contains(&"a"));
        assert!(select(&sps, &Selection::Count(4))
            .unwrap_err()
            .contains("only 3"));
        assert!(select(&sps, &Selection::Count(0)).is_err());
    }

    #[test]
    fn select_program_includes_children_and_mother() {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "m", "kind: program\n");
        write_sp(t.path(), "TODO", "k1", "parent: m\n");
        write_sp(t.path(), "TODO", "k2", "parent: m\ndepends_on: [k1]\n");
        let sps = load_sps(t.path());
        let picked = select(&sps, &Selection::Program("m".into())).unwrap();
        assert_eq!(picked.len(), 3);
        assert!(select(&sps, &Selection::Program("k1".into())).is_err());
        assert!(select(&sps, &Selection::Program("nope".into())).is_err());
    }

    #[test]
    fn next_follows_dependencies_and_completes_only_when_all_done() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["a", "b"])).unwrap();
        let st = new_state(&sps, &picked, 3, 0);
        assert_eq!(next(&st, &sps), Next::Run("a".into()));
        move_to_done(t.path(), "a");
        let sps = load_sps(t.path());
        assert_eq!(next(&st, &sps), Next::Run("b".into()));
        move_to_done(t.path(), "b");
        let sps = load_sps(t.path());
        assert_eq!(next(&st, &sps), Next::Complete);
    }

    #[test]
    fn failures_block_after_max_attempts_and_never_count_as_done() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["a", "b", "c"])).unwrap();
        let mut st = new_state(&sps, &picked, 2, 0);
        assert!(!record_failure(&mut st, "a", "red", false).unwrap());
        assert_eq!(next(&st, &sps), Next::Run("a".into()));
        assert!(record_failure(&mut st, "a", "red again", false).unwrap());
        match next(&st, &sps) {
            Next::Run(s) => assert_eq!(s, "c"),
            other => panic!("unexpected {other:?}"),
        }
        move_to_done(t.path(), "c");
        let sps = load_sps(t.path());
        match next(&st, &sps) {
            Next::Stuck(r) => {
                assert!(r.contains("a: blocked (red again)"), "{r}");
                assert!(r.contains("b: waiting on a"), "{r}");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn block_now_and_unblock() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["c"])).unwrap();
        let mut st = new_state(&sps, &picked, 3, 0);
        assert!(record_failure(&mut st, "c", "", true).unwrap());
        assert!(matches!(next(&st, &sps), Next::Stuck(_)));
        unblock(&mut st, "c").unwrap();
        assert_eq!(next(&st, &sps), Next::Run("c".into()));
        assert!(record_failure(&mut st, "zz", "", false).is_err());
        assert!(unblock(&mut st, "zz").is_err());
    }

    #[test]
    fn missing_sp_file_is_stuck_not_done() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["c"])).unwrap();
        let st = new_state(&sps, &picked, 3, 0);
        fs::remove_file(t.path().join("proj/sp/TODO/c.md")).unwrap();
        let sps = load_sps(t.path());
        match next(&st, &sps) {
            Next::Stuck(r) => assert!(r.contains("SP file not found"), "{r}"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn mother_program_waits_for_children() {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "m", "kind: program\n");
        write_sp(t.path(), "TODO", "k1", "parent: m\n");
        let sps = load_sps(t.path());
        let picked = select(&sps, &Selection::Program("m".into())).unwrap();
        let st = new_state(&sps, &picked, 3, 0);
        assert_eq!(next(&st, &sps), Next::Run("k1".into()));
        move_to_done(t.path(), "k1");
        let sps = load_sps(t.path());
        assert_eq!(next(&st, &sps), Next::Run("m".into()));
    }

    fn program_state(sps: &[Sp], slug: &str) -> State {
        let picked = select(sps, &Selection::Program(slug.into())).unwrap();
        let mut st = new_state(sps, &picked, 3, 0);
        st.ordered = true;
        st
    }

    #[test]
    fn program_runs_in_listed_order_over_priority_and_closes_the_mother_last() {
        let t = tempfile::tempdir().unwrap();
        write_sp(
            t.path(),
            "TODO",
            "m",
            "kind: program\nchildren:\n  - slug: z\n  - slug: y\n  - slug: a\n",
        );
        write_sp(t.path(), "TODO", "a", "parent: m\npriority: P0\n");
        write_sp(t.path(), "TODO", "y", "parent: m\ndepends_on: [a]\n");
        write_sp(t.path(), "TODO", "z", "parent: m\n");
        let st = program_state(&load_sps(t.path()), "m");
        for expected in ["z", "a", "y", "m"] {
            let sps = load_sps(t.path());
            assert_eq!(next(&st, &sps), Next::Run(expected.into()));
            move_to_done(t.path(), expected);
        }
        assert_eq!(next(&st, &load_sps(t.path())), Next::Complete);
    }

    #[test]
    fn program_finishes_a_nested_program_before_the_next_child() {
        let t = tempfile::tempdir().unwrap();
        let list = "kind: program\nchildren:\n  - slug: sub\n  - slug: b\n";
        write_sp(t.path(), "TODO", "m", list);
        write_sp(t.path(), "TODO", "b", "parent: m\n");
        write_sp(t.path(), "TODO", "sub", "parent: m\nkind: program\n");
        write_sp(t.path(), "TODO", "s1", "parent: sub\n");
        let st = program_state(&load_sps(t.path()), "m");
        let order: Vec<&str> = st.entries.iter().map(|e| e.slug.as_str()).collect();
        assert_eq!(order, ["s1", "sub", "b", "m"]);
    }

    #[test]
    fn program_with_every_child_done_still_closes_the_mother() {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "m", "kind: program\n");
        write_sp(t.path(), "Done", "k1", "parent: m\n");
        write_sp(t.path(), "TODO", "empty", "kind: program\n");
        let sps = load_sps(t.path());
        let st = program_state(&sps, "m");
        assert_eq!(next(&st, &sps), Next::Run("m".into()));
        assert!(is_program(&st, &sps, "m"));
        assert!(select(&sps, &Selection::Program("empty".into()))
            .unwrap_err()
            .contains("no children"));
    }

    #[test]
    fn mother_waits_on_each_child_once() {
        let t = tempfile::tempdir().unwrap();
        write_sp(t.path(), "TODO", "m", "kind: program\ndepends_on: [k1]\n");
        write_sp(t.path(), "TODO", "k1", "parent: m\n");
        let sps = load_sps(t.path());
        let st = program_state(&sps, "m");
        assert_eq!(views(&st, &sps)[1].waiting_on, ["k1"]);
    }

    #[test]
    fn listed_children_without_a_file_are_reported() {
        let t = tempfile::tempdir().unwrap();
        let list = "kind: program\nchildren:\n  - slug: k1\n  - slug: ghost\n";
        write_sp(t.path(), "TODO", "m", list);
        write_sp(t.path(), "TODO", "k1", "parent: m\n");
        let sps = load_sps(t.path());
        let picked = select(&sps, &Selection::Program("m".into())).unwrap();
        assert_eq!(
            unseen_children(&sps, &picked),
            [("m".to_string(), "ghost".to_string())]
        );
    }

    #[test]
    fn add_entries_validates_and_reopens() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["a"])).unwrap();
        let mut st = new_state(&sps, &picked, 3, 0);
        assert!(add_entries(&mut st, &sps, &["a".to_string()]).is_err());
        assert!(add_entries(&mut st, &sps, &["zz".to_string()]).is_err());
        add_entries(&mut st, &sps, &["b".to_string()]).unwrap();
        assert_eq!(st.entries.len(), 2);
        st.phase = Phase::Complete;
        add_entries(&mut st, &sps, &["c".to_string()]).unwrap();
        assert_eq!(st.phase, Phase::Running);
    }

    #[test]
    fn settle_marks_complete_and_stuck() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["c"])).unwrap();
        let mut st = new_state(&sps, &picked, 1, 0);
        assert_eq!(settle(&mut st, &sps), Next::Run("c".into()));
        assert_eq!(st.phase, Phase::Running);
        record_failure(&mut st, "c", "boom", false).unwrap();
        assert!(matches!(settle(&mut st, &sps), Next::Stuck(_)));
        assert_eq!(st.phase, Phase::Stuck);
        assert!(st.reason.contains("boom"));
        let mut st2 = new_state(&sps, &picked, 3, 0);
        move_to_done(t.path(), "c");
        let sps = load_sps(t.path());
        assert_eq!(settle(&mut st2, &sps), Next::Complete);
        assert_eq!(st2.phase, Phase::Complete);
    }

    #[test]
    fn state_roundtrips_through_disk() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["a", "b"])).unwrap();
        let mut st = new_state(&sps, &picked, 4, 42);
        record_failure(&mut st, "a", "why", false).unwrap();
        st.ordered = true;
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path(), "default").unwrap(), None);
        save(dir.path(), "default", &st).unwrap();
        assert_eq!(load(dir.path(), "default").unwrap(), Some(st.clone()));
        assert_eq!(load(dir.path(), "other").unwrap(), None);
        fs::write(state_file(dir.path(), "default"), "not json").unwrap();
        assert!(load(dir.path(), "default").is_err());
    }

    #[test]
    fn render_status_lists_each_entry() {
        let t = fixture();
        let sps = load_sps(t.path());
        let picked = select(&sps, &slugs(&["a", "b"])).unwrap();
        let st = new_state(&sps, &picked, 3, 0);
        let out = render_status(&st, &sps);
        assert!(out.contains("0/2 done"), "{out}");
        assert!(out.contains("b  waiting on a"), "{out}");
    }
}
