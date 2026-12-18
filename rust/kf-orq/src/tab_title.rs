use crate::pane_backend::{current_pane, Output, Runner, SystemRunner};
use std::time::Duration;

const MAX_LEN: usize = 40;

pub(crate) fn sanitize(text: &str) -> String {
    let lower = text.to_lowercase().replace(".md", "");
    let mut slug = String::new();
    let mut pending = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending && !slug.is_empty() {
                slug.push('-');
            }
            pending = false;
            slug.push(c);
        } else {
            pending = true;
        }
    }
    let slug = strip_trailing_date(&slug);
    let cut: String = slug.chars().take(MAX_LEN).collect();
    cut.trim_matches('-').to_string()
}

fn strip_trailing_date(slug: &str) -> String {
    let chars: Vec<char> = slug.chars().collect();
    let n = chars.len();
    if n >= 10 {
        let ok = chars[n - 10..].iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == '-',
            _ => c.is_ascii_digit(),
        });
        if ok {
            let head: String = chars[..n - 10].iter().collect();
            return head.strip_suffix('-').unwrap_or(&head).to_string();
        }
    }
    slug.to_string()
}

pub(crate) fn title_argv(backend: &str, pane: &str, title: &str) -> Vec<String> {
    let v: Vec<&str> = match backend {
        "wezterm" => vec![
            "wezterm",
            "cli",
            "--no-auto-start",
            "set-tab-title",
            "--pane-id",
            pane,
            title,
        ],
        "herdr" => vec!["herdr", "pane", "rename", pane, title],
        _ => vec!["tmux", "rename-window", "-t", pane, title],
    };
    v.into_iter().map(String::from).collect()
}

pub(crate) fn set_title(
    slug: &str,
    pane: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
    runner: &dyn Runner,
) -> bool {
    let current = current_pane(env);
    let pane_arg = pane.filter(|p| !p.is_empty());
    let backend = match (&current, pane_arg) {
        (Some((b, _)), _) => *b,
        (None, Some(_)) => "wezterm",
        (None, None) => return false,
    };
    let pane_id = match pane_arg {
        Some(p) => p.to_string(),
        None => current.map(|(_, id)| id).unwrap_or_default(),
    };
    let title = sanitize(slug);
    if pane_id.is_empty() || title.is_empty() {
        return false;
    }
    let argv = title_argv(backend, &pane_id, &title);
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    matches!(runner.run(&refs, &[]), Ok(Output { rc: 0, .. }))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut slug: Option<&str> = None;
    let mut pane: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                return (
                    "usage: kf tab-title <slug> [--pane N]\n".to_string(),
                    String::new(),
                    0,
                )
            }
            "--pane" => pane = it.next().cloned(),
            s if s.starts_with("--pane=") => pane = Some(s["--pane=".len()..].to_string()),
            s if slug.is_none() => slug = Some(s),
            _ => {
                return (
                    String::new(),
                    "usage: kf tab-title <slug> [--pane N]\n".to_string(),
                    2,
                )
            }
        }
    }
    let Some(slug) = slug else {
        return (
            String::new(),
            "usage: kf tab-title <slug> [--pane N]\n".to_string(),
            2,
        );
    };
    let env = |k: &str| std::env::var(k).ok();
    let runner = SystemRunner::new(Duration::from_secs(10));
    set_title(slug, pane.as_deref(), &env, &runner);
    let title = sanitize(slug);
    let out = if title.is_empty() {
        String::new()
    } else {
        format!("/rename {title}\n")
    };
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        seen: RefCell<Vec<Vec<String>>>,
        rc: i32,
        fail: bool,
    }

    impl Runner for Fake {
        fn run(&self, argv: &[&str], _: &[&str]) -> Result<Output, String> {
            self.seen
                .borrow_mut()
                .push(argv.iter().map(|s| s.to_string()).collect());
            if self.fail {
                return Err("boom".into());
            }
            Ok(Output {
                rc: self.rc,
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    fn fake(rc: i32, fail: bool) -> Fake {
        Fake {
            seen: RefCell::new(vec![]),
            rc,
            fail,
        }
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn sanitize_basic() {
        assert_eq!(sanitize("Renomear Sessão/Tab!"), "renomear-sess-o-tab");
        assert_eq!(
            sanitize("renomear-sessao-tab-ao-arrancar-2026-10-26.md"),
            "renomear-sessao-tab-ao-arrancar"
        );
    }

    #[test]
    fn strip_trailing_date_handles_non_ascii_without_panic() {
        assert_eq!(strip_trailing_date("sess-2026-10-26"), "sess");
        assert_eq!(strip_trailing_date("sedução-2026-10-26"), "sedução");
        assert_eq!(strip_trailing_date("xããããã"), "xããããã");
        assert_eq!(strip_trailing_date("sedução"), "sedução");
    }

    #[test]
    fn sanitize_truncates() {
        let s = format!("{}-{}", "a".repeat(30), "b".repeat(30));
        let out = sanitize(&s);
        assert!(out.len() <= 40);
        assert!(!out.ends_with('-'));
    }

    #[test]
    fn no_pane_does_nothing() {
        let r = fake(0, false);
        assert!(!set_title("x", None, &no_env, &r));
        assert!(r.seen.borrow().is_empty());
    }

    #[test]
    fn spawn_error_is_false() {
        assert!(!set_title("x", Some("3"), &no_env, &fake(0, true)));
    }

    #[test]
    fn nonzero_rc_is_false() {
        assert!(!set_title("x", Some("3"), &no_env, &fake(1, false)));
    }

    #[test]
    fn wezterm_argv_from_env() {
        let r = fake(0, false);
        let env = |k: &str| (k == "WEZTERM_PANE").then(|| "7".to_string());
        assert!(set_title("meu slug", None, &env, &r));
        assert_eq!(
            r.seen.borrow()[0],
            vec![
                "wezterm",
                "cli",
                "--no-auto-start",
                "set-tab-title",
                "--pane-id",
                "7",
                "meu-slug"
            ]
        );
    }

    #[test]
    fn explicit_pane_without_multiplexer_uses_wezterm() {
        let r = fake(0, false);
        assert!(set_title("abc", Some("3"), &no_env, &r));
        assert_eq!(r.seen.borrow()[0][0], "wezterm");
    }

    #[test]
    fn herdr_and_tmux_argv() {
        assert_eq!(
            title_argv("herdr", "p1", "t"),
            vec!["herdr", "pane", "rename", "p1", "t"]
        );
        assert_eq!(
            title_argv("tmux", "%2", "t"),
            vec!["tmux", "rename-window", "-t", "%2", "t"]
        );
    }

    #[test]
    fn run_without_slug_is_usage() {
        assert_eq!(run(&[]).2, 2);
    }
}
