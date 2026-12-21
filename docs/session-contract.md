# Session contract

All session, pane, pid, context-limit and project-dir lookups go through `kf_core::session`.
Precedence: `KF_*` > known harness variable > fallback.

| Field | Variables (in order) | Fallback |
|---|---|---|
| session id | `KF_SESSION_ID`, `CLAUDE_CODE_SESSION_ID`, `PI_SESSION_ID` | none |
| pane | `KF_PANE`, `HERDR_PANE_ID`, `WEZTERM_PANE`, `TMUX_PANE` | none |
| harness pid | `KF_HARNESS_PID`, `CLAUDE_PID` | parent pid (unix), own pid otherwise |
| context limit | `KF_CONTEXT_LIMIT`, `CLAUDE_CONTEXT_LIMIT` | built-in default |
| project dir | `KF_PROJECT_DIR`, `CLAUDE_PROJECT_DIR` | current dir |

Pane backends (herdr, wezterm, tmux) keep reading their own variable as adapters.
`rust/kf-core/tests/session_neutrality.rs` fails if a harness variable appears outside the module.
