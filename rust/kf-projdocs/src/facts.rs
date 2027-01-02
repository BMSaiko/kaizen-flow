use crate::detect::{detect_files, list_files, ProjectKind};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const COMMIT_TYPES: [&str; 12] = [
    "feat", "fix", "docs", "chore", "refactor", "test", "style", "perf", "build", "ci", "revert",
    "vault",
];

const UI_FRAMEWORKS: [&str; 7] = [
    "react",
    "vue",
    "svelte",
    "@angular/core",
    "next",
    "nuxt",
    "gatsby",
];

pub fn has_ui(root: &Path, files: &[String]) -> bool {
    if !files.iter().any(|f| f == "package.json") {
        return false;
    }
    let Ok(bytes) = std::fs::read(root.join("package.json")) else {
        return false;
    };
    let Ok(Value::Object(pkg)) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    for key in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        if pkg
            .get(key)
            .and_then(Value::as_object)
            .is_some_and(|deps| deps.keys().any(|k| UI_FRAMEWORKS.contains(&k.as_str())))
        {
            return true;
        }
    }
    false
}

pub(crate) fn design_docs(files: &[String]) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .filter(|f| f.ends_with(".md") && *f != "docs/DESIGN.md")
        .filter(|f| {
            f.rsplit('/')
                .next()
                .unwrap_or(f)
                .to_lowercase()
                .contains("design")
        })
        .cloned()
        .collect();
    out.sort();
    out
}

pub fn detect_gates(root: &Path, files: &[String]) -> Vec<String> {
    if files.iter().any(|f| f == "kaizen.config.json") {
        if let Ok(bytes) = std::fs::read(root.join("kaizen.config.json")) {
            if let Ok(Value::Object(config)) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(gate) = config.get("gate").and_then(Value::as_object) {
                    let rank = |k: &&String| match k.as_str() {
                        "full" => 0,
                        "diff" => 1,
                        _ => 2,
                    };
                    let mut keys: Vec<&String> = gate.keys().collect();
                    keys.sort_by(|a, b| (rank(a), a).cmp(&(rank(b), b)));
                    let mut out = Vec::new();
                    for key in keys {
                        match &gate[key] {
                            Value::Array(items) => out.extend(
                                items.iter().filter_map(|v| v.as_str().map(str::to_string)),
                            ),
                            Value::String(s) => out.push(s.clone()),
                            _ => {}
                        }
                    }
                    if !out.is_empty() {
                        return out;
                    }
                }
            }
        }
    }
    conventional_gates_for(root, files)
}

fn conventional_gates_for(root: &Path, files: &[String]) -> Vec<String> {
    let has = |name: &str| files.iter().any(|f| f == name);
    let read = |name: &str| std::fs::read(root.join(name)).ok();
    if has("Cargo.toml") {
        return vec!["cargo test".to_string()];
    }
    if has("package.json") {
        let pkg = read("package.json").and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let has_test_script = pkg
            .as_ref()
            .and_then(|v| v.get("scripts"))
            .and_then(Value::as_object)
            .is_some_and(|s| s.contains_key("test"));
        if has_test_script {
            return vec!["npm test".to_string()];
        }
        return Vec::new();
    }
    if has("pyproject.toml") || has("setup.py") || has("requirements.txt") {
        return vec!["python -m pytest".to_string()];
    }
    if has("pom.xml") || has("build.gradle") || has("build.gradle.kts") {
        return vec!["mvn test".to_string()];
    }
    Vec::new()
}

