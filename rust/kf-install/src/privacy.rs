use crate::{target, Out};
use kf_core::parallel::map_balanced;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 5] = [".git", "node_modules", "target", "coverage", ".next"];
const SECRET_PATTERNS: [&str; 2] = ["token", "private-key"];
const SKIP_FILES: [&str; 19] = [
    "LICENSE",
    "docs/privacy-audit.md",
    "rust/Cargo.lock",
    "rust/kf-install/src/privacy.rs",
    "rust/kf-vault/src/cmd/health/mod.rs",
    "rust/kf-vault/src/cmd/health/checks.rs",
    "rust/kf-vault/src/cmd/health/fix.rs",
    "rust/kf-vault/src/cmd/links_check.rs",
    "rust/kf-quality/tests/fixtures/auditar/checks_py.json",
    "rust/kf-quality/tests/fixtures/auditar/vault_links.json",
    "core/scripts/fixtures/bibliotecas/errlog/contexto/entrada.json",
    "core/scripts/fixtures/bibliotecas/errlog/tokens-mensagem/entrada.json",
    "rust/kf-projdocs/src/templates/mod.rs",
    "tests/hooks/test_worktree_guard.py",
    "tests/hooks/worktree-excecoes.json",
    "rust/kf-guard/src/repo_guard.rs",
    "rust/kf-guard/tests/repo_guard.rs",
    "rust/kf-guard/tests/guard_check.rs",
    "docs/provas/triagem-backlog.md",
];

pub struct Hit {
    pub file: String,
    pub line: usize,
    pub pattern: &'static str,
}

fn patterns() -> Vec<(&'static str, &'static Regex)> {
    vec![
        ("bruno", kf_core::rx!(r"(?i)bruno")),
        ("heimdall", kf_core::rx!(r"(?i)heimdall")),
        ("windows-user-path", kf_core::rx!(r"(?i)C:[\\/]+Users[\\/]")),
        ("wikilink", kf_core::rx!(r#"\[\[[^\]\[,"]+\]\]"#)),
        ("verbose-guard", kf_core::rx!(r"(?i)verbose-guard")),
        (
            "email",
            kf_core::rx!(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}"),
        ),
        (
            "token",
            kf_core::rx!(
                r"\b(sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[A-Za-z0-9-]{10,}|AIza[0-9A-Za-z_-]{30,})"
            ),
        ),
        (
            "private-key",
            kf_core::rx!(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
        ),
    ]
}

fn glob_to_regex(pat: &str) -> Option<Regex> {
    let pat = pat.trim_matches('/');
    if pat.is_empty() {
        return None;
    }
    let mut out = String::from("^");
    let mut chars = pat.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if chars.peek() == Some(&'*') {
                    chars.next();
                    if chars.peek() == Some(&'/') {
                        chars.next();
                        out.push_str("(.+/)?");
                    } else {
                        out.push_str(".*");
                    }
                } else {
                    out.push_str("[^/]*");
                }
            }
            '?' => out.push_str("[^/]"),
            c if matches!(
                c,
                '.' | '^' | '+' | '(' | ')' | '|' | '{' | '}' | '[' | ']' | '$' | '\\'
            ) =>
            {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push_str("(/.*)?$");
    Regex::new(&out).ok()
}

fn load_excludes(root: &Path) -> Vec<Regex> {
    let config = kf_config::ler(root);
    let Some(arr) = config
        .get("privacy")
        .and_then(|p| p.get("exclude"))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| v.as_str())
        .filter_map(glob_to_regex)
        .collect()
}

fn is_ssh_remote(line: &str, m: regex::Match) -> bool {
    if !m.as_str().starts_with("git@") {
        return false;
    }
    let scp_path = line[m.end()..]
        .strip_prefix(':')
        .filter(|rest| !rest.starts_with(char::is_whitespace))
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|path| path.contains('/') || path.contains(".git"));
    scp_path || line[..m.start()].ends_with("ssh://")
}

fn is_reserved_domain(address: &str) -> bool {
    address.rsplit('.').next().is_some_and(|tld| {
        ["test", "invalid", "localhost", "example"]
            .iter()
            .any(|reserved| tld.eq_ignore_ascii_case(reserved))
    })
}

fn matches(name: &str, re: &Regex, line: &str) -> bool {
    if name == "email" {
        re.find_iter(line)
            .any(|m| !is_ssh_remote(line, m) && !is_reserved_domain(m.as_str()))
    } else {
        re.is_match(line)
    }
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let p = e.path();
        if !p.is_dir() {
            files.push(p);
        } else if !SKIP_DIRS.contains(&name.as_str()) {
            walk(&p, files);
        }
    }
}

