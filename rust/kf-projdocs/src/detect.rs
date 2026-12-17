use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Rust,
    Node,
    Python,
    Java,
    Other,
}

impl ProjectKind {
    const RANKED: [ProjectKind; 4] = [
        ProjectKind::Rust,
        ProjectKind::Java,
        ProjectKind::Python,
        ProjectKind::Node,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ProjectKind::Rust => "rust",
            ProjectKind::Node => "node",
            ProjectKind::Python => "python",
            ProjectKind::Java => "java",
            ProjectKind::Other => "other",
        }
    }

    fn markers(self) -> &'static [&'static str] {
        match self {
            ProjectKind::Rust => &["Cargo.toml"],
            ProjectKind::Node => &["package.json"],
            ProjectKind::Python => &["pyproject.toml", "setup.py", "requirements.txt"],
            ProjectKind::Java => &["pom.xml", "build.gradle", "build.gradle.kts"],
            ProjectKind::Other => &[],
        }
    }

    pub fn source_extensions(self) -> &'static [&'static str] {
        self.extensions()
    }

    fn extensions(self) -> &'static [&'static str] {
        match self {
            ProjectKind::Rust => &["rs"],
            ProjectKind::Node => &["js", "jsx", "ts", "tsx", "mjs", "cjs"],
            ProjectKind::Python => &["py"],
            ProjectKind::Java => &["java", "kt"],
            ProjectKind::Other => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Detection {
    pub kind: ProjectKind,
    pub code_roots: Vec<String>,
}

const SKIP_DIRS: [&str; 7] = [
    "node_modules",
    "target",
    ".git",
    ".venv",
    "venv",
    "dist",
    "build",
];
const MAX_DEPTH: usize = 4;

fn walk(base: &Path, rel: &Path, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(base.join(rel)) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let path = rel.join(&name);
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            if depth < MAX_DEPTH && !SKIP_DIRS.contains(&name.as_str()) {
                walk(base, &path, depth + 1, out);
            }
        } else if t.is_file() {
            out.push(path.to_string_lossy().to_string());
        }
    }
}

pub fn list_files(root: &Path) -> Vec<String> {
    if root.join(".git").exists() {
        if let Ok(o) = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["ls-files", "-z"])
            .output()
        {
            if o.status.success() {
                return String::from_utf8_lossy(&o.stdout)
                    .split('\0')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
        }
    }
    let mut out = Vec::new();
    walk(root, Path::new(""), 0, &mut out);
    out
}

fn dir_of(file: &str) -> String {
    match file.rfind('/') {
        Some(i) => file[..i].to_string(),
        None => ".".to_string(),
    }
}

fn file_name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

fn extension(file: &str) -> &str {
    file_name(file).rsplit_once('.').map_or("", |(_, e)| e)
}

fn is_inside(dir: &str, parent: &str) -> bool {
    parent == "." || dir == parent || dir.starts_with(&format!("{parent}/"))
}

pub fn detect_files(files: &[String]) -> Detection {
    let mut best: Option<(usize, ProjectKind, Vec<String>)> = None;
    for kind in ProjectKind::RANKED {
        let dirs: BTreeSet<String> = files
            .iter()
            .filter(|f| kind.markers().contains(&file_name(f)))
            .map(|f| dir_of(f))
            .collect();
        if dirs.is_empty() {
            continue;
        }
        let sources = files
            .iter()
            .filter(|f| kind.extensions().contains(&extension(f)))
            .count();
        if best.as_ref().is_none_or(|(n, _, _)| sources > *n) {
            best = Some((sources, kind, dirs.into_iter().collect()));
        }
    }
    match best {
        None => Detection {
            kind: ProjectKind::Other,
            code_roots: Vec::new(),
        },
        Some((_, kind, dirs)) => {
            let mut roots: Vec<String> = Vec::new();
            for d in dirs {
                if roots.iter().any(|r| is_inside(&d, r)) {
                    continue;
                }
                roots.retain(|r| !is_inside(r, &d));
                roots.push(d);
            }
            roots.sort();
            Detection {
                kind,
                code_roots: roots,
            }
        }
    }
}

pub fn detect(root: &Path) -> Detection {
    detect_files(&list_files(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn files(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn five_fixtures_detect_their_kind() {
        for (name, kind, roots) in [
            ("rust", ProjectKind::Rust, vec!["."]),
            ("node", ProjectKind::Node, vec!["."]),
            ("python", ProjectKind::Python, vec!["."]),
            ("java", ProjectKind::Java, vec!["."]),
            ("other", ProjectKind::Other, vec![]),
        ] {
            let d = detect(&fixture(name));
            assert_eq!(d.kind, kind, "{name}");
            assert_eq!(d.code_roots, roots, "{name}");
        }
    }

    #[test]
    fn monorepo_picks_the_kind_with_most_sources() {
        let f = files(&[
            "package.json",
            "web/app.ts",
            "rust/Cargo.toml",
            "rust/a/src/lib.rs",
            "rust/a/src/b.rs",
            "rust/a/src/c.rs",
        ]);
        let d = detect_files(&f);
        assert_eq!(d.kind, ProjectKind::Rust);
        assert_eq!(d.code_roots, ["rust"]);
    }

    #[test]
    fn nested_markers_collapse_to_the_outer_root() {
        let f = files(&["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml", "src/lib.rs"]);
        assert_eq!(detect_files(&f).code_roots, ["."]);
    }

    #[test]
    fn workspace_members_stay_separate() {
        let f = files(&["x/Cargo.toml", "y/Cargo.toml", "x/s.rs"]);
        assert_eq!(detect_files(&f).code_roots, ["x", "y"]);
    }

    #[test]
    fn tie_goes_to_the_ranked_order() {
        let f = files(&["Cargo.toml", "package.json"]);
        assert_eq!(detect_files(&f).kind, ProjectKind::Rust);
    }

    #[test]
    fn no_markers_is_other() {
        let d = detect_files(&files(&["README.md", "notes.txt"]));
        assert_eq!(d.kind, ProjectKind::Other);
        assert!(d.code_roots.is_empty());
    }

    #[test]
    fn missing_dir_is_other() {
        assert_eq!(
            detect(Path::new("/nonexistent-kf-projdocs")).kind,
            ProjectKind::Other
        );
    }

    #[test]
    fn git_repo_uses_ls_files() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let git = |a: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(p)
                .args(a)
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(git(&["init", "-q"]));
        std::fs::write(p.join("package.json"), "{}").unwrap();
        std::fs::create_dir(p.join("node_modules")).unwrap();
        std::fs::write(p.join("node_modules/Cargo.toml"), "").unwrap();
        assert!(git(&["add", "package.json"]));
        let d = detect(p);
        assert_eq!(
            (d.kind, d.code_roots),
            (ProjectKind::Node, vec![".".to_string()])
        );
    }
}