pub(crate) fn project_name(root: &Path, files: &[String]) -> Option<String> {
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
    if files.iter().any(|f| f == "package.json") {
        if let Some(text) = read("package.json") {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(name) = v.get("name").and_then(Value::as_str) {
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
    }
    for marker in ["Cargo.toml", "pyproject.toml"] {
        if !files.iter().any(|f| f == marker) {
            continue;
        }
        let Some(text) = read(marker) else { continue };
        let mut in_package = false;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                in_package = t == "[package]" || t == "[project]";
                continue;
            }
            if in_package {
                if let Some(rest) = t.strip_prefix("name") {
                    let rest = rest.trim_start_matches([' ', '=']);
                    if let Some(q) = rest.strip_prefix('"') {
                        if let Some(end) = q.find('"') {
                            let name = &q[..end];
                            if !name.is_empty() {
                                return Some(name.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    if files.iter().any(|f| f == "pom.xml") {
        if let Some(text) = read("pom.xml") {
            if let Some(start) = text.find("<artifactId>") {
                let rest = &text[start + "<artifactId>".len()..];
                if let Some(end) = rest.find("</artifactId>") {
                    let name = rest[..end].trim();
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn git_facts(root: &Path) -> (Vec<String>, Vec<String>) {
    let run = |args: &[&str]| -> Option<String> {
        let o = kf_git::command_in(root).args(args).output().ok()?;
        if o.status.success() {
            Some(String::from_utf8_lossy(&o.stdout).to_string())
        } else {
            None
        }
    };
    let branches = run(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .map(|out| {
            let mut v: Vec<String> = out.lines().map(str::to_string).collect();
            v.sort();
            v
        })
        .unwrap_or_default();
    let mut commit_types: BTreeSet<String> = BTreeSet::new();
    if let Some(log) = run(&["log", "--format=%s", "-n", "500"]) {
        for line in log.lines() {
            let head = line.split(['(', ':', '!', ' ']).next().unwrap_or("");
            if COMMIT_TYPES.contains(&head) {
                commit_types.insert(head.to_string());
            }
        }
    }
    (branches, commit_types.into_iter().collect())
}

pub(crate) fn find_tests(kind: ProjectKind, module: &str, files: &[String]) -> Option<String> {
    let (dir, stem) = match module.rsplit_once('/') {
        Some((d, name)) => match name.rsplit_once('.') {
            Some((s, _)) => (d.to_string(), s.to_string()),
            None => (module.to_string(), name.to_string()),
        },
        None => match module.rsplit_once('.') {
            Some((s, _)) => (".".to_string(), s.to_string()),
            None => (module.to_string(), module.to_string()),
        },
    };
    let prefix = if dir == "." {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut candidates: Vec<String> = files.to_vec();
    candidates.sort();
    let under = |f: &str, p: &str| f.starts_with(p);
    match kind {
        ProjectKind::Rust => candidates
            .iter()
            .find(|f| {
                (**f == format!("tests/{stem}.rs"))
                    || (**f == format!("{prefix}tests.rs"))
                    || (under(f, "tests/") && f.contains(&stem))
            })
            .cloned(),
        ProjectKind::Node => candidates
            .iter()
            .find(|f| {
                (under(f, &prefix) || under(f, "tests/") || under(f, "__tests__/"))
                    && (f.contains(".test.") || f.contains(".spec.") || f.contains(&stem))
                    && !f.ends_with(".d.ts")
            })
            .cloned(),
        ProjectKind::Python => candidates
            .iter()
            .find(|f| {
                let name = f.rsplit('/').next().unwrap_or(f);
                (under(f, &prefix) || under(f, "tests/"))
                    && (name.starts_with(&format!("test_{stem}")) || name.ends_with("_test.py"))
            })
            .cloned(),
        ProjectKind::Java => candidates
            .iter()
            .find(|f| {
                let name = f.rsplit('/').next().unwrap_or(f);
                (under(f, &prefix) || under(f, "src/test/"))
                    && (name == format!("{stem}Test.java") || name == format!("{stem}Tests.java"))
            })
            .cloned(),
        ProjectKind::Other => None,
    }
}

fn ci_shards(root: &Path) -> u64 {
    std::fs::read(root.join("kaizen.config.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|config| config.pointer("/ci/shards").and_then(Value::as_u64))
        .unwrap_or(1)
}

pub(crate) fn detect_facts(root: &Path, nivel: crate::spec::Nivel) -> super::gen::Facts {
    let files = list_files(root);
    let detection = detect_files(&files);
    let modules: Vec<super::gen::ModuleFact> = crate::check::modules_of(&detection, &files)
        .iter()
        .map(|m| super::gen::ModuleFact {
            path: m.clone(),
            tests: find_tests(detection.kind, m, &files),
            is_dir: root.join(m).is_dir(),
        })
        .collect();
    let (branches, commit_types) = git_facts(root);
    super::gen::Facts {
        kind: detection.kind,
        test_cmd: crate::gen::test_cmd(detection.kind),
        nivel: Some(nivel),
        gates: detect_gates(root, &files),
        ci_shards: ci_shards(root),
        modules,
        branches,
        commit_types,
        project_name: project_name(root, &files),
        #[cfg(test)]
        ui: has_ui(root, &files),
        design_docs: design_docs(&files),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn files(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }

    #[test]
    fn module_facts_mark_directories() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(r, "src/login.rs", "");
        write(r, "src/export/mod.rs", "");
        let f = detect_facts(r, crate::spec::Nivel::Padrao);
        let dir = f.modules.iter().find(|m| m.path == "src/export").unwrap();
        assert!(dir.is_dir);
        let file = f.modules.iter().find(|m| m.path == "src/login.rs").unwrap();
        assert!(!file.is_dir);
    }

    #[test]
    fn gates_come_from_the_config_when_present() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(
            r,
            "kaizen.config.json",
            "{\"gate\": {\"full\": [\"cargo fmt --check\", \"cargo test\"], \"diff\": [\"cargo test -p x\"]}}",
        );
        let g = detect_gates(r, &files(&["Cargo.toml", "kaizen.config.json"]));
        assert_eq!(g, ["cargo fmt --check", "cargo test", "cargo test -p x"]);
    }

    #[test]
    fn gates_fall_back_to_conventions_per_kind() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
        assert_eq!(detect_gates(r, &files(&["Cargo.toml"])), ["cargo test"]);
        write(r, "package.json", "{\"scripts\": {\"test\": \"vitest\"}}");
        assert_eq!(detect_gates(r, &files(&["package.json"])), ["npm test"]);
        assert!(!detect_gates(r, &files(&["package.json"])).is_empty());
        let t2 = tempfile::tempdir().unwrap();
        write(t2.path(), "package.json", "{\"name\": \"x\"}");
        assert!(detect_gates(t2.path(), &files(&["package.json"])).is_empty());
        assert_eq!(
            detect_gates(t2.path(), &files(&["pyproject.toml"])),
            ["python -m pytest"]
        );
        assert_eq!(detect_gates(t2.path(), &files(&["pom.xml"])), ["mvn test"]);
        assert!(detect_gates(t2.path(), &files(&["README.md"])).is_empty());
    }

    #[test]
    fn project_names_are_read_from_markers() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(
            r,
            "Cargo.toml",
            "[package]\nname = \"crate-x\"\nversion = \"0.1.0\"\n",
        );
        assert_eq!(
            project_name(r, &files(&["Cargo.toml"])).as_deref(),
            Some("crate-x")
        );
        write(r, "package.json", "{\"name\": \"pkg-y\"}");
        assert_eq!(
            project_name(r, &files(&["package.json"])).as_deref(),
            Some("pkg-y")
        );
        write(
            r,
            "pom.xml",
            "<project><artifactId>art-z</artifactId></project>",
        );
        assert_eq!(
            project_name(r, &files(&["pom.xml"])).as_deref(),
            Some("art-z")
        );
        assert_eq!(project_name(r, &files(&["README.md"])), None);
    }

    #[test]
    fn test_files_are_found_by_convention() {
        let f = files(&[
            "src/login.rs",
            "tests/login.rs",
            "src/export/mod.rs",
            "lib/sync.ts",
            "lib/sync.test.ts",
            "pkg/mod.py",
            "tests/test_mod.py",
            "src/main/java/A.java",
            "src/test/java/ATest.java",
        ]);
        assert_eq!(
            find_tests(ProjectKind::Rust, "src/login.rs", &f).as_deref(),
            Some("tests/login.rs")
        );
        assert_eq!(find_tests(ProjectKind::Rust, "src/ghost", &f), None);
        assert_eq!(
            find_tests(ProjectKind::Node, "lib/sync.ts", &f).as_deref(),
            Some("lib/sync.test.ts")
        );
        assert_eq!(
            find_tests(ProjectKind::Python, "pkg/mod.py", &f).as_deref(),
            Some("tests/test_mod.py")
        );
        assert_eq!(
            find_tests(ProjectKind::Java, "src/main/java/A.java", &f).as_deref(),
            Some("src/test/java/ATest.java")
        );
        assert_eq!(find_tests(ProjectKind::Other, "x", &f), None);
    }

    #[test]
    fn ui_fact_is_true_for_frontend_frameworks() {
        for dep in [
            "react",
            "vue",
            "svelte",
            "@angular/core",
            "next",
            "nuxt",
            "gatsby",
        ] {
            let t = tempfile::tempdir().unwrap();
            write(
                t.path(),
                "package.json",
                &format!("{{\"dependencies\": {{\"{dep}\": \"1.0.0\"}}}}"),
            );
            assert!(
                detect_facts(t.path(), crate::spec::Nivel::Padrao).ui,
                "{dep}"
            );
        }
    }

    #[test]
    fn ui_fact_reads_every_dependency_section() {
        for section in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            let t = tempfile::tempdir().unwrap();
            write(
                t.path(),
                "package.json",
                &format!("{{\"{section}\": {{\"react\": \"1.0.0\"}}}}"),
            );
            assert!(
                detect_facts(t.path(), crate::spec::Nivel::Padrao).ui,
                "{section}"
            );
        }
    }

    #[test]
    fn ui_fact_is_false_without_frontend_deps() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "package.json",
            "{\"dependencies\": {\"lodash\": \"4.0.0\"}, \"devDependencies\": {\"jest\": \"29.0.0\"}}",
        );
        assert!(!detect_facts(t.path(), crate::spec::Nivel::Padrao).ui);
    }

    #[test]
    fn ui_fact_is_false_without_package_json() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "Cargo.toml", "[package]\nname = \"x\"\n");
        assert!(!detect_facts(t.path(), crate::spec::Nivel::Padrao).ui);
    }

    #[test]
    fn design_docs_list_existing_design_markdown() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "docs/ux-ui-design.md", "x");
        write(r, "docs/DESIGN_SYSTEM.md", "x");
        write(r, "docs/DESIGN.md", "x");
        write(r, "README.md", "x");
        let f = detect_facts(r, crate::spec::Nivel::Padrao);
        assert!(f.design_docs.contains(&"docs/ux-ui-design.md".to_string()));
        assert!(f.design_docs.contains(&"docs/DESIGN_SYSTEM.md".to_string()));
        assert!(!f.design_docs.iter().any(|d| d == "docs/DESIGN.md"));
        assert!(!f.design_docs.iter().any(|d| d == "README.md"));
        let empty = tempfile::tempdir().unwrap();
        write(empty.path(), "README.md", "x");
        assert!(detect_facts(empty.path(), crate::spec::Nivel::Padrao)
            .design_docs
            .is_empty());
    }

    #[test]
    fn git_facts_are_empty_without_git() {
        let t = tempfile::tempdir().unwrap();
        let (branches, types) = git_facts(t.path());
        assert!(branches.is_empty());
        assert!(types.is_empty());
    }

    #[test]
    fn git_facts_read_branches_and_commit_types() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        let git = |args: &[&str]| {
            kf_test::git_command_in(r)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(git(&["init", "-q", "-b", "main"]));
        write(r, "a.txt", "1");
        assert!(git(&["add", "."]));
        assert!(git(&["commit", "-qm", "feat: first"]));
        assert!(git(&["checkout", "-qb", "docs/x"]));
        write(r, "b.txt", "2");
        assert!(git(&["add", "."]));
        assert!(git(&["commit", "-qm", "chore: second"]));
        let (branches, types) = git_facts(r);
        assert_eq!(branches, ["docs/x", "main"]);
        assert_eq!(types, ["chore", "feat"]);
    }
}