fn scan(
    root: &Path,
    p: &Path,
    pats: &[(&'static str, &'static Regex)],
    toml_table: &Regex,
    excludes: &[Regex],
) -> Vec<Hit> {
    let mut hits = Vec::new();
    let rel = p
        .strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/");
    if SKIP_FILES.contains(&rel.as_str()) {
        return hits;
    }
    let excluded = excludes.iter().any(|re| re.is_match(&rel));
    let Ok(buf) = fs::read(p) else { return hits };
    if buf.contains(&0) {
        return hits;
    }
    let text = String::from_utf8_lossy(&buf);
    let md = rel.ends_with(".md");
    for (i, line) in text.lines().enumerate() {
        let table = !md && toml_table.is_match(line);
        for (n, re) in pats {
            if excluded && !SECRET_PATTERNS.contains(n) {
                continue;
            }
            if !(table && *n == "wikilink") && matches(n, re, line) {
                hits.push(Hit {
                    file: rel.clone(),
                    line: i + 1,
                    pattern: n,
                });
            }
        }
    }
    hits
}

pub fn audit(root: &Path) -> Vec<Hit> {
    let pats = patterns();
    let toml_table = kf_core::rx!(r"^\s*\[\[[A-Za-z0-9_.-]+\]\]\s*$");
    let excludes = load_excludes(root);
    let mut files = Vec::new();
    walk(root, &mut files);
    map_balanced(&files, |p| scan(root, p, &pats, toml_table, &excludes))
        .into_iter()
        .flatten()
        .collect()
}

