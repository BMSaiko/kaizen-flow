pub mod bench;
pub mod check;
pub mod cli;
pub mod detect;
pub mod exec;
pub mod facts;
pub mod featuremap;
pub mod gen;
pub mod index;
pub mod profile;
pub mod route;
pub mod spec;
pub mod templates;

pub use bench::run_bench;
pub use gen::run_docs_init;

use detect::detect;
use serde_json::json;
use spec::{markdown, table, Nivel};
use std::path::Path;

pub const USAGE: &str = "usage: kf docs-spec [--json] [--nivel minimo|padrao|completo] | --markdown [--nivel N] | --detect <repo> [--json]\n";

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn fail(msg: &str) -> (String, String, i32) {
    (String::new(), format!("kf docs-spec: {msg}\n{USAGE}"), 2)
}

const CHECK_USAGE: &str = "usage: kf docs-check [REPO] [--nivel minimo|padrao|completo] [--json] [--changed BASE] [--hook] [--doc ID]\n";
const FEATURE_MAP_USAGE: &str =
    "usage: kf feature-map check [REPO] [--json] [--changed BASE] [--hook]\n";

const VALUE_FLAGS: [&str; 3] = ["--nivel", "--changed", "--doc"];
const BOOL_FLAGS: [&str; 2] = ["--json", "--hook"];

fn unknown_flag(args: &[String]) -> Option<&str> {
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if VALUE_FLAGS.contains(&a.as_str()) {
            skip = true;
        } else if a.starts_with("--") && !BOOL_FLAGS.contains(&a.as_str()) {
            return Some(a);
        }
    }
    None
}

fn positional(args: &[String]) -> Option<&str> {
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if VALUE_FLAGS.contains(&a.as_str()) {
            skip = true;
        } else if !a.starts_with("--") {
            return Some(a);
        }
    }
    None
}

