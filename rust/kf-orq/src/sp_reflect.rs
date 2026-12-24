use kf_sp::pyargs::{parse as parse_args, Opt, AJUDA};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const USAGE: &str = "usage: kf sp-reflect [-h] --sp SLUG --fase FASE --causa CAUSA [--patch FILE] [--repo DIR]\nApplies PATCH (git apply) in the worktree and records one line in `## Reflect`; without --patch records `sem patch`. A cause seen twice without a patch is flagged `recorrente` (never blocks).\n";

type Res<T> = Result<T, String>;

#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub line: String,
    pub recurrent: bool,
    pub applied: bool,
}

fn rx(p: &str) -> Regex {
    Regex::new(p).expect("fixed regex is valid")
}

fn clean_cause(raw: &str) -> Res<String> {
    let c = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if c.is_empty() {
        return Err("causa vazia".to_string());
    }
    if c.chars().count() > 160 {
        return Err("causa acima de 160 caracteres: uma linha curta".to_string());
    }
    Ok(c.replace(" · ", " - "))
}

fn norm(cause: &str) -> String {
    cause.to_lowercase()
}

fn section_range(lines: &[String]) -> Option<(usize, usize)> {
    let start = lines
        .iter()
        .position(|l| l.trim().to_lowercase().starts_with("## reflect"))?;
    let end = (start + 1..lines.len())
        .find(|&k| lines[k].starts_with("## "))
        .unwrap_or(lines.len());
    Some((start, end))
}

pub fn prior_causes(text: &str) -> Vec<String> {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let Some((s, e)) = section_range(&lines) else {
        return Vec::new();
    };
    let line = rx(r"^[ \t]*(?:[-*][ \t]+)?Reflect [\w-]+:\s*(.+)$");
    lines[s + 1..e]
        .iter()
        .filter_map(|l| line.captures(l))
        .map(|c| c[1].split(" · ").next().unwrap_or("").trim().to_string())
        .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("sem patch"))
        .map(|c| norm(&c))
        .collect()
}

pub fn is_recurrent(text: &str, cause: &str) -> bool {
    let n = norm(cause);
    prior_causes(text).contains(&n)
}

pub fn append_line(text: &str, line: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(eol).map(String::from).collect();
    match section_range(&lines) {
        Some((s, mut e)) => {
            while e > s + 1 && lines[e - 1].trim().is_empty() {
                e -= 1;
            }
            lines.insert(e, format!("- {line}"));
        }
        None => {
            while lines.last().is_some_and(|l| l.is_empty()) {
                lines.pop();
            }
            lines.push(String::new());
            lines.push("## Reflect".to_string());
            lines.push(String::new());
            lines.push(format!("- {line}"));
            lines.push(String::new());
        }
    }
    lines.join(eol)
}

fn git(repo: &Path, args: &[&str]) -> Res<(bool, String)> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok((out.status.success(), text))
}

fn patch_files(repo: &Path, patch: &Path) -> Res<Vec<String>> {
    let p = patch.to_string_lossy().to_string();
    let (ok, out) = git(repo, &["apply", "--numstat", &p])?;
    if !ok {
        return Err(format!("patch ilegível: {}", out.trim()));
    }
    Ok(out
        .lines()
        .filter_map(|l| l.split('\t').nth(2).map(str::to_string))
        .collect())
}

pub fn apply_patch(repo: &Path, patch: &Path) -> Res<Vec<String>> {
    let (ok, branch) = git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let branch = branch.trim();
    if !ok || branch == "master" || branch == "main" || branch == "HEAD" {
        return Err(format!(
            "patch só em worktree de ramo agent/*, não em '{branch}'"
        ));
    }
    let files = patch_files(repo, patch)?;
    if files.is_empty() {
        return Err("patch sem ficheiros".to_string());
    }
    let p = patch.to_string_lossy().to_string();
    let (ok, out) = git(repo, &["apply", "--check", &p])?;
    if !ok {
        return Err(format!("patch não aplica: {}", out.trim()));
    }
    let (ok, out) = git(repo, &["apply", &p])?;
    if !ok {
        return Err(format!("git apply falhou: {}", out.trim()));
    }
    Ok(files)
}