pub fn run(args: &[String]) -> Out {
    let hits = audit(&target(args.first()));
    let mut out = String::new();
    for h in &hits {
        out += &format!("{}:{} [{}]\n", h.file, h.line, h.pattern);
    }
    out += &format!("audit: {} hits\n", hits.len());
    (out, String::new(), if hits.is_empty() { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (n, c) in files {
            let p = d.path().join(n);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, c).unwrap();
        }
        d
    }

    fn names(d: &tempfile::TempDir) -> Vec<String> {
        audit(d.path())
            .into_iter()
            .map(|h| format!("{}:{}:{}", h.file, h.line, h.pattern))
            .collect()
    }

    #[test]
    fn clean_tree_has_no_hits() {
        let d = dir_with(&[("a.md", "hello\n")]);
        assert!(names(&d).is_empty());
        let (out, _, rc) = run(&[d.path().to_str().unwrap().to_string()]);
        assert_eq!(rc, 0);
        assert_eq!(out, "audit: 0 hits\n");
    }

    #[test]
    fn detects_each_pattern_with_line_numbers() {
        let tok = format!("ghp_{}", "a".repeat(24));
        let d = dir_with(&[
            ("a.md", "ok\nBRUNO\nHeimdall\n"),
            (
                "b.md",
                &format!(
                    "C:\\Users\\x\n[[note]]\nverbose-guard\nme@example.com\n{tok}\n{}\n",
                    ["-----BEGIN", "RSA PRIVATE KEY-----"].join(" ")
                ),
            ),
        ]);
        assert_eq!(
            names(&d),
            vec![
                "a.md:2:bruno",
                "a.md:3:heimdall",
                "b.md:1:windows-user-path",
                "b.md:2:wikilink",
                "b.md:3:verbose-guard",
                "b.md:4:email",
                "b.md:5:token",
                "b.md:6:private-key",
            ]
        );
    }

    #[test]
    fn ssh_remotes_are_not_emails() {
        let d = dir_with(&[(
            "a.md",
            "git clone git@github.com:org/repo.git\nssh://git@github.com/org/repo\n`git@host.org:repo.git`\n",
        )]);
        assert!(names(&d).is_empty());
    }

    #[test]
    fn real_emails_next_to_ssh_remotes_are_still_hits() {
        let d = dir_with(&[(
            "a.md",
            "git@github.com:org/repo.git me@example.com\ngit@example.com\nmail git@example.com: a/b\nme@example.com:org/repo\nssh://me@example.com/repo\n",
        )]);
        let expected: Vec<String> = (1..=5).map(|i| format!("a.md:{i}:email")).collect();
        assert_eq!(names(&d), expected);
    }

    #[test]
    fn reserved_test_domains_are_not_personal_emails() {
        let d = dir_with(&[(
            "a.md",
            "e2e@example.test x@host.invalid y@box.localhost z@acme.EXAMPLE\nreal@testing.com a@test.pt e2e@example.test me@example.com\n",
        )]);
        assert_eq!(names(&d), vec!["a.md:2:email"]);
    }

    #[test]
    fn toml_tables_are_not_wikilinks_but_md_are() {
        let d = dir_with(&[("Cargo.toml", "[[bin]]\n"), ("x.md", "[[bin]]\n")]);
        assert_eq!(names(&d), vec!["x.md:1:wikilink"]);
    }

    #[test]
    fn cargo_lock_tables_are_not_wikilinks() {
        let d = dir_with(&[("Cargo.lock", "[[package]]\nname = \"x\"\n")]);
        assert!(names(&d).is_empty());
    }

    #[test]
    fn toml_tables_embedded_in_code_are_not_wikilinks() {
        let d = dir_with(&[("x.rs", "const C: &str = r#\"\n[[skill]]\n\"#;\n")]);
        assert!(names(&d).is_empty());
    }

    #[test]
    fn skips_dirs_binaries_and_listed_files() {
        let d = dir_with(&[
            ("node_modules/x.md", "bruno"),
            ("target/x.md", "bruno"),
            ("coverage/x.md", "[[a b]]"),
            (".next/x.md", "bruno"),
            ("LICENSE", "bruno"),
            ("rust/Cargo.lock", "[[package]]"),
        ]);
        fs::write(d.path().join("bin.dat"), b"bruno\0x").unwrap();
        assert!(names(&d).is_empty());
    }

    #[test]
    fn exclusion_config_suppresses_listed_paths() {
        let d = dir_with(&[
            (
                "kaizen.config.json",
                r#"{"privacy":{"exclude":["__tests__","package-lock.json"]}}"#,
            ),
            ("__tests__/a.ts", "bruno me@example.com\n"),
            ("package-lock.json", "me@example.com\n"),
            ("src/b.ts", "bruno\n"),
        ]);
        assert_eq!(names(&d), vec!["src/b.ts:1:bruno"]);
    }

    #[test]
    fn exclusion_never_hides_secrets() {
        let tok = format!("ghp_{}", "a".repeat(24));
        let d = dir_with(&[
            (
                "kaizen.config.json",
                r#"{"privacy":{"exclude":["leaks.md"]}}"#,
            ),
            (
                "leaks.md",
                &format!(
                    "me@example.com\n{tok}\n{}\n",
                    ["-----BEGIN", "RSA PRIVATE KEY-----"].join(" ")
                ),
            ),
        ]);
        assert_eq!(
            names(&d),
            vec!["leaks.md:2:token", "leaks.md:3:private-key"]
        );
    }

    #[test]
    fn exclusion_globs_match_subtree_and_depth() {
        let d = dir_with(&[
            (
                "kaizen.config.json",
                r#"{"privacy":{"exclude":["docs/mockups/**","*.snap"]}}"#,
            ),
            ("docs/mockups/a/b.html", "bruno\n"),
            ("docs/other/c.md", "bruno\n"),
            ("top.snap", "bruno\n"),
            ("deep/top.snap", "bruno\n"),
        ]);
        assert_eq!(
            names(&d),
            vec!["deep/top.snap:1:bruno", "docs/other/c.md:1:bruno"]
        );
    }

    #[test]
    fn long_single_line_is_fast() {
        let d = dir_with(&[("big.json", &"a.b-".repeat(200_000))]);
        let t = std::time::Instant::now();
        assert!(names(&d).is_empty());
        assert!(t.elapsed().as_secs() < 5);
    }

    #[test]
    fn rc_is_one_with_hits() {
        let d = dir_with(&[("a.md", "bruno")]);
        let (out, _, rc) = run(&[d.path().to_str().unwrap().to_string()]);
        assert_eq!(rc, 1);
        assert!(out.contains("a.md:1 [bruno]"));
    }
}
