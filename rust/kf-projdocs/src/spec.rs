use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    Minimo,
    Padrao,
    Completo,
}

impl Nivel {
    pub const ALL: [Nivel; 3] = [Nivel::Minimo, Nivel::Padrao, Nivel::Completo];

    pub fn name(self) -> &'static str {
        match self {
            Nivel::Minimo => "minimo",
            Nivel::Padrao => "padrao",
            Nivel::Completo => "completo",
        }
    }

    pub fn parse(s: &str) -> Option<Nivel> {
        Nivel::ALL.into_iter().find(|n| n.name() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct DocSpec {
    pub id: &'static str,
    pub path: &'static str,
    pub nivel: Nivel,
    pub sections: &'static [&'static str],
    pub max_bytes: Option<usize>,
    pub generator: &'static str,
}

const fn d(
    id: &'static str,
    path: &'static str,
    nivel: Nivel,
    sections: &'static [&'static str],
    max_bytes: Option<usize>,
    generator: &'static str,
) -> DocSpec {
    DocSpec {
        id,
        path,
        nivel,
        sections,
        max_bytes,
        generator,
    }
}

use Nivel::{Completo, Minimo, Padrao};

pub(crate) const TABLE: &[DocSpec] = &[
    d(
        "agents",
        "AGENTS.md",
        Minimo,
        &["Read order", "Hard rules", "Commands"],
        Some(4096),
        "agents",
    ),
    d(
        "claude",
        "CLAUDE.md",
        Minimo,
        &["@AGENTS.md"],
        Some(1024),
        "claude",
    ),
    d(
        "config",
        "kaizen.config.json",
        Minimo,
        &["test.cmd", "docs"],
        None,
        "config",
    ),
    d(
        "pr-template",
        ".github/pull_request_template.md",
        Minimo,
        &["Done", "Decisions", "To do", "Proof", "Checklist"],
        Some(2048),
        "pr-template",
    ),
    d(
        "feature-map",
        "docs/feature-map.md",
        Padrao,
        &[
            "Feature", "Status", "Code", "Tests", "API", "Data", "Events", "SP",
        ],
        None,
        "feature-map",
    ),
    d(
        "adr",
        "docs/adr/README.md",
        Padrao,
        &["Template", "0001 Stack", "Status", "Review trigger"],
        None,
        "adr",
    ),
    d(
        "scope",
        "docs/scope.md",
        Padrao,
        &["In", "Out", "Exit criteria"],
        None,
        "scope",
    ),
    d(
        "development",
        "docs/development.md",
        Padrao,
        &["Setup", "Test", "Gates"],
        None,
        "development",
    ),
    d(
        "git-workflow",
        "docs/git-workflow.md",
        Padrao,
        &["Branches", "Commits", "Pull requests"],
        None,
        "git-workflow",
    ),
    d(
        "glossary",
        "docs/glossary.md",
        Padrao,
        &["Terms"],
        None,
        "glossary",
    ),
    d(
        "ci",
        ".github/workflows/ci.yml",
        Padrao,
        &["gates"],
        None,
        "ci",
    ),
    d(
        "design",
        "docs/DESIGN.md",
        Padrao,
        &["Principles", "Design system", "Components", "Accessibility"],
        None,
        "design",
    ),
    d(
        "requirements",
        "docs/requirements.md",
        Completo,
        &["Functional", "Non-functional"],
        None,
        "requirements",
    ),
    d(
        "architecture",
        "docs/architecture.md",
        Completo,
        &["Overview", "Components", "Data flow"],
        None,
        "architecture",
    ),
    d(
        "decisions",
        "docs/decisions.md",
        Completo,
        &["Decision", "Evidence", "Date"],
        None,
        "decisions",
    ),
    d(
        "risks",
        "docs/risks.md",
        Completo,
        &["Risk", "Trigger", "Mitigation"],
        None,
        "risks",
    ),
    d(
        "metrics",
        "docs/metrics.md",
        Completo,
        &["Metric", "Owner", "Target"],
        None,
        "metrics",
    ),
    d(
        "threat-model",
        "docs/threat-model.md",
        Completo,
        &["Assets", "Threats", "Mitigations"],
        None,
        "threat-model",
    ),
    d(
        "roadmap",
        "docs/roadmap.md",
        Completo,
        &["Now", "Next", "Later"],
        None,
        "roadmap",
    ),
    d(
        "diagrams",
        "docs/diagrams/README.md",
        Completo,
        &["Index"],
        None,
        "diagrams",
    ),
    d(
        "deny",
        "deny.toml",
        Completo,
        &["[licenses]", "[bans]", "[sources]"],
        None,
        "deny",
    ),
];

