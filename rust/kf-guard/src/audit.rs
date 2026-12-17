use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

fn check(name: &str, ok: bool, detail: impl Into<String>) -> Check {
    Check {
        name: name.to_string(),
        ok,
        detail: detail.into(),
    }
}

fn mode_of(path: &Path) -> Option<u32> {
    std::fs::metadata(path)
        .ok()
        .map(|m| m.permissions().mode() & 0o777)
}

fn secrets_dir(home: &Path) -> Check {
    let dir = home.join(".config/secrets");
    match mode_of(&dir) {
        None => check("secrets-dir-mode", true, "absent"),
        Some(m) => check("secrets-dir-mode", m & 0o077 == 0, format!("{m:o}")),
    }
}

fn env_files(code_root: &Path) -> Check {
    let mut bad = Vec::new();
    if let Ok(rd) = std::fs::read_dir(code_root) {
        for repo in rd.flatten() {
            let Ok(files) = std::fs::read_dir(repo.path()) else {
                continue;
            };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                let is_env = name == ".env" || name.starts_with(".env.");
                let safe = matches!(
                    name.as_str(),
                    ".env.example" | ".env.sample" | ".env.template" | ".env.dist"
                );
                if is_env && !safe && mode_of(&f.path()).is_some_and(|m| m & 0o077 != 0) {
                    bad.push(format!("{}/{}", repo.file_name().to_string_lossy(), name));
                }
            }
        }
    }
    check("env-files-mode", bad.is_empty(), bad.join(","))
}

fn history(home: &Path) -> Check {
    let hits = std::fs::read(home.join(".bash_history"))
        .map(|b| {
            String::from_utf8_lossy(&b)
                .lines()
                .filter(|l| kf_core::secret_scan::scan_line(l).is_some())
                .count()
        })
        .unwrap_or(0);
    check("bash-history-clean", hits == 0, format!("{hits} lines"))
}

fn ssh_keys(home: &Path) -> Check {
    let mut open = Vec::new();
    if let Ok(rd) = std::fs::read_dir(home.join(".ssh")) {
        for f in rd.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if !name.starts_with("id_") || name.ends_with(".pub") {
                continue;
            }
            let unlocked = Command::new("ssh-keygen")
                .args(["-y", "-P", "", "-f"])
                .arg(f.path())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if unlocked {
                open.push(name);
            }
        }
    }
    check("ssh-keys-passphrase", open.is_empty(), open.join(","))
}

fn ssh_agent() -> Check {
    let set = std::env::var("SSH_AUTH_SOCK").is_ok_and(|v| !v.is_empty());
    check("ssh-agent", set, if set { "set" } else { "unset" })
}

fn settings_text(home: &Path) -> String {
    std::fs::read_to_string(home.join(".claude/settings.json")).unwrap_or_default()
}

fn settings_deny(home: &Path) -> Check {
    let text = settings_text(home);
    let missing: Vec<&str> = [".env", ".config/secrets", ".ssh", ".credentials.json"]
        .into_iter()
        .filter(|p| !text.contains(p))
        .collect();
    check("settings-deny", missing.is_empty(), missing.join(","))
}

fn hook_wired(home: &Path) -> Check {
    let ok = settings_text(home).contains("kf guard");
    check("guard-hook-wired", ok, if ok { "wired" } else { "missing" })
}

fn push_guard_wired(home: &Path) -> Check {
    let ok = settings_text(home).contains("kf push-guard");
    check(
        "push-guard-hook-wired",
        ok,
        if ok { "wired" } else { "missing" },
    )
}

