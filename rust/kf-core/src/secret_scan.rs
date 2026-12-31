use regex::Regex;

pub const ALLOW_FILE: &str = ".kf-secret-allow";

const SENSITIVE_NAMES: [&str; 6] = [".env", ".pem", ".p12", ".pfx", "id_rsa", ".key"];

const SAFE_NAMES: [&str; 4] = [".env.example", ".env.sample", ".env.template", ".env.dist"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    pub line: usize,
    pub rule: String,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Allowlist {
    paths: Vec<String>,
    fragments: Vec<String>,
}

impl Allowlist {
    pub(crate) fn parse(text: &str) -> Self {
        let mut list = Allowlist::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("path:") {
                list.paths.push(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("contains:") {
                list.fragments.push(rest.trim().to_string());
            }
        }
        list
    }

    fn allows_path(&self, path: &str) -> bool {
        self.paths
            .iter()
            .any(|p| path == p || path.ends_with(&format!("/{p}")) || path.starts_with(p))
    }

    fn allows_line(&self, line: &str) -> bool {
        self.fragments
            .iter()
            .any(|f| !f.is_empty() && line.contains(f))
    }
}

fn compiled() -> [(&'static str, &'static Regex); 11] {
    [
        ("openai-key", crate::rx!(r"\bsk-[A-Za-z0-9_-]{16,}")),
        ("github-token", crate::rx!(r"\bgh[pousr]_[A-Za-z0-9]{16,}")),
        ("github-pat", crate::rx!(r"\bgithub_pat_[A-Za-z0-9_]{20,}")),
        ("aws-access-key", crate::rx!(r"\bAKIA[0-9A-Z]{16}\b")),
        ("slack-token", crate::rx!(r"\bxox[abprs]-[A-Za-z0-9-]{8,}")),
        (
            "jwt",
            crate::rx!(r"\beyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]+"),
        ),
        ("bearer", crate::rx!(r"(?i)\bbearer\s+[A-Za-z0-9._-]{20,}")),
        (
            "pem-private-key",
            crate::rx!(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
        ),
        (
            "secret-assignment",
            crate::rx!(
                r#"(?i)\b[A-Za-z0-9_]*(?:token|secret|passw\w*|api[_-]?key)[A-Za-z0-9_]*\s*[=:]\s*["']?[A-Za-z0-9/+_.-]{12,}(?:[^(A-Za-z0-9/+_.-]|$)"#
            ),
        ),
        ("anthropic-key", crate::rx!(r"\bsk-ant-[A-Za-z0-9_-]{16,}")),
        ("google-api-key", crate::rx!(r"\bAIza[0-9A-Za-z_-]{35}")),
    ]
}

pub fn scan_line(line: &str) -> Option<&'static str> {
    compiled()
        .iter()
        .find(|(_, rx)| rx.is_match(line))
        .map(|(name, _)| *name)
}

pub fn redact(text: &str, replacement: &str) -> String {
    let mut out = text.to_string();
    for (name, rx) in compiled() {
        if name == "secret-assignment" {
            continue;
        }
        out = rx.replace_all(&out, replacement).into_owned();
    }
    out
}

#[cfg(test)]
pub(crate) fn scan_text(path: &str, text: &str, allow: &Allowlist) -> Vec<Finding> {
    if allow.allows_path(path) {
        return Vec::new();
    }
    text.lines()
        .enumerate()
        .filter(|(_, l)| !allow.allows_line(l))
        .filter_map(|(i, l)| {
            scan_line(l).map(|rule| Finding {
                path: path.to_string(),
                line: i + 1,
                rule: rule.to_string(),
            })
        })
        .collect()
}

pub(crate) fn sensitive_file_name(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if SAFE_NAMES.contains(&name) {
        return None;
    }
    SENSITIVE_NAMES
        .iter()
        .find(|s| {
            if **s == ".env" {
                name == ".env" || name.starts_with(".env.")
            } else if **s == "id_rsa" {
                name.starts_with("id_rsa")
            } else {
                name.ends_with(**s)
            }
        })
        .copied()
}

pub(crate) fn scan_diff(diff: &str, allow: &Allowlist) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut path = String::new();
    let mut line_no = 0usize;
    for l in diff.lines() {
        if let Some(rest) = l.strip_prefix("+++ b/") {
            path = rest.to_string();
            if !allow.allows_path(&path) {
                if let Some(name) = sensitive_file_name(&path) {
                    findings.push(Finding {
                        path: path.clone(),
                        line: 0,
                        rule: format!("sensitive-file:{name}"),
                    });
                }
            }
        } else if l.starts_with("+++ ") {
            path.clear();
        } else if let Some(h) = l.strip_prefix("@@ ") {
            line_no = h
                .split('+')
                .nth(1)
                .and_then(|s| s.split([',', ' ']).next())
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
        } else if let Some(added) = l.strip_prefix('+') {
            if !path.is_empty() && !allow.allows_path(&path) && !allow.allows_line(added) {
                if let Some(rule) = scan_line(added) {
                    findings.push(Finding {
                        path: path.clone(),
                        line: line_no,
                        rule: rule.to_string(),
                    });
                }
            }
            line_no += 1;
        }
    }
    findings
}

fn git_or_stderr(args: &[&str]) -> Result<String, String> {
    let out = kf_git::command()
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn load_allow() -> Allowlist {
    let root = git_or_stderr(&["rev-parse", "--show-toplevel"]).unwrap_or_default();
    let path = format!("{}/{ALLOW_FILE}", root.trim());
    Allowlist::parse(&std::fs::read_to_string(path).unwrap_or_default())
}

fn render(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|f| format!("{}:{} {}\n", f.path, f.line, f.rule))
        .collect()
}

pub(crate) fn install_hooks() -> Result<Vec<String>, String> {
    let dir = git_or_stderr(&["rev-parse", "--git-path", "hooks"])?;
    let dir = std::path::PathBuf::from(dir.trim());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut written = Vec::new();
    for (name, flag) in [("pre-commit", "--staged"), ("pre-push", "--pre-push")] {
        let path = dir.join(name);
        let body = format!("#!/bin/sh\nexec kf secret-scan {flag}\n");
        if let Ok(old) = std::fs::read_to_string(&path) {
            if old != body {
                return Err(format!("{} exists with other content", path.display()));
            }
        }
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        written.push(path.display().to_string());
    }
    Ok(written)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.first().map(String::as_str) == Some("--install") {
        return match install_hooks() {
            Ok(w) => (w.join("\n") + "\n", String::new(), 0),
            Err(e) => (String::new(), format!("secret-scan: {e}\n"), 2),
        };
    }
    let mode = args.first().map(String::as_str).unwrap_or("--staged");
    let diff = match mode {
        "--staged" => git_or_stderr(&[
            "diff",
            "--cached",
            "-U0",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--diff-filter=ACMR",
        ]),
        "--range" => match args.get(1) {
            Some(r) => git_or_stderr(&[
                "diff",
                "-U0",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--diff-filter=ACMR",
                r,
            ]),
            None => {
                return (
                    String::new(),
                    "usage: kf secret-scan --range <a..b>\n".into(),
                    2,
                )
            }
        },
        "--pre-push" => {
            let upstream = git_or_stderr(&["rev-parse", "--abbrev-ref", "@{upstream}"])
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "origin/HEAD".to_string());
            git_or_stderr(&[
                "diff",
                "-U0",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--diff-filter=ACMR",
                &format!("{upstream}..HEAD"),
            ])
        }
        _ => {
            return (
                String::new(),
                "usage: kf secret-scan [--staged|--pre-push|--range <a..b>|--install]\n".into(),
                2,
            )
        }
    };
    let diff = match diff {
        Ok(d) => d,
        Err(e) => return (String::new(), format!("secret-scan: {e}\n"), 2),
    };
    let findings = scan_diff(&diff, &load_allow());
    if findings.is_empty() {
        return ("secret-scan: clean\n".into(), String::new(), 0);
    }
    (
        String::new(),
        format!(
            "secret-scan: {} finding(s)\n{}",
            findings.len(),
            render(&findings)
        ),
        1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Allowlist {
        Allowlist::default()
    }

    fn fake(prefix: &str, tail: &str) -> String {
        format!("{prefix}{tail}")
    }

    #[test]
    fn secret_assignment_ignores_function_calls_but_keeps_literals() {
        assert_eq!(scan_line("let tokens = context_tokens(path)?;"), None);
        assert_eq!(
            scan_line(&fake("api_key = \"", "abcdefghijkl1234\"")),
            Some("secret-assignment")
        );
        assert_eq!(
            scan_line(&fake("MY_TOKEN=", "abcdefghijkl1234")),
            Some("secret-assignment")
        );
    }

    #[test]
    fn secret_detects_known_key_shapes() {
        let cases = [
            fake("sk-", "abcdefghijklmnop1234"),
            fake("ghp_", "abcdefghijklmnop1234"),
            fake("AKIA", "ABCDEFGHIJKLMNOP"),
            fake("xoxb-", "12345678901"),
            fake("github_pat_", "abcdefghijklmnopqrstuvwx"),
            fake("Bearer ", "abcdefghijklmnopqrstuv"),
            fake("-----BEGIN RSA PRIVATE", " KEY-----"),
            fake("eyJ", "abcdefghijklmnop.abcdefghijk.abcdef"),
            fake("API_TOKEN=", "abcdefghijklmnop"),
        ];
        for c in cases {
            assert!(scan_line(&c).is_some(), "missed: {}", &c[..6]);
        }
    }

    #[test]
    fn secret_redact_removes_values() {
        let key = fake("ghp_", "abcdefghijklmnop1234");
        let out = redact(&format!("x {key} y"), "[R]");
        assert_eq!(out, "x [R] y");
    }

    #[test]
    fn secret_ignores_plain_text() {
        for c in [
            "let token = next();",
            "sk-short",
            "password = None",
            "hello world",
        ] {
            assert!(scan_line(c).is_none(), "false positive: {c}");
        }
    }

    #[test]
    fn secret_scan_text_reports_line_and_rule_without_value() {
        let text = format!("ok\n{}\n", fake("ghp_", "abcdefghijklmnop1234"));
        let f = scan_text("a.txt", &text, &none());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, 2);
        assert_eq!(f[0].rule, "github-token");
        assert!(!render(&f).contains("abcdefghijklmnop"));
    }

    #[test]
    fn secret_allowlist_by_path_and_fragment() {
        let allow = Allowlist::parse("# c\npath:tests/fixtures\ncontains:EXAMPLE_ONLY\n");
        let key = fake("ghp_", "abcdefghijklmnop1234");
        assert!(scan_text("tests/fixtures/a.txt", &key, &allow).is_empty());
        assert!(scan_text("src/a.txt", &format!("{key} EXAMPLE_ONLY"), &allow).is_empty());
        assert_eq!(scan_text("src/a.txt", &key, &allow).len(), 1);
    }

    #[test]
    fn secret_sensitive_file_names() {
        assert_eq!(sensitive_file_name("app/.env"), Some(".env"));
        assert_eq!(sensitive_file_name(".env.local"), Some(".env"));
        assert_eq!(sensitive_file_name("k/id_rsa_x"), Some("id_rsa"));
        assert_eq!(sensitive_file_name("a/cert.pem"), Some(".pem"));
        assert!(sensitive_file_name(".env.example").is_none());
        assert!(sensitive_file_name("src/main.rs").is_none());
    }

    #[test]
    fn secret_scan_diff_only_added_lines_with_numbers() {
        let key = fake("sk-", "abcdefghijklmnop1234");
        let diff = format!(
            "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1,2 +10,2 @@\n+fine\n+{key}\n-{key}\n"
        );
        let f = scan_diff(&diff, &none());
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].path.as_str(), f[0].line), ("x.rs", 11));
    }

    #[test]
    fn secret_scan_diff_flags_env_file_and_skips_deleted() {
        let diff = "--- /dev/null\n+++ b/.env\n@@ -0,0 +1 @@\n+A=1\n--- a/old\n+++ /dev/null\n";
        let f = scan_diff(diff, &none());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, "sensitive-file:.env");
    }

    #[test]
    fn secret_run_rejects_bad_mode() {
        let (_, _, rc) = run(&["--nope".to_string()]);
        assert_eq!(rc, 2);
    }
}