pub(crate) fn table(nivel: Nivel) -> Vec<&'static DocSpec> {
    TABLE.iter().filter(|s| s.nivel <= nivel).collect()
}

pub fn markdown(nivel: Nivel) -> String {
    let mut out =
        String::from("| Id | Path | Level | Limit | Required sections |\n|---|---|---|---|---|\n");
    for s in table(nivel) {
        let limit = s.max_bytes.map_or("-".to_string(), |b| format!("{b} B"));
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} |\n",
            s.id,
            s.path,
            s.nivel.name(),
            limit,
            s.sections.join(", ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn levels_are_nested() {
        let ids = |n| table(n).iter().map(|s| s.id).collect::<HashSet<_>>();
        assert!(ids(Nivel::Minimo).is_subset(&ids(Nivel::Padrao)));
        assert!(ids(Nivel::Padrao).is_subset(&ids(Nivel::Completo)));
        assert!(ids(Nivel::Minimo).len() < ids(Nivel::Padrao).len());
        assert!(ids(Nivel::Padrao).len() < ids(Nivel::Completo).len());
        assert_eq!(table(Nivel::Completo).len(), TABLE.len());
    }

    #[test]
    fn ids_and_paths_are_unique() {
        let ids = TABLE.iter().map(|s| s.id).collect::<HashSet<_>>();
        let paths = TABLE.iter().map(|s| s.path).collect::<HashSet<_>>();
        assert_eq!(ids.len(), TABLE.len());
        assert_eq!(paths.len(), TABLE.len());
    }

    #[test]
    fn paths_are_relative_and_clean() {
        for s in TABLE {
            assert!(!s.path.starts_with('/'), "{}", s.path);
            assert!(!s.path.contains(".."), "{}", s.path);
            assert!(!s.path.contains("//"), "{}", s.path);
            assert!(!s.sections.is_empty(), "{}", s.id);
        }
    }

    #[test]
    fn stable_ids_exist_at_their_level() {
        let at = |id: &str| TABLE.iter().find(|s| s.id == id).map(|s| s.nivel);
        for id in ["agents", "claude", "config", "pr-template"] {
            assert_eq!(at(id), Some(Nivel::Minimo), "{id}");
        }
        for id in [
            "feature-map",
            "adr",
            "scope",
            "development",
            "git-workflow",
            "glossary",
            "ci",
            "design",
        ] {
            assert_eq!(at(id), Some(Nivel::Padrao), "{id}");
        }
        for id in [
            "requirements",
            "architecture",
            "decisions",
            "risks",
            "metrics",
            "threat-model",
            "roadmap",
            "diagrams",
            "deny",
        ] {
            assert_eq!(at(id), Some(Nivel::Completo), "{id}");
        }
    }

    #[test]
    fn design_doc_is_at_padrao_with_the_required_sections() {
        let d = TABLE.iter().find(|s| s.id == "design").unwrap();
        assert_eq!(d.nivel, Nivel::Padrao);
        assert_eq!(d.path, "docs/DESIGN.md");
        assert_eq!(
            d.sections,
            ["Principles", "Design system", "Components", "Accessibility"]
        );
    }

    #[test]
    fn agents_is_capped_at_4_kib() {
        let a = TABLE.iter().find(|s| s.id == "agents").unwrap();
        assert_eq!(a.max_bytes, Some(4096));
    }

    #[test]
    fn feature_map_has_the_eight_columns() {
        let f = TABLE.iter().find(|s| s.id == "feature-map").unwrap();
        assert_eq!(
            f.sections,
            ["Feature", "Status", "Code", "Tests", "API", "Data", "Events", "SP"]
        );
    }

    #[test]
    fn level_names_match_kf_config() {
        let names: Vec<&str> = Nivel::ALL.iter().map(|n| n.name()).collect();
        assert_eq!(names, kf_config::DOCS_NIVEIS);
        for n in Nivel::ALL {
            assert_eq!(Nivel::parse(n.name()), Some(n));
        }
        assert_eq!(Nivel::parse("x"), None);
    }

    #[test]
    fn markdown_lists_every_doc_of_the_level() {
        let md = markdown(Nivel::Padrao);
        assert_eq!(md.lines().count(), 2 + table(Nivel::Padrao).len());
        assert!(md.contains("| `agents` | `AGENTS.md` | minimo | 4096 B |"));
        assert!(!md.contains("`risks`"));
    }
}
