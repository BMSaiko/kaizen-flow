use crate::json::{self, Json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const CODE_EXTENSIONS: [&str; 5] = ["rs", "py", "js", "ts", "toml"];
const PY: &str = "py";
const EXEMPT_SEGMENTS: [&str; 4] = ["knowledge", "proofs", ".kaizen", "plans"];
const BLOCKED_PHASES: [&str; 4] = ["dr", "dp", "report", "reflect"];
const WRITE_TOOLS: [&str; 3] = ["Write", "Edit", "MultiEdit"];
const BRANCH_PREFIX: &str = "ref: refs/heads/agent/";
const MODE_VAR: &str = "KF_PHASE_GUARD";
const LOG_NAME: &str = "phase-guard.log";
const LOG_VAR: &str = "KF_PHASE_GUARD_LOG";

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub phase: String,
    pub file: String,
    pub message: String,
    pub root: PathBuf,
}

fn is_code(file: &str) -> bool {
    let path = Path::new(file);
    let by_extension = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| CODE_EXTENSIONS.contains(&e));
    by_extension
        && !path
            .components()
            .any(|c| EXEMPT_SEGMENTS.iter().any(|s| c.as_os_str() == *s))
}

pub fn decide(phase: &str, file: &str) -> Option<String> {
    if BLOCKED_PHASES.contains(&phase) && is_code(file) {
        return Some(format!(
            "phase-guard: phase {phase} does not allow writing code ({file}); \
             move to phase da with an approved plan (kf sp-journal inicio --fase da)"
        ));
    }
    None
}

fn branch_of(root: &Path) -> Option<String> {
    let git = root.join(".git");
    let head = if git.is_dir() {
        git.join("HEAD")
    } else {
        let text = std::fs::read_to_string(&git).ok()?;
        let dir = text.trim().strip_prefix("gitdir:")?.trim();
        PathBuf::from(dir).join("HEAD")
    };
    let text = std::fs::read_to_string(head).ok()?;
    text.trim().strip_prefix(BRANCH_PREFIX).map(str::to_string)
}

fn repo_root(cwd: &Path) -> Option<&Path> {
    cwd.ancestors().find(|d| d.join(".git").exists())
}

pub fn current_phase(cwd: &Path) -> Option<(String, PathBuf)> {
    let root = repo_root(cwd)?;
    let prefix = branch_of(root)?;
    let mut phases = Vec::new();
    for entry in std::fs::read_dir(root.join(".kaizen/estado"))
        .ok()?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(slug) = name.strip_suffix(".json") else {
            continue;
        };
        if !slug.starts_with(&prefix) {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).ok()?;
        let state = json::parse(&text).ok()?;
        if state.get("interrompido") == Some(&Json::Bool(true)) {
            continue;
        }
        phases.push(state.get("fase").and_then(Json::as_str)?.to_string());
    }
    match phases.as_slice() {
        [only] => Some((only.clone(), root.to_path_buf())),
        _ => None,
    }
}

pub fn evaluate(payload: &Json) -> Option<Hit> {
    let tool = payload.get("tool_name").and_then(Json::as_str)?;
    if !WRITE_TOOLS.contains(&tool) {
        return None;
    }
    let file = payload
        .get("tool_input")
        .and_then(|i| i.get("file_path"))
        .and_then(Json::as_str)?;
    let cwd = payload.get("cwd").and_then(Json::as_str)?;
    let (phase, root) = current_phase(Path::new(cwd))?;
    let message = decide(&phase, file)?;
    Some(Hit {
        phase,
        file: file.to_string(),
        message,
        root,
    })
}

fn log_hit(hit: &Hit, mode: &str, log: &Path) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        let _ = writeln!(
            f,
            "{secs}\t{mode}\t{}\t{}\t{}",
            hit.phase,
            hit.file,
            hit.root.display()
        );
    }
}

pub fn default_log() -> PathBuf {
    if let Some(path) = std::env::var_os(LOG_VAR) {
        return PathBuf::from(path);
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".local/share/kaizen-flow").join(LOG_NAME)
}

pub fn handle(mode: &str, text: &str) -> (u8, Option<String>) {
    handle_to(mode, text, &default_log())
}

