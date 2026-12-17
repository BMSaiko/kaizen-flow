use crate::gen::{Facts, Lingua};

pub fn render(id: &str, facts: &Facts, lingua: Lingua) -> Option<String> {
    match id {
        "agents" => Some(agents(facts, lingua)),
        "claude" => Some(claude(facts, lingua)),
        "config" => Some(config(facts, lingua)),
        "pr-template" => Some(pr_template(facts, lingua)),
        "feature-map" => Some(feature_map(facts, lingua)),
        "adr" => Some(adr(facts, lingua)),
        "scope" => Some(scope(facts, lingua)),
        "development" => Some(development(facts, lingua)),
        "git-workflow" => Some(git_workflow(facts, lingua)),
        "glossary" => Some(glossary(facts, lingua)),
        "ci" => Some(ci(facts, lingua)),
        "requirements" => Some(plain(
            facts,
            lingua,
            "Requirements",
            &["Functional", "Non-functional"],
        )),
        "architecture" => Some(plain(
            facts,
            lingua,
            "Architecture",
            &["Overview", "Components", "Data flow"],
        )),
        "decisions" => Some(plain(
            facts,
            lingua,
            "Decision log",
            &["Decision", "Evidence", "Date"],
        )),
        "risks" => Some(plain(
            facts,
            lingua,
            "Risk register",
            &["Risk", "Trigger", "Mitigation"],
        )),
        "metrics" => Some(plain(
            facts,
            lingua,
            "Metrics",
            &["Metric", "Owner", "Target"],
        )),
        "threat-model" => Some(plain(
            facts,
            lingua,
            "Threat model",
            &["Assets", "Threats", "Mitigations"],
        )),
        "roadmap" => Some(plain(facts, lingua, "Roadmap", &["Now", "Next", "Later"])),
        "diagrams" => Some(plain(facts, lingua, "Diagrams", &["Index"])),
        _ => None,
    }
}

fn agents(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let commands = facts
        .test_cmd
        .as_ref()
        .map_or(c.to_string(), |cmd| format!("`{cmd}`, {c}"));
    format!(
        "{}\n# AGENTS.md\n\n## Read order\n{c}\n\n## Hard rules\n{c}\n\n## Commands\n{commands}\n",
        lingua.banner()
    )
}

fn claude(facts: &Facts, lingua: Lingua) -> String {
    let _ = facts;
    format!("{}\n@AGENTS.md\n", lingua.banner())
}

fn config(facts: &Facts, lingua: Lingua) -> String {
    let cmd = facts
        .test_cmd
        .clone()
        .unwrap_or_else(|| lingua.confirm().to_string());
    let nivel = facts
        .nivel
        .as_ref()
        .map_or_else(|| lingua.confirm().to_string(), |n| n.name().to_string());
    format!(
        "{{\n  \"test\": {{\n    \"cmd\": \"{cmd}\"\n  }},\n  \"docs\": {{\n    \"nivel\": \"{nivel}\"\n  }}\n}}\n"
    )
}

fn pr_template(facts: &Facts, lingua: Lingua) -> String {
    let _ = facts;
    let c = lingua.confirm();
    format!(
        "{}\n## Done\n{c}\n\n## Decisions\n{c}\n\n## Proof\n{c}\n",
        lingua.banner()
    )
}

fn feature_name(module: &str) -> String {
    let last = module.rsplit('/').next().unwrap_or(module);
    last.rsplit_once('.')
        .map_or_else(|| last.to_string(), |(s, _)| s.to_string())
}

fn feature_map(facts: &Facts, lingua: Lingua) -> String {
    let mut out = format!(
        "{}\n# Feature map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n",
        lingua.banner()
    );
    for m in &facts.modules {
        let tests = m
            .tests
            .as_ref()
            .map_or_else(|| "-".to_string(), |t| format!("`{t}`"));
        out.push_str(&format!(
            "| {} | wip | `{}` | {tests} | - | - | - | - |\n",
            feature_name(&m.path),
            m.path
        ));
    }
    out
}

fn adr(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let name = facts.project_name.as_deref().unwrap_or(c);
    format!(
        "{}\n# Architecture decision records\n\n## Template\n- Status: proposed | accepted | superseded\n- Sections: Context, Decision, Alternatives, Consequences\n\n## 0001 Stack\nStatus: proposed\nContext: {name}\nDecision: use the {} stack\nAlternatives: {c}\nConsequences: {c}\n\n## Status\nproposed | accepted | superseded\n\n## Review trigger\n{c}\n",
        lingua.banner(),
        facts.kind.name()
    )
}

fn scope(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let _ = facts;
    format!(
        "{}\n# Scope\n\n## In\n{c}\n\n## Out\n{c}\n\n## Exit criteria\n{c}\n",
        lingua.banner()
    )
}