fn run_check(
    args: &[String],
    usage: &str,
    name: &str,
    only: Option<&str>,
) -> (String, String, i32) {
    let hook = args.iter().any(|a| a == "--hook");
    let fail = |msg: &str| -> (String, String, i32) {
        let rc = if hook { 0 } else { 2 };
        (String::new(), format!("kf {name}: {msg}\n{usage}"), rc)
    };
    if let Some(flag) = unknown_flag(args) {
        return fail(&format!("unknown flag {flag}"));
    }
    let nivel = match option(args, "--nivel") {
        None => None,
        Some(v) => match Nivel::parse(v) {
            Some(n) => Some(n),
            None => return fail(&format!("invalid --nivel {v:?} (minimo|padrao|completo)")),
        },
    };
    for flag in VALUE_FLAGS.iter() {
        if args.iter().any(|a| a == flag) && option(args, flag).is_none_or(|v| v.starts_with("--"))
        {
            return fail(&format!("{flag} needs a value"));
        }
    }
    let repo = positional(args).unwrap_or(".");
    let root = Path::new(repo);
    if !root.is_dir() {
        return fail(&format!("not a directory: {repo}"));
    }
    let doc = only.or_else(|| option(args, "--doc"));
    if let Some(id) = doc {
        if !spec::TABLE.iter().any(|s| s.id == id) {
            return fail(&format!("unknown doc id {id:?}"));
        }
    }
    let opts = check::Options {
        nivel,
        changed: option(args, "--changed").map(str::to_string),
        only: doc.map(str::to_string),
        force_doc: only.map(str::to_string),
    };
    let report = match check::check(root, &opts) {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    let json_out = args.iter().any(|a| a == "--json");
    let out = if json_out {
        format!("{}\n", report.to_json())
    } else {
        report.human()
    };
    if hook {
        let err = if report.findings.is_empty() {
            String::new()
        } else {
            format!(
                "kf {name}: {} errors, {} warnings (run kf {name} for details)\n",
                report.errors(),
                report.warnings()
            )
        };
        let out = if json_out { out } else { String::new() };
        return (out, err, 0);
    }
    let rc = if report.errors() > 0 { 1 } else { 0 };
    (out, String::new(), rc)
}

pub fn run_docs_check(args: &[String]) -> (String, String, i32) {
    run_check(args, CHECK_USAGE, "docs-check", None)
}

pub fn run_feature_map(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("check") => run_check(
            &args[1..],
            FEATURE_MAP_USAGE,
            "feature-map",
            Some("feature-map"),
        ),
        _ => (
            String::new(),
            format!("kf feature-map: expected the subcommand check\n{FEATURE_MAP_USAGE}"),
            2,
        ),
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let nivel = match option(args, "--nivel") {
        None => Nivel::Completo,
        Some(v) => match Nivel::parse(v) {
            Some(n) => n,
            None => return fail(&format!("invalid --nivel {v:?} (minimo|padrao|completo)")),
        },
    };
    if args.iter().any(|a| a == "--detect") {
        let Some(repo) = option(args, "--detect").filter(|r| !r.starts_with("--")) else {
            return fail("--detect needs a repo path");
        };
        let root = Path::new(repo);
        if !root.is_dir() {
            return fail(&format!("not a directory: {repo}"));
        }
        let d = detect(root);
        let out = if args.iter().any(|a| a == "--json") {
            format!(
                "{}\n",
                json!({"v": 1, "kind": d.kind, "code_roots": d.code_roots})
            )
        } else {
            format!("{} {}\n", d.kind.name(), d.code_roots.join(","))
        };
        return (out, String::new(), 0);
    }
    if args.iter().any(|a| a == "--markdown") {
        return (markdown(nivel), String::new(), 0);
    }
    let docs = table(nivel);
    let out = if args.iter().any(|a| a == "--json") {
        format!("{}\n", json!({"v": 1, "nivel": nivel, "docs": docs}))
    } else {
        docs.iter()
            .map(|s| format!("{}\t{}\t{}\n", s.id, s.path, s.nivel.name()))
            .collect()
    };
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn json_lists_docs_of_the_level() {
        let (out, _, rc) = run(&a(&["--json", "--nivel", "minimo"]));
        assert_eq!(rc, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["nivel"], "minimo");
        let docs = v["docs"].as_array().unwrap();
        assert_eq!(docs.len(), table(Nivel::Minimo).len());
        let agents = &docs[0];
        assert_eq!(agents["id"], "agents");
        assert_eq!(agents["path"], "AGENTS.md");
        assert_eq!(agents["max_bytes"], 4096);
        assert_eq!(agents["generator"], "agents");
        assert!(!agents["sections"].as_array().unwrap().is_empty());
    }

    #[test]
    fn default_level_is_the_whole_table() {
        let (out, _, _) = run(&a(&["--json"]));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["docs"].as_array().unwrap().len(), spec::TABLE.len());
    }

    #[test]
    fn detect_json_reports_kind_and_roots() {
        for (name, kind) in [
            ("rust", "rust"),
            ("node", "node"),
            ("python", "python"),
            ("java", "java"),
            ("other", "other"),
        ] {
            let (out, _, rc) = run(&a(&["--detect", &fixture(name), "--json"]));
            assert_eq!(rc, 0, "{name}");
            let v: serde_json::Value = serde_json::from_str(&out).unwrap();
            assert_eq!(v["kind"], kind, "{name}");
        }
    }

    #[test]
    fn errors_are_clear() {
        assert_eq!(run(&a(&["--nivel", "x"])).2, 2);
        assert!(run(&a(&["--nivel", "x"])).1.contains("invalid --nivel"));
        assert_eq!(run(&a(&["--detect"])).2, 2);
        assert_eq!(run(&a(&["--detect", "/nonexistent-kf-projdocs"])).2, 2);
    }

    #[test]
    fn unknown_flags_are_usage_errors() {
        let repo = fixture("rust");
        let (_, err, rc) = run_docs_check(&a(&[&repo, "--nivle", "completo"]));
        assert_eq!(rc, 2);
        assert!(err.contains("unknown flag --nivle"));
        assert_eq!(run_docs_check(&a(&[&repo, "--jsn"])).2, 2);
    }

    #[test]
    fn changed_base_and_detect_are_validated() {
        let repo = fixture("rust");
        assert_eq!(run_docs_check(&a(&[&repo, "--changed", "-p"])).2, 2);
        assert_eq!(run_docs_check(&a(&[&repo, "--detect", "x"])).2, 2);
    }

    #[test]
    fn check_return_codes() {
        let repo = fixture("rust");
        assert_eq!(run_docs_check(&a(&[&repo, "--nivel", "x"])).2, 2);
        assert_eq!(run_docs_check(&a(&[&repo, "--nivel"])).2, 2);
        assert_eq!(run_docs_check(&a(&["/nonexistent-kf-projdocs"])).2, 2);
        assert_eq!(run_docs_check(&a(&[&repo, "--doc", "nope"])).2, 2);
        let (_, _, rc) = run_docs_check(&a(&[&repo, "--nivel", "minimo"]));
        assert!(rc == 0 || rc == 1);
    }

    #[test]
    fn hook_never_blocks() {
        let repo = fixture("rust");
        let (out, _, rc) = run_docs_check(&a(&[&repo, "--hook", "--nivle", "x"]));
        assert_eq!((out.as_str(), rc), ("", 0));
        let (out, err, rc) = run_docs_check(&a(&[&repo, "--hook", "--nivel", "completo"]));
        assert_eq!((out.as_str(), rc), ("", 0));
        assert!(err.is_empty() || err.contains("errors"));
        let (out, _, rc) = run_docs_check(&a(&[&repo, "--hook", "--json"]));
        assert_eq!(rc, 0);
        assert!(out.starts_with('{'));
    }

    #[test]
    fn feature_map_needs_the_check_subcommand() {
        let (_, err, rc) = run_feature_map(&a(&[]));
        assert_eq!(rc, 2);
        assert!(err.contains("expected the subcommand check"));
        assert_eq!(run_feature_map(&a(&["check", "--bogus"])).2, 2);
        assert_eq!(run_feature_map(&a(&["check", "--changed"])).2, 2);
    }

    #[test]
    fn plain_output_is_tab_separated() {
        let (out, _, rc) = run(&a(&["--nivel", "minimo"]));
        assert_eq!(rc, 0);
        assert!(out.starts_with("agents\tAGENTS.md\tminimo\n"));
    }
}

#[cfg(test)]
mod consistency {
    use super::*;

    const BEGIN: &str = "<!-- docs-spec:begin -->";
    const END: &str = "<!-- docs-spec:end -->";

    fn document() -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/project-docs.md"),
        )
        .expect("docs/project-docs.md")
    }

    #[test]
    fn project_docs_table_matches_the_spec() {
        let doc = document();
        let start = doc.find(BEGIN).expect("begin marker") + BEGIN.len();
        let end = doc.find(END).expect("end marker");
        assert_eq!(doc[start..end].trim(), markdown(Nivel::Completo).trim());
    }

    #[test]
    fn project_docs_names_every_level_and_id() {
        let doc = document();
        for n in Nivel::ALL {
            assert!(doc.contains(n.name()), "{}", n.name());
        }
        for s in spec::TABLE {
            assert!(doc.contains(&format!("`{}`", s.id)), "{}", s.id);
        }
    }
}