fn accepted(home: &Path) -> Vec<String> {
    std::fs::read_to_string(home.join(".config/kf-guard/accepted"))
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn audit(home: &Path, code_root: &Path) -> Vec<Check> {
    let accepted = accepted(home);
    raw_audit(home, code_root)
        .into_iter()
        .map(|mut c| {
            if !c.ok && accepted.contains(&c.name) {
                c.ok = true;
                c.detail = format!("accepted risk: {}", c.detail);
            }
            c
        })
        .collect()
}

fn raw_audit(home: &Path, code_root: &Path) -> Vec<Check> {
    vec![
        secrets_dir(home),
        env_files(code_root),
        history(home),
        ssh_keys(home),
        ssh_agent(),
        settings_deny(home),
        hook_wired(home),
        push_guard_wired(home),
    ]
}

pub fn render(checks: &[Check]) -> String {
    checks
        .iter()
        .map(|c| {
            format!(
                "{} {} {}\n",
                if c.ok { "ok  " } else { "FAIL" },
                c.name,
                c.detail
            )
        })
        .collect()
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    let mut code_root = std::env::var("SB_CODE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join("Documents/code"));
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--home" => {
                if let Some(v) = it.next() {
                    home = PathBuf::from(v);
                    code_root = home.join("Documents/code");
                }
            }
            "--code-root" => {
                if let Some(v) = it.next() {
                    code_root = PathBuf::from(v);
                }
            }
            _ => {}
        }
    }
    let checks = audit(&home, &code_root);
    let failed = checks.iter().filter(|c| !c.ok).count();
    let out = render(&checks);
    if failed == 0 {
        (out, String::new(), 0)
    } else {
        (out, format!("guard audit: {failed} failing\n"), 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-audit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn chmod(p: &Path, m: u32) {
        fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    }

    #[test]
    fn audit_flags_open_secrets_dir_and_env_file() {
        let home = tmp("a");
        let code = home.join("Documents/code");
        fs::create_dir_all(home.join(".config/secrets")).unwrap();
        chmod(&home.join(".config/secrets"), 0o755);
        fs::create_dir_all(code.join("app")).unwrap();
        fs::write(code.join("app/.env.local"), "x").unwrap();
        chmod(&code.join("app/.env.local"), 0o644);
        fs::write(code.join("app/.env.example"), "x").unwrap();
        chmod(&code.join("app/.env.example"), 0o644);
        let checks = audit(&home, &code);
        let by = |n: &str| checks.iter().find(|c| c.name == n).unwrap().clone();
        assert!(!by("secrets-dir-mode").ok);
        assert_eq!(by("env-files-mode").detail, "app/.env.local");
        chmod(&home.join(".config/secrets"), 0o700);
        chmod(&code.join("app/.env.local"), 0o600);
        let checks = audit(&home, &code);
        assert!(
            checks
                .iter()
                .find(|c| c.name == "secrets-dir-mode")
                .unwrap()
                .ok
        );
        assert!(
            checks
                .iter()
                .find(|c| c.name == "env-files-mode")
                .unwrap()
                .ok
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn audit_counts_history_hits_without_printing_values() {
        let home = tmp("b");
        let key = format!("{}{}", "ghp_", "abcdefghijklmnop1234");
        fs::write(home.join(".bash_history"), format!("ls\nexport X={key}\n")).unwrap();
        let checks = audit(&home, &home.join("none"));
        let h = checks
            .iter()
            .find(|c| c.name == "bash-history-clean")
            .unwrap();
        assert!(!h.ok);
        assert_eq!(h.detail, "1 lines");
        assert!(!render(&checks).contains("abcdefghijklmnop"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn audit_requires_deny_entries_and_hook_in_settings() {
        let home = tmp("c");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let checks = audit(&home, &home.join("none"));
        assert!(
            !checks
                .iter()
                .find(|c| c.name == "settings-deny")
                .unwrap()
                .ok
        );
        assert!(
            !checks
                .iter()
                .find(|c| c.name == "guard-hook-wired")
                .unwrap()
                .ok
        );
        fs::write(
            home.join(".claude/settings.json"),
            r#"{"deny":[".env",".config/secrets",".ssh",".credentials.json"],"c":"kf guard","d":"kf push-guard"}"#,
        )
        .unwrap();
        let checks = audit(&home, &home.join("none"));
        assert!(
            checks
                .iter()
                .find(|c| c.name == "settings-deny")
                .unwrap()
                .ok
        );
        assert!(
            checks
                .iter()
                .find(|c| c.name == "guard-hook-wired")
                .unwrap()
                .ok
        );
        assert!(
            checks
                .iter()
                .find(|c| c.name == "push-guard-hook-wired")
                .unwrap()
                .ok
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn audit_run_returns_rc_one_when_failing() {
        let home = tmp("d");
        let (out, _, rc) = run(&["--home".into(), home.display().to_string()]);
        assert_eq!(rc, 1);
        assert!(out.contains("FAIL guard-hook-wired"));
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod accepted_tests {
    use super::*;

    #[test]
    fn accepted_checks_pass_with_marker_and_others_still_fail() {
        let dir = std::env::temp_dir().join(format!("kf-guard-acc-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".config/kf-guard")).unwrap();
        std::fs::write(
            dir.join(".config/kf-guard/accepted"),
            "ssh-agent\nssh-keys-passphrase\n",
        )
        .unwrap();
        let checks = audit(&dir, &dir.join("code"));
        let agent = checks.iter().find(|c| c.name == "ssh-agent").unwrap();
        assert!(agent.ok);
        assert!(agent.detail.starts_with("accepted risk"));
        let hook = checks
            .iter()
            .find(|c| c.name == "guard-hook-wired")
            .unwrap();
        assert!(!hook.ok);
        std::fs::remove_dir_all(&dir).ok();
    }
}