pub fn record(
    sp: &Path,
    repo: &Path,
    fase: &str,
    cause: &str,
    patch: Option<&Path>,
) -> Res<Outcome> {
    if !rx(r"^[a-z][a-z-]*$").is_match(fase) {
        return Err(format!("fase inválida: {fase}"));
    }
    let cause = clean_cause(cause)?;
    let text = String::from_utf8(std::fs::read(sp).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let recurrent = is_recurrent(&text, &cause);
    let (line, applied) = match patch {
        Some(p) => {
            let files = apply_patch(repo, p)?;
            (
                format!(
                    "Reflect {fase}: {cause} · patch aplicado · {}",
                    files.join(", ")
                ),
                true,
            )
        }
        None if recurrent => (
            format!("Reflect {fase}: {cause} · sem patch · recorrente 2x"),
            false,
        ),
        None => (format!("Reflect {fase}: {cause} · sem patch"), false),
    };
    std::fs::write(sp, append_line(&text, &line)).map_err(|e| e.to_string())?;
    Ok(Outcome {
        line,
        recurrent,
        applied,
    })
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let val = |n: &'static str| Opt {
        nome: n,
        valor: true,
        obrigatoria: false,
    };
    let opts = [
        val("sp"),
        val("fase"),
        val("causa"),
        val("patch"),
        val("repo"),
    ];
    let a = match parse_args(args, &opts, &[], 0, 0) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => {
            return (
                String::new(),
                format!("{USAGE}kf sp-reflect: error: {e}\n"),
                2,
            )
        }
    };
    let (Some(sp), Some(fase), Some(causa)) = (a.get("sp"), a.get("fase"), a.get("causa")) else {
        return (
            String::new(),
            format!("{USAGE}kf sp-reflect: error: --sp, --fase e --causa são obrigatórios\n"),
            2,
        );
    };
    let slug = kf_sp::sp_summary::normalize_ref(&kf_sp::sp_resolve::central_sps(), sp);
    let path: PathBuf = match crate::sp_progress::resolve(Path::new("."), Some(&slug), None, None) {
        Ok(p) => p,
        Err(e) => return (String::new(), format!("kf sp-reflect: {e}\n"), 1),
    };
    let repo = PathBuf::from(a.get("repo").unwrap_or("."));
    let patch = a.get("patch").map(PathBuf::from);
    match record(&path, &repo, fase, causa, patch.as_deref()) {
        Ok(o) => {
            let warn = if o.recurrent && !o.applied {
                "aviso: causa recorrente sem patch: corrigir na origem (script ou regra) com teste\n"
            } else {
                ""
            };
            (format!("{}\n", o.line), warn.to_string(), 0)
        }
        Err(e) => (String::new(), format!("kf sp-reflect: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = "---\nslug: x\n---\n# SP\n\n## Reflect\n\n- Reflect da: gate sem teste · sem patch\n\n## Outra\n\nt\n";

    fn repo(name: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-reflect-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for a in [
            vec!["init", "-q", "-b", "agent/t"],
            vec!["config", "user.email", "t@t"],
            vec!["config", "user.name", "t"],
        ] {
            git(&d, &a).unwrap();
        }
        std::fs::write(d.join("a.txt"), "um\n").unwrap();
        git(&d, &["add", "."]).unwrap();
        git(&d, &["commit", "-qm", "i"]).unwrap();
        d
    }

    const PATCH: &str = "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-um\n+dois\n";

    #[test]
    fn recurrent_cause_is_detected_and_flagged() {
        assert!(is_recurrent(SP, "Gate sem teste"));
        assert!(!is_recurrent(SP, "outra"));
        let d = repo("rec");
        let sp = d.join("sp.md");
        std::fs::write(&sp, SP).unwrap();
        let o = record(&sp, &d, "gates", "gate sem teste", None).unwrap();
        assert!(o.recurrent && !o.applied);
        assert!(o.line.ends_with("sem patch · recorrente 2x"));
        let t = std::fs::read_to_string(&sp).unwrap();
        assert!(
            t.contains("- Reflect gates: gate sem teste · sem patch · recorrente 2x\n\n## Outra")
        );
    }

    #[test]
    fn patch_is_applied_and_one_line_recorded() {
        let d = repo("ap");
        let sp = d.join("sp.md");
        std::fs::write(&sp, SP).unwrap();
        let p = d.join("p.diff");
        std::fs::write(&p, PATCH).unwrap();
        let o = record(&sp, &d, "da", "erro novo", Some(&p)).unwrap();
        assert!(o.applied && !o.recurrent);
        assert_eq!(o.line, "Reflect da: erro novo · patch aplicado · a.txt");
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "dois\n");
    }

    #[test]
    fn patch_refused_on_master_and_bad_patch_leaves_sp_untouched() {
        let d = repo("bad");
        let sp = d.join("sp.md");
        std::fs::write(&sp, SP).unwrap();
        let p = d.join("p.diff");
        std::fs::write(&p, "--- a/zz\n+++ b/zz\n@@ -1 +1 @@\n-x\n+y\n").unwrap();
        assert!(record(&sp, &d, "da", "c", Some(&p)).is_err());
        assert_eq!(std::fs::read_to_string(&sp).unwrap(), SP);
        git(&d, &["checkout", "-qb", "master"]).unwrap();
        std::fs::write(&p, PATCH).unwrap();
        let e = record(&sp, &d, "da", "c", Some(&p)).unwrap_err();
        assert!(e.contains("worktree"));
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "um\n");
    }

    #[test]
    fn section_is_created_when_missing_and_cause_validated() {
        let t = append_line("# SP\n\ntexto\n", "Reflect da: c · sem patch");
        assert!(t.ends_with("## Reflect\n\n- Reflect da: c · sem patch\n"));
        assert!(clean_cause("  ").is_err());
        assert!(clean_cause(&"x".repeat(161)).is_err());
        assert_eq!(clean_cause("a\nb · c").unwrap(), "a b - c");
    }
}
