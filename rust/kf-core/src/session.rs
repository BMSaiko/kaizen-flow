use std::path::PathBuf;

pub const SESSION_ID_VARS: [&str; 3] = ["KF_SESSION_ID", "CLAUDE_CODE_SESSION_ID", "PI_SESSION_ID"];
pub const PANE_VARS: [&str; 4] = ["KF_PANE", "HERDR_PANE_ID", "WEZTERM_PANE", "TMUX_PANE"];
pub const HARNESS_PID_VARS: [&str; 2] = ["KF_HARNESS_PID", "CLAUDE_PID"];
pub const CONTEXT_LIMIT_VARS: [&str; 2] = ["KF_CONTEXT_LIMIT", "CLAUDE_CONTEXT_LIMIT"];
pub const PROJECT_DIR_VARS: [&str; 2] = ["KF_PROJECT_DIR", "CLAUDE_PROJECT_DIR"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: Option<String>,
    pub pane: Option<String>,
    pub pid: i64,
    pub context_limit: Option<String>,
    pub project_dir: PathBuf,
}

pub fn first(getter: &dyn Fn(&str) -> Option<String>, vars: &[&str]) -> Option<String> {
    vars.iter()
        .find_map(|k| getter(k).filter(|v| !v.is_empty()))
}

pub fn parent_pid() -> i64 {
    #[cfg(unix)]
    {
        std::os::unix::process::parent_id() as i64
    }
    #[cfg(not(unix))]
    {
        std::process::id() as i64
    }
}

pub fn resolve_with(getter: &dyn Fn(&str) -> Option<String>, ppid: i64, cwd: PathBuf) -> Session {
    let pid = first(getter, &HARNESS_PID_VARS)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(ppid);
    Session {
        id: first(getter, &SESSION_ID_VARS),
        pane: first(getter, &PANE_VARS),
        pid,
        context_limit: first(getter, &CONTEXT_LIMIT_VARS),
        project_dir: first(getter, &PROJECT_DIR_VARS).map_or(cwd, PathBuf::from),
    }
}

pub fn resolve() -> Session {
    resolve_with(
        &|k| std::env::var(k).ok(),
        parent_pid(),
        std::env::current_dir().unwrap_or_default(),
    )
}

pub fn session_id() -> Option<String> {
    first(&|k| std::env::var(k).ok(), &SESSION_ID_VARS)
}

pub fn pane() -> Option<String> {
    first(&|k| std::env::var(k).ok(), &PANE_VARS)
}

pub fn harness_pid() -> Option<i64> {
    first(&|k| std::env::var(k).ok(), &HARNESS_PID_VARS).and_then(|v| v.parse().ok())
}

pub fn context_limit() -> Option<String> {
    first(&|k| std::env::var(k).ok(), &CONTEXT_LIMIT_VARS)
}

pub fn project_dir() -> Option<String> {
    first(&|k| std::env::var(k).ok(), &PROJECT_DIR_VARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn run(pairs: &[(&str, &str)]) -> Session {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        resolve_with(&|k| map.get(k).cloned(), 42, PathBuf::from("/cwd"))
    }

    #[test]
    fn null_mode_falls_back() {
        let s = run(&[]);
        assert_eq!(s.id, None);
        assert_eq!(s.pane, None);
        assert_eq!(s.pid, 42);
        assert_eq!(s.context_limit, None);
        assert_eq!(s.project_dir, PathBuf::from("/cwd"));
    }

    #[test]
    fn kf_wins_over_harness() {
        let s = run(&[
            ("KF_SESSION_ID", "k"),
            ("CLAUDE_CODE_SESSION_ID", "c"),
            ("PI_SESSION_ID", "p"),
            ("KF_PANE", "kp"),
            ("HERDR_PANE_ID", "h"),
            ("KF_HARNESS_PID", "7"),
            ("CLAUDE_PID", "8"),
            ("KF_CONTEXT_LIMIT", "1"),
            ("CLAUDE_CONTEXT_LIMIT", "2"),
            ("KF_PROJECT_DIR", "/k"),
            ("CLAUDE_PROJECT_DIR", "/c"),
        ]);
        assert_eq!(s.id.as_deref(), Some("k"));
        assert_eq!(s.pane.as_deref(), Some("kp"));
        assert_eq!(s.pid, 7);
        assert_eq!(s.context_limit.as_deref(), Some("1"));
        assert_eq!(s.project_dir, PathBuf::from("/k"));
    }

    #[test]
    fn known_harness_used_in_order() {
        let s = run(&[
            ("PI_SESSION_ID", "p"),
            ("WEZTERM_PANE", "w"),
            ("TMUX_PANE", "t"),
            ("CLAUDE_PID", "9"),
            ("CLAUDE_PROJECT_DIR", "/c"),
        ]);
        assert_eq!(s.id.as_deref(), Some("p"));
        assert_eq!(s.pane.as_deref(), Some("w"));
        assert_eq!(s.pid, 9);
        assert_eq!(s.project_dir, PathBuf::from("/c"));
        let s = run(&[("CLAUDE_CODE_SESSION_ID", "c"), ("PI_SESSION_ID", "p")]);
        assert_eq!(s.id.as_deref(), Some("c"));
    }

    #[test]
    fn empty_and_invalid_values_are_skipped() {
        let s = run(&[
            ("KF_SESSION_ID", ""),
            ("PI_SESSION_ID", "p"),
            ("KF_HARNESS_PID", "abc"),
        ]);
        assert_eq!(s.id.as_deref(), Some("p"));
        assert_eq!(s.pid, 42);
    }
}
