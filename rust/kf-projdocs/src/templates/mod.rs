use crate::detect::ProjectKind;
use crate::gen::{Facts, Lingua};
use crate::spec::Nivel;

pub(crate) fn render(id: &str, facts: &Facts, lingua: Lingua) -> Option<String> {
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
        "design" => Some(design(facts, lingua)),
        "deny" => Some(deny(facts, lingua)),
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
        "{}\n## Done\n{c}\n\n## Decisions\n{c}\n\n## To do\n{c}\n\n## Proof\n{c}\n\n## Checklist\n- [ ] gates green\n- [ ] feature map updated\n- [ ] ADR for new decisions\n- [ ] scope respected\n- [ ] no secrets\n",
        lingua.banner()
    )
}

fn feature_name(module: &str) -> String {
    let last = module.rsplit('/').next().unwrap_or(module);
    match last.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s.to_string(),
        _ => last.to_string(),
    }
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
        let code = if m.is_dir {
            format!("`{}/`", m.path)
        } else {
            format!("`{}`", m.path)
        };
        out.push_str(&format!(
            "| {} | wip | {code} | {tests} | - | - | - | - |\n",
            feature_name(&m.path)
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
    let completo = facts.nivel == Some(Nivel::Completo);
    let sharded = facts.kind == ProjectKind::Rust && facts.ci_shards > 1;
    let mut steps = String::from("      - uses: actions/checkout@v4\n");
    match facts.kind {
        ProjectKind::Rust => {
            steps.push_str(
                "      - name: toolchain Rust (rustfmt + clippy)\n        run: rustup toolchain install stable --profile minimal --component clippy --component rustfmt --no-self-update\n      - uses: Swatinem/rust-cache@v2\n      - run: cargo fmt --check\n      - run: cargo clippy --all-targets -- -D warnings\n",
            );
            if !sharded {
                steps.push_str("      - run: cargo test\n");
            }
            if completo {
                steps.push_str(
                    "      - name: cargo audit\n        run: command -v cargo-audit >/dev/null || cargo install cargo-audit --locked && cargo audit\n      - name: cargo deny\n        run: command -v cargo-deny >/dev/null || cargo install cargo-deny --locked && cargo deny check\n",
                );
            }
        }
        ProjectKind::Node => {
            steps.push_str(
                "      - uses: actions/setup-node@v4\n        with:\n          node-version: 22\n          cache: npm\n      - run: npm ci\n      - run: npm run lint --if-present\n      - run: npm test\n      - run: npm run build --if-present\n",
            );
        }
        ProjectKind::Python => {
            steps.push_str(
                "      - uses: actions/setup-python@v5\n        with:\n          python-version: \"3.12\"\n      - run: python -m pip install --user ruff pytest\n      - run: ruff check .\n      - run: python -m pytest\n",
            );
        }
        ProjectKind::Java => {
            steps.push_str(
                "      - uses: actions/setup-java@v4\n        with:\n          distribution: temurin\n          java-version: \"21\"\n      - run: mvn test\n",
            );
        }
        ProjectKind::Other => {
            steps.push_str(&format!(
                "      - name: gates ({})\n        run: echo \"define the project gates\"\n",
                lingua.confirm()
            ));
        }
    }
    steps.push_str(
        "      - name: docs-check\n        run: |\n          if ! command -v kf >/dev/null; then\n            cargo install --git https://github.com/BMSaiko/kaizen-flow --locked kf\n          fi\n          kf docs-check\n",
    );
    let tests = if sharded {
        sharded_tests(facts.ci_shards)
    } else {
        String::new()
    };
    format!(
        "# generated by kf docs-init\nname: gates\non: [push, pull_request]\npermissions:\n  contents: read\njobs:\n  gates:\n    runs-on: ubuntu-latest\n    steps:\n{steps}{tests}"
    )
}

fn sharded_tests(shards: u64) -> String {
    let list = (1..=shards)
        .map(|shard| shard.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "  tests:\n    runs-on: ubuntu-latest\n    strategy:\n      fail-fast: false\n      matrix:\n        shard: [{list}]\n    steps:\n      - uses: actions/checkout@v4\n      - name: toolchain Rust\n        run: rustup toolchain install stable --profile minimal --no-self-update\n      - uses: taiki-e/install-action@nextest\n      - uses: Swatinem/rust-cache@v2\n      - run: cargo nextest run --partition count:${{{{ matrix.shard }}}}/{shards}\n      - if: matrix.shard == 1\n        run: cargo test --doc\n"
    )
}

fn design(facts: &Facts, lingua: Lingua) -> String {
    let c = lingua.confirm();
    let system = if facts.design_docs.is_empty() {
        c.to_string()
    } else {
        facts
            .design_docs
            .iter()
            .map(|d| format!("- `{d}`"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "{}\n# Design\n\n## Principles\n{c}\n\n## Design system\n{system}\n\n## Components\n{c}\n\n## Accessibility\n{c}\n",
        lingua.banner()
    )
}

fn deny(facts: &Facts, lingua: Lingua) -> String {
    let _ = facts;
    format!(
        "{}\n[licenses]\nallow = [\n  \"MIT\",\n  \"Apache-2.0\",\n  \"BSD-3-Clause\",\n  \"Unicode-3.0\",\n]\n\n[licenses.private]\nignore = true\n\n[bans]\nmultiple-versions = \"warn\"\n\n[sources]\nunknown-registry = \"warn\"\nunknown-git = \"warn\"\n",
        lingua.comment()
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
            test_cmd: Some("cargo test".to_string()),
            nivel: Some(Nivel::Minimo),
            gates: vec!["cargo test".to_string()],
            ci_shards: 1,
            modules: vec![ModuleFact {
                path: "src/login.rs".to_string(),
                tests: Some("tests/login.rs".to_string()),
                is_dir: false,
            }],
            branches: vec!["main".to_string()],
            commit_types: vec!["feat".to_string()],
            project_name: Some("demo".to_string()),
            ui: false,
            design_docs: Vec::new(),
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
    fn feature_map_cites_directories_with_a_trailing_slash() {
        let mut f = facts();
        f.modules = vec![ModuleFact {
            path: "app".to_string(),
            tests: None,
            is_dir: true,
        }];
        let body = render("feature-map", &f, Lingua::En).unwrap();
        let table = crate::featuremap::parse(&body).unwrap();
        assert_eq!(table.rows[0].cells[2], "`app/`");
        assert_eq!(table.rows[0].cells[0], "app");
    }

    #[test]
    fn feature_name_falls_back_for_dot_directories() {
        let mut f = facts();
        f.modules = vec![ModuleFact {
            path: ".storybook".to_string(),
            tests: None,
            is_dir: true,
        }];
        let body = render("feature-map", &f, Lingua::En).unwrap();
        let table = crate::featuremap::parse(&body).unwrap();
        assert_eq!(table.rows[0].cells[0], ".storybook");
        assert_eq!(table.rows[0].cells[2], "`.storybook/`");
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

    fn facts_of_kind(kind: ProjectKind, nivel: Nivel) -> Facts {
        Facts {
            kind,
            test_cmd: crate::gen::test_cmd(kind),
            nivel: Some(nivel),
            ..facts()
        }
    }

    #[test]
    fn ci_workflow_is_pinned_and_read_only_per_kind() {
        for (kind, wants) in [
            (
                ProjectKind::Rust,
                vec![
                    "cargo fmt --check",
                    "cargo clippy",
                    "cargo test",
                    "rustup toolchain",
                    "Swatinem/rust-cache@v2",
                ],
            ),
            (
                ProjectKind::Node,
                vec!["setup-node", "npm run lint", "npm test", "npm run build"],
            ),
            (ProjectKind::Python, vec!["setup-python", "ruff", "pytest"]),
            (ProjectKind::Java, vec!["setup-java", "mvn test"]),
        ] {
            let body = render("ci", &facts_of_kind(kind, Nivel::Padrao), Lingua::En).unwrap();
            assert!(body.contains("permissions:"), "{kind:?}");
            assert!(body.contains("contents: read"), "{kind:?}");
            assert!(body.contains("actions/checkout@"), "{kind:?}");
            for w in wants {
                assert!(body.contains(w), "{kind:?} sem {w:?}: {body}");
            }
        }
    }

    #[test]
    fn ci_rust_splits_tests_only_when_shards_are_configured() {
        let mut f = facts();
        assert!(!render("ci", &f, Lingua::En).unwrap().contains("matrix"));
        f.ci_shards = 2;
        let body = render("ci", &f, Lingua::En).unwrap();
        assert!(body.contains("shard: [1, 2]"), "{body}");
        assert!(
            body.contains("cargo nextest run --partition count:${{ matrix.shard }}/2"),
            "{body}"
        );
        assert!(!body.contains("- run: cargo test\n"), "{body}");
    }

    #[test]
    fn ci_other_kind_gets_only_checkout_and_docs_check() {
        let body = render(
            "ci",
            &facts_of_kind(ProjectKind::Other, Nivel::Padrao),
            Lingua::En,
        )
        .unwrap();
        assert!(body.contains("actions/checkout@"));
        assert!(body.contains("docs-check"));
        assert!(!body.contains("cargo test"), "{body}");
        assert!(!body.contains("cargo clippy"), "{body}");
        assert!(!body.contains("cargo fmt"), "{body}");
        assert!(!body.contains("npm"), "{body}");
    }

    #[test]
    fn ci_rust_cache_is_rust_only() {
        for kind in [
            ProjectKind::Node,
            ProjectKind::Python,
            ProjectKind::Java,
            ProjectKind::Other,
        ] {
            let body = render("ci", &facts_of_kind(kind, Nivel::Completo), Lingua::En).unwrap();
            assert!(
                !body.contains("rust-cache"),
                "{kind:?} com rust-cache: {body}"
            );
        }
    }

    #[test]
    fn ci_docs_check_step_installs_kf_when_missing() {
        let body = render("ci", &facts(), Lingua::En).unwrap();
        assert!(body.contains("command -v kf"), "{body}");
        assert!(
            body.contains("cargo install --git https://github.com/BMSaiko/kaizen-flow --locked kf"),
            "{body}"
        );
        assert!(body.contains("kf docs-check"), "{body}");
    }

    #[test]
    fn deny_toml_allows_the_permissive_licenses() {
        let body = render("deny", &facts(), Lingua::En).unwrap();
        assert!(body.starts_with("# generated by kf docs-init"), "{body}");
        for section in ["[licenses]", "[bans]", "[sources]"] {
            assert!(body.contains(section), "{body}");
        }
        for lic in ["MIT", "Apache-2.0", "BSD-3-Clause", "Unicode-3.0"] {
            assert!(body.contains(lic), "{body}");
        }
        assert!(
            body.contains("[licenses.private]\nignore = true"),
            "sem private.ignore: {body}"
        );
        assert!(
            !body.contains("unlicensed"),
            "chave removida no cargo-deny 0.20+: {body}"
        );
    }

    #[test]
    fn ci_completo_adds_audit_and_deny_for_rust_only() {
        let padrao = render(
            "ci",
            &facts_of_kind(ProjectKind::Rust, Nivel::Padrao),
            Lingua::En,
        )
        .unwrap();
        assert!(!padrao.contains("cargo audit"), "{padrao}");
        assert!(!padrao.contains("cargo deny"), "{padrao}");
        let completo = render(
            "ci",
            &facts_of_kind(ProjectKind::Rust, Nivel::Completo),
            Lingua::En,
        )
        .unwrap();
        assert!(completo.contains("cargo audit"), "{completo}");
        assert!(completo.contains("cargo deny"), "{completo}");
        assert!(
            completo.contains(
                "command -v cargo-audit >/dev/null || cargo install cargo-audit --locked"
            ),
            "install de cargo-audit sem guarda: {completo}"
        );
        assert!(
            completo
                .contains("command -v cargo-deny >/dev/null || cargo install cargo-deny --locked"),
            "install de cargo-deny sem guarda: {completo}"
        );
        let node = render(
            "ci",
            &facts_of_kind(ProjectKind::Node, Nivel::Completo),
            Lingua::En,
        )
        .unwrap();
        assert!(!node.contains("cargo audit"), "{node}");
    }

    #[test]
    fn pr_template_has_all_sections_and_the_checklist() {
        let body = render("pr-template", &facts(), Lingua::En).unwrap();
        for s in [
            "## Done",
            "## Decisions",
            "## To do",
            "## Proof",
            "## Checklist",
        ] {
            assert!(body.contains(s), "sem {s:?}: {body}");
        }
        for item in ["gates", "feature map", "ADR", "scope", "secrets"] {
            assert!(body.contains(item), "checklist sem {item:?}: {body}");
        }
        assert!(body.contains("- [ ]"), "{body}");
    }

    #[test]
    fn design_template_has_the_four_sections_in_both_languages() {
        for lingua in [Lingua::En, Lingua::Pt] {
            let body = render("design", &facts(), lingua).unwrap();
            for s in [
                "## Principles",
                "## Design system",
                "## Components",
                "## Accessibility",
            ] {
                assert!(body.contains(s), "sem {s:?}: {body}");
            }
            assert!(body.contains(lingua.confirm()), "{body}");
        }
    }

    #[test]
    fn design_template_lists_existing_design_docs() {
        let mut f = facts();
        f.design_docs = vec!["docs/ux-ui-design.md".to_string()];
        let body = render("design", &f, Lingua::En).unwrap();
        assert!(body.contains("`docs/ux-ui-design.md`"), "{body}");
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
        let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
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