fn development(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let test = facts
        .test_cmd
        .as_ref()
        .map_or(c.to_string(), |cmd| format!("`{cmd}`"));
    let gates = if facts.gates.is_empty() {
        c.to_string()
    } else {
        facts
            .gates
            .iter()
            .map(|g| format!("- `{g}`"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "{}\n# Development\n\n## Setup\n{c}\n\n## Test\n{test}\n\n## Gates\n{gates}\n",
        lingua.banner()
    )
}

fn git_workflow(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let branches = if facts.branches.is_empty() {
        c.to_string()
    } else {
        facts.branches.join(", ")
    };
    let commits = if facts.commit_types.is_empty() {
        c.to_string()
    } else {
        facts.commit_types.join(", ")
    };
    format!(
        "{}\n# Git workflow\n\n## Branches\n{branches}\n\n## Commits\n{commits}\n\n## Pull requests\n{c}\n",
        lingua.banner()
    )
}

fn glossary(facts: &Facts, lingua: Lingua) -> String {
    let _ = facts;
    format!(
        "{}\n# Glossary\n\n## Terms\n{}\n",
        lingua.banner(),
        lingua.confirm()
    )
}

fn ci(facts: &Facts, lingua: Lingua) -> String {
    let runs = if facts.gates.is_empty() {
        format!("      - run: {}", lingua.confirm())
    } else {
        facts
            .gates
            .iter()
            .map(|g| format!("      - run: {g}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "# generated by kf docs-init\nname: gates\non: [push, pull_request]\njobs:\n  gates:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n{runs}\n"
    )
}

fn plain(facts: &Facts, lingua: Lingua, title: &str, sections: &[&str]) -> String {
    let _ = facts;
    let c = lingua.confirm();
    let body = sections
        .iter()
        .map(|s| format!("## {s}\n{c}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{}\n# {title}\n\n{body}\n", lingua.banner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::ProjectKind;
    use crate::gen::ModuleFact;
    use crate::spec::Nivel;

    fn facts() -> Facts {
        Facts {
            kind: ProjectKind::Rust,
            code_roots: vec![".".to_string()],
            test_cmd: Some("cargo test".to_string()),
            nivel: Some(Nivel::Minimo),
            gates: vec!["cargo test".to_string()],
            modules: vec![ModuleFact {
                path: "src/login.rs".to_string(),
                tests: Some("tests/login.rs".to_string()),
            }],
            branches: vec!["main".to_string()],
            commit_types: vec!["feat".to_string()],
            project_name: Some("demo".to_string()),
        }
    }

    #[test]
    fn every_doc_of_every_level_renders() {
        for s in crate::spec::TABLE {
            assert!(render(s.id, &facts(), Lingua::En).is_some(), "{}", s.id);
        }
        assert!(render("nope", &facts(), Lingua::En).is_none());
    }

    #[test]
    fn banners_and_placeholders_follow_the_language() {
        let en = render("agents", &facts(), Lingua::En).unwrap();
        let pt = render("agents", &facts(), Lingua::Pt).unwrap();
        assert!(en.starts_with("<!-- generated by kf docs-init"));
        assert!(en.contains("to confirm"));
        assert!(pt.starts_with("<!-- gerado por kf docs-init"));
        assert!(pt.contains("a confirmar"));
    }

    #[test]
    fn config_is_json_with_the_required_keys() {
        let body = render("config", &facts(), Lingua::En).unwrap();
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert!(v["test"]["cmd"].is_string());
        assert_eq!(v["docs"]["nivel"], "minimo");
    }

    #[test]
    fn feature_map_seeds_one_wip_row_per_module() {
        let body = render("feature-map", &facts(), Lingua::En).unwrap();
        let table = crate::featuremap::parse(&body).unwrap();
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0].cells[0], "login");
        assert_eq!(table.rows[0].cells[1], "wip");
        assert_eq!(table.rows[0].cells[2], "`src/login.rs`");
        assert_eq!(table.rows[0].cells[3], "`tests/login.rs`");
    }

    #[test]
    fn feature_map_tests_column_stays_empty_without_a_test_file() {
        let mut f = facts();
        f.modules[0].tests = None;
        let body = render("feature-map", &f, Lingua::En).unwrap();
        let table = crate::featuremap::parse(&body).unwrap();
        assert_eq!(table.rows[0].cells[3], "-");
    }

    #[test]
    fn development_gates_match_the_detected_gates() {
        let body = render("development", &facts(), Lingua::En).unwrap();
        assert!(body.contains("- `cargo test`"));
        let mut f = facts();
        f.gates = vec!["cargo fmt --check".to_string(), "cargo test".to_string()];
        let body = render("development", &f, Lingua::En).unwrap();
        assert!(body.contains("- `cargo fmt --check`"));
        assert!(body.contains("- `cargo test`"));
    }

    #[test]
    fn adr_0001_is_proposed_with_unconfirmed_alternatives() {
        let body = render("adr", &facts(), Lingua::En).unwrap();
        assert!(body.contains("## 0001 Stack"));
        assert!(body.contains("Status: proposed"));
        assert!(body.contains("Alternatives: to confirm"));
    }

    fn standalone_numbers(body: &str) -> Vec<String> {
        let chars: Vec<char> = body.chars().collect();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i].is_ascii_digit() {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let bare = (start == 0 || !word(chars[start - 1]))
                    && (i == chars.len() || !word(chars[i]));
                if bare {
                    out.push(chars[start..i].iter().collect());
                }
            } else {
                i += 1;
            }
        }
        out
    }

    #[test]
    fn empty_facts_invent_nothing() {
        let empty = Facts::empty();
        for s in crate::spec::TABLE {
            for lingua in [Lingua::En, Lingua::Pt] {
                let body = render(s.id, &empty, lingua).unwrap();
                for token in standalone_numbers(&body) {
                    assert!(
                        token == "0001" || token.starts_with('-'),
                        "{} ({:?}) invents the number {token:?}",
                        s.id,
                        lingua
                    );
                }
                assert!(
                    body.contains(lingua.confirm()),
                    "{} ({:?}) has no confirm placeholder",
                    s.id,
                    lingua
                );
            }
        }
    }
}
