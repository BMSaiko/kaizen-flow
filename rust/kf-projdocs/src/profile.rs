use crate::index::{backticked, read, scope_path, section};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Profile {
    pub gates: Vec<String>,
    pub rules: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub perfil: String,
    pub restricoes: Vec<String>,
}

const SECURITY_WORDS: [&str; 6] = [
    "secret",
    "security",
    "credential",
    "token",
    "password",
    "threat",
];
const RESTRICTION_WORDS: [&str; 4] = ["never", "do not", "must not", "no "];

fn bullets(lines: &[(usize, String)]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|(_, l)| {
            let t = l.trim();
            let body = t
                .strip_prefix("- ")
                .or_else(|| t.strip_prefix("* "))
                .or_else(|| {
                    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
                    (digits > 0 && t[digits..].starts_with(". ")).then(|| &t[digits + 2..])
                })?;
            let body = body.trim();
            (!body.is_empty()).then(|| body.to_string())
        })
        .collect()
}

fn fenced_commands(lines: &[(usize, String)]) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence = false;
    for (_, l) in lines {
        if l.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence && !l.trim().is_empty() {
            out.push(l.trim().to_string());
        }
    }
    out
}

fn config_gates(root: &Path) -> Vec<String> {
    let Some(text) = read(root, "kaizen.config.json") else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(full) = v.pointer("/gate/full").and_then(|g| g.as_array()) {
        out.extend(full.iter().filter_map(|c| c.as_str().map(str::to_string)));
    }
    if out.is_empty() {
        if let Some(cmd) = v.pointer("/test/cmd").and_then(|c| c.as_str()) {
            out.push(cmd.to_string());
        }
    }
    out
}

fn dedupe(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

pub(crate) fn extract(root: &Path) -> Profile {
    let mut gates = Vec::new();
    if let Some(dev) = read(root, "docs/development.md") {
        let sec = section(&dev, "gates");
        let fenced = fenced_commands(&sec);
        if fenced.is_empty() {
            for (_, l) in &sec {
                gates.extend(backticked(l));
            }
        } else {
            gates.extend(fenced);
        }
    }
    if gates.is_empty() {
        gates.extend(config_gates(root));
    }
    let rules =
        read(root, "AGENTS.md").map_or_else(Vec::new, |t| bullets(&section(&t, "hard rules")));
    let out_of_scope = scope_path(root)
        .and_then(|p| read(root, p))
        .map_or_else(Vec::new, |t| bullets(&section(&t, "out of scope")));
    let security = root.join("docs/threat-model.md").is_file()
        || rules.iter().any(|r| {
            let l = r.to_lowercase();
            SECURITY_WORDS.iter().any(|w| l.contains(w))
        });
    let restricoes = rules
        .iter()
        .filter(|r| {
            let l = format!("{} ", r.to_lowercase());
            RESTRICTION_WORDS
                .iter()
                .any(|w| l.starts_with(w) || l.contains(&format!(" {w}")))
        })
        .cloned()
        .collect();
    Profile {
        gates: dedupe(gates),
        rules,
        out_of_scope,
        perfil: if security { "cauteloso" } else { "normal" }.to_string(),
        restricoes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(r: &Path, rel: &str, text: &str) {
        let p = r.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn extracts_gates_rules_and_scope() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(
            r,
            "docs/development.md",
            "# Dev\n## Gates\n```\ncargo fmt --check\ncargo test\n```\nCI.\n## Git\n",
        );
        write(
            r,
            "AGENTS.md",
            "# A\n## Hard rules\n- Rust only.\n- Never force-push.\n## Commands\n- x\n",
        );
        write(
            r,
            "docs/mvp.md",
            "# MVP\n## Out of scope\n- TMS integration.\n- Mobile app.\n## Next\n- y\n",
        );
        let p = extract(r);
        assert_eq!(p.gates, vec!["cargo fmt --check", "cargo test"]);
        assert_eq!(p.rules, vec!["Rust only.", "Never force-push."]);
        assert_eq!(p.out_of_scope, vec!["TMS integration.", "Mobile app."]);
        assert_eq!(p.restricoes, vec!["Never force-push."]);
        assert_eq!(p.perfil, "normal");
    }

    #[test]
    fn threat_model_makes_the_profile_cautious() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "docs/threat-model.md", "# T\n");
        assert_eq!(extract(t.path()).perfil, "cauteloso");
    }

    #[test]
    fn security_rules_make_the_profile_cautious() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "AGENTS.md",
            "## Hard rules\n- Never read secrets.\n",
        );
        assert_eq!(extract(t.path()).perfil, "cauteloso");
    }

    #[test]
    fn gates_fall_back_to_the_config() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "kaizen.config.json",
            "{\"test\":{\"cmd\":\"npm test\"}}",
        );
        assert_eq!(extract(t.path()).gates, vec!["npm test"]);
        write(
            t.path(),
            "kaizen.config.json",
            "{\"gate\":{\"full\":[\"a\",\"b\"]}}",
        );
        assert_eq!(extract(t.path()).gates, vec!["a", "b"]);
    }

    #[test]
    fn inline_gates_are_read_from_backticks() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "docs/development.md",
            "## Gates\nRun `cargo test` and `cargo clippy`.\n",
        );
        assert_eq!(extract(t.path()).gates, vec!["cargo test", "cargo clippy"]);
    }

    #[test]
    fn empty_repo_gives_an_empty_normal_profile() {
        let t = tempfile::tempdir().unwrap();
        let p = extract(t.path());
        assert!(p.gates.is_empty() && p.rules.is_empty() && p.out_of_scope.is_empty());
        assert_eq!(p.perfil, "normal");
    }

    #[test]
    fn numbered_rules_are_read() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "AGENTS.md",
            "## Hard rules\n1. First.\n2. Do not guess.\n",
        );
        let p = extract(t.path());
        assert_eq!(p.rules, vec!["First.", "Do not guess."]);
        assert_eq!(p.restricoes, vec!["Do not guess."]);
    }
}