pub fn handle_to(mode: &str, text: &str, log: &Path) -> (u8, Option<String>) {
    if mode == "off" {
        return (0, None);
    }
    let Ok(payload) = json::parse(if text.trim().is_empty() { "{}" } else { text }) else {
        return (0, None);
    };
    let Some(hit) = evaluate(&payload) else {
        return (0, None);
    };
    if mode == "enforce" {
        log_hit(&hit, "enforce", log);
        return (2, Some(hit.message));
    }
    log_hit(&hit, "shadow", log);
    (0, None)
}

pub fn run(_args: &[String]) -> u8 {
    let mode = std::env::var(MODE_VAR).unwrap_or_default();
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let (rc, message) = handle(&mode, &String::from_utf8_lossy(&bytes));
    if let Some(m) = message {
        let _ = writeln!(std::io::stderr(), "{m}");
    }
    rc
}

#[cfg(test)]
mod fixtures {
    use std::path::PathBuf;

    pub struct Repo {
        pub root: PathBuf,
    }

    impl Repo {
        pub fn new(label: &str, branch: &str, states: &[(&str, &str, bool)]) -> Repo {
            let root = std::env::temp_dir().join(format!(
                "phase-guard-{}-{}-{label}",
                std::process::id(),
                branch.replace('/', "_")
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join(".git")).unwrap();
            std::fs::write(
                root.join(".git/HEAD"),
                format!("ref: refs/heads/agent/{branch}\n"),
            )
            .unwrap();
            std::fs::create_dir_all(root.join(".kaizen/estado")).unwrap();
            for (slug, phase, interrupted) in states {
                std::fs::write(
                    root.join(format!(".kaizen/estado/{slug}.json")),
                    format!(
                        "{{\"slug\":\"{slug}\",\"fase\":\"{phase}\",\"interrompido\":{interrupted}}}"
                    ),
                )
                .unwrap();
            }
            Repo { root }
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    pub fn payload(tool: &str, cwd: &std::path::Path, file: &str) -> crate::json::Json {
        let text = format!(
            "{{\"tool_name\":\"{tool}\",\"cwd\":\"{}\",\"tool_input\":{{\"file_path\":\"{file}\"}}}}",
            cwd.display()
        );
        crate::json::parse(&text).unwrap()
    }
}

#[cfg(test)]
mod skeleton {
    use super::decide;

    #[test]
    fn denies_rust_code_in_the_research_phase() {
        let verdict = decide("dr", "/work/repo/src/lib.rs");
        assert!(verdict.is_some());
        assert!(verdict.unwrap().contains("dr"));
    }
}

#[cfg(test)]
mod matrix {
    use super::decide;

    const PY: &str = super::PY;

    fn code_files() -> Vec<String> {
        vec![
            "a.rs".to_string(),
            format!("b.{PY}"),
            "c.js".to_string(),
            "d.ts".to_string(),
            "e.toml".to_string(),
        ]
    }

    fn non_code_files() -> Vec<String> {
        vec![
            "/r/knowledge/projects/x/sp/Doing/a.md".to_string(),
            "/r/knowledge/projects/x/sp/proofs/y/provas.json".to_string(),
            "/r/.kaizen/estado/a.json".to_string(),
            "/r/knowledge/projects/x/plans/_draft/_PLAN_1.md".to_string(),
            "/r/README.md".to_string(),
            format!("/r/knowledge/scripts/tool.{PY}"),
        ]
    }

    #[test]
    fn blocked_phases_deny_code_files() {
        for phase in ["dr", "dp", "report", "reflect"] {
            for file in code_files() {
                assert!(
                    decide(phase, &format!("/r/src/{file}")).is_some(),
                    "{phase} {file}"
                );
            }
        }
    }

    #[test]
    fn working_phases_allow_code_files() {
        for phase in ["da", "gates", "auditar", "review", "docs", "ship"] {
            for file in code_files() {
                assert!(
                    decide(phase, &format!("/r/src/{file}")).is_none(),
                    "{phase} {file}"
                );
            }
        }
    }

    #[test]
    fn never_denies_sp_proofs_state_plans_or_prose() {
        for phase in ["dr", "dp", "report", "reflect", "da"] {
            for file in non_code_files() {
                assert!(decide(phase, &file).is_none(), "{phase} {file}");
            }
        }
    }

    #[test]
    fn unknown_or_skipped_phases_never_block() {
        for phase in ["", "skip", "grill", "commit", "nonsense"] {
            assert!(decide(phase, "/r/src/lib.rs").is_none(), "{phase}");
        }
    }
}

#[cfg(test)]
mod resolve {
    use super::fixtures::{payload, Repo};
    use super::{current_phase, evaluate};
    use std::time::Instant;

    const SLUG: &str = "kaizenflow-ordem-fases-enforce-2026-12-10";
    const BRANCH: &str = "kaizenflow-ordem-fases-enforce";

    #[test]
    fn single_match_yields_the_phase_and_denies_code() {
        let repo = Repo::new("single", BRANCH, &[(SLUG, "dp", false)]);
        let hit = evaluate(&payload("Write", &repo.root, "/r/src/lib.rs")).unwrap();
        assert_eq!(hit.phase, "dp");
        assert!(hit.message.contains("dp"));
    }

    #[test]
    fn plan_and_sp_writes_pass_in_the_same_state() {
        let repo = Repo::new("prose", BRANCH, &[(SLUG, "dp", false)]);
        assert!(evaluate(&payload(
            "Write",
            &repo.root,
            "/r/knowledge/x/plans/_draft/p.md"
        ))
        .is_none());
    }

    #[test]
    fn ambiguity_is_allowed() {
        let repo = Repo::new(
            "ambiguous",
            BRANCH,
            &[
                (SLUG, "dp", false),
                ("kaizenflow-ordem-fases-enforce-2026-12-11", "dr", false),
            ],
        );
        assert!(current_phase(&repo.root).is_none());
        assert!(evaluate(&payload("Write", &repo.root, "/r/src/lib.rs")).is_none());
    }

    #[test]
    fn interrupted_state_is_ignored() {
        let repo = Repo::new("interrupted", BRANCH, &[(SLUG, "dr", true)]);
        assert!(current_phase(&repo.root).is_none());
    }

    #[test]
    fn corrupt_state_fails_open() {
        let repo = Repo::new("corrupt", BRANCH, &[(SLUG, "dr", false)]);
        std::fs::write(
            repo.root.join(format!(".kaizen/estado/{SLUG}.json")),
            "{not json",
        )
        .unwrap();
        assert!(evaluate(&payload("Write", &repo.root, "/r/src/lib.rs")).is_none());
    }

    #[test]
    fn missing_state_directory_fails_open() {
        let repo = Repo::new("nostate", BRANCH, &[]);
        std::fs::remove_dir_all(repo.root.join(".kaizen")).unwrap();
        assert!(evaluate(&payload("Write", &repo.root, "/r/src/lib.rs")).is_none());
    }

    #[test]
    fn non_agent_branch_and_non_repo_cwd_fail_open() {
        let repo = Repo::new("master", BRANCH, &[(SLUG, "dr", false)]);
        std::fs::write(repo.root.join(".git/HEAD"), "ref: refs/heads/master\n").unwrap();
        assert!(evaluate(&payload("Write", &repo.root, "/r/src/lib.rs")).is_none());
        let plain = std::env::temp_dir().join(format!("phase-guard-plain-{}", std::process::id()));
        std::fs::create_dir_all(&plain).unwrap();
        assert!(evaluate(&payload("Write", &plain, "/r/src/lib.rs")).is_none());
        let _ = std::fs::remove_dir_all(&plain);
    }

    #[test]
    fn worktree_gitdir_file_is_followed() {
        let repo = Repo::new("wt", BRANCH, &[(SLUG, "dr", false)]);
        let real = repo.root.join("real-git");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(
            real.join("HEAD"),
            format!("ref: refs/heads/agent/{BRANCH}\n"),
        )
        .unwrap();
        std::fs::remove_dir_all(repo.root.join(".git")).unwrap();
        std::fs::write(
            repo.root.join(".git"),
            format!("gitdir: {}\n", real.display()),
        )
        .unwrap();
        assert!(evaluate(&payload("Edit", &repo.root, "/r/src/lib.rs")).is_some());
    }

    #[test]
    fn subdirectory_cwd_resolves_to_the_repo_root() {
        let repo = Repo::new("subdir", BRANCH, &[(SLUG, "dr", false)]);
        let sub = repo.root.join("rust/kf-vault");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(evaluate(&payload("Write", &sub, "/r/src/lib.rs")).is_some());
    }

    #[test]
    fn other_tools_and_missing_fields_are_ignored() {
        let repo = Repo::new("tools", BRANCH, &[(SLUG, "dr", false)]);
        assert!(evaluate(&payload("Bash", &repo.root, "/r/src/lib.rs")).is_none());
        let bare = crate::json::parse("{\"tool_name\":\"Write\"}").unwrap();
        assert!(evaluate(&bare).is_none());
    }

    #[test]
    fn one_call_stays_under_ten_milliseconds() {
        let repo = Repo::new("latency", BRANCH, &[(SLUG, "dr", false)]);
        let p = payload("Write", &repo.root, "/r/src/lib.rs");
        let start = Instant::now();
        let _ = evaluate(&p);
        assert!(start.elapsed().as_millis() < 10);
    }
}

#[cfg(test)]
mod modes {
    use super::fixtures::Repo;
    use super::handle_to;

    const SLUG: &str = "kaizenflow-ordem-fases-enforce-2026-12-10";
    const BRANCH: &str = "kaizenflow-ordem-fases-enforce";

    fn input(repo: &Repo, file: &str) -> String {
        format!(
            "{{\"tool_name\":\"Write\",\"cwd\":\"{}\",\"tool_input\":{{\"file_path\":\"{file}\"}}}}",
            repo.root.display()
        )
    }

    fn log_path(repo: &Repo) -> std::path::PathBuf {
        repo.root.join("durable/phase-guard.log")
    }

    fn run(repo: &Repo, mode: &str, text: &str) -> (u8, Option<String>) {
        handle_to(mode, text, &log_path(repo))
    }

    fn log_of(repo: &Repo) -> String {
        std::fs::read_to_string(log_path(repo)).unwrap_or_default()
    }

    #[test]
    fn enforce_blocks_with_rc_2_and_names_the_phase() {
        let repo = Repo::new("enforce", BRANCH, &[(SLUG, "dp", false)]);
        let (rc, message) = run(&repo, "enforce", &input(&repo, "/r/src/lib.rs"));
        assert_eq!(rc, 2);
        assert!(message.unwrap().contains("phase dp"));
        assert!(log_of(&repo).contains("enforce\tdp\t/r/src/lib.rs"));
    }

    #[test]
    fn shadow_and_default_log_without_blocking() {
        let repo = Repo::new("shadow", BRANCH, &[(SLUG, "dr", false)]);
        for mode in ["shadow", ""] {
            assert_eq!(run(&repo, mode, &input(&repo, "/r/src/lib.rs")), (0, None));
        }
        assert_eq!(log_of(&repo).matches("shadow\tdr").count(), 2);
    }

    #[test]
    fn off_and_garbage_input_never_block_or_log() {
        let repo = Repo::new("off", BRANCH, &[(SLUG, "dr", false)]);
        assert_eq!(run(&repo, "off", &input(&repo, "/r/src/lib.rs")), (0, None));
        assert_eq!(run(&repo, "enforce", "{not json"), (0, None));
        assert_eq!(run(&repo, "enforce", ""), (0, None));
        assert!(log_of(&repo).is_empty());
    }

    #[test]
    fn log_lives_outside_the_worktree_and_names_its_root() {
        let repo = Repo::new("durable", BRANCH, &[(SLUG, "dr", false)]);
        let outside =
            std::env::temp_dir().join(format!("phase-guard-log-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&outside);
        handle_to("shadow", &input(&repo, "/r/src/lib.rs"), &outside);
        let root = repo.root.display().to_string();
        drop(repo);
        let text = std::fs::read_to_string(&outside).unwrap();
        let _ = std::fs::remove_file(&outside);
        assert!(text.contains("shadow\tdr\t/r/src/lib.rs\t"));
        assert!(text.trim_end().ends_with(&root));
    }

    #[test]
    fn allowed_writes_leave_no_log_line() {
        let repo = Repo::new("allowed", BRANCH, &[(SLUG, "da", false)]);
        assert_eq!(
            run(&repo, "enforce", &input(&repo, "/r/src/lib.rs")),
            (0, None)
        );
        assert!(log_of(&repo).is_empty());
    }
}
