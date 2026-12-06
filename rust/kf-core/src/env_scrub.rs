const EXPLICIT: [&str; 8] = [
    "OPENROUTER_API_KEY",
    "WOKWI_CLI_TOKEN",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "NPM_TOKEN",
    "CARGO_REGISTRY_TOKEN",
    "SSH_PRIVATE_KEY",
];

const SUFFIXES: [&str; 8] = [
    "_API_KEY",
    "_TOKEN",
    "_SECRET",
    "_SECRET_KEY",
    "_PASSWORD",
    "_PASSWD",
    "_CREDENTIALS",
    "_PRIVATE_KEY",
];

const ALWAYS_KEEP: [&str; 5] = [
    "SSH_AUTH_SOCK",
    "KF_GUARD",
    "KF_GUARD_CONTEXT",
    "KF_GUARD_LOG",
    "KF_ENV_KEEP",
];

pub fn is_sensitive(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if ALWAYS_KEEP.contains(&upper.as_str()) {
        return false;
    }
    EXPLICIT.contains(&upper.as_str()) || SUFFIXES.iter().any(|s| upper.ends_with(s))
}

pub fn names_to_remove<I: IntoIterator<Item = String>>(names: I, keep: &str) -> Vec<String> {
    let kept: Vec<&str> = keep
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    names
        .into_iter()
        .filter(|n| is_sensitive(n) && !kept.contains(&n.as_str()))
        .collect()
}

pub fn scrubbed_names() -> Vec<String> {
    let keep = std::env::var("KF_ENV_KEEP").unwrap_or_default();
    names_to_remove(std::env::vars().map(|(k, _)| k), &keep)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let Some(pos) = args.iter().position(|a| a == "--") else {
        return (
            String::new(),
            "usage: kf env-scrub -- <command> [args]\n".into(),
            2,
        );
    };
    let Some((program, rest)) = args[pos + 1..].split_first() else {
        return (
            String::new(),
            "usage: kf env-scrub -- <command> [args]\n".into(),
            2,
        );
    };
    let mut command = std::process::Command::new(program);
    command.args(rest);
    for name in scrubbed_names() {
        command.env_remove(name);
    }
    match command.status() {
        Ok(status) => (String::new(), String::new(), status.code().unwrap_or(1)),
        Err(e) => (String::new(), format!("env-scrub: {program}: {e}\n"), 127),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_scrub_flags_known_and_pattern_names() {
        for name in [
            "OPENROUTER_API_KEY",
            "WOKWI_CLI_TOKEN",
            "CLAUDE_CODE_MESSAGING_TOKEN",
            "AWS_SECRET_ACCESS_KEY_X_TOKEN",
            "MY_SERVICE_PASSWORD",
            "foo_api_key",
            "STRIPE_SECRET_KEY",
        ] {
            assert!(is_sensitive(name), "{name}");
        }
    }

    #[test]
    fn env_scrub_keeps_normal_and_whitelisted_names() {
        for name in [
            "PATH",
            "HOME",
            "SSH_AUTH_SOCK",
            "KF_GUARD",
            "KEYBOARD",
            "TOKENIZERS_PARALLELISM",
            "XDG_RUNTIME_DIR",
            "WEZTERM_PANE",
            "SB_CODE_ROOT",
        ] {
            assert!(!is_sensitive(name), "{name}");
        }
    }

    #[test]
    fn env_scrub_names_to_remove_honours_keep_list() {
        let names = vec![
            "PATH".to_string(),
            "OPENROUTER_API_KEY".to_string(),
            "GH_TOKEN".to_string(),
        ];
        let removed = names_to_remove(names, "OPENROUTER_API_KEY");
        assert_eq!(removed, vec!["GH_TOKEN".to_string()]);
    }

    #[test]
    fn env_scrub_command_hides_secrets_from_child() {
        std::env::set_var("KF_TEST_SCRUB_TOKEN", "value");
        let args: Vec<String> = ["--", "sh", "-c", "test -z \"$KF_TEST_SCRUB_TOKEN\""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (_, _, rc) = run(&args);
        assert_eq!(rc, 0);
        let args: Vec<String> = ["--", "sh", "-c", "test -n \"$HOME\""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(run(&args).2, 0);
        assert_eq!(run(&["--".to_string()]).2, 2);
    }
}
