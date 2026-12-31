#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn get(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap()
}

fn git_isolated(root: &Path, args: &[&str]) {
    let ok = kf_test::git_command_in(root)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn init(root: &Path, extra: &[&str]) -> String {
    let mut args = vec![root.display().to_string()];
    args.extend(extra.iter().map(|a| a.to_string()));
    let (out, err, rc) = kf_install::init::run(&args);
    assert_eq!(rc, 0, "{err}");
    out
}

fn package(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
}

fn single(root: &Path) {
    git_isolated(root, &["init", "-q"]);
    put(root, "Cargo.toml", &format!("{}# keep me", package("demo")));
    put(root, "src/lib.rs", GOOD);
}

fn workspace(root: &Path) {
    git_isolated(root, &["init", "-q"]);
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    );
    for name in ["a", "b"] {
        put(root, &format!("crates/{name}/Cargo.toml"), &package(name));
        put(root, &format!("crates/{name}/src/lib.rs"), GOOD);
    }
}

const GOOD: &str = "pub fn double(x: u8) -> u8 {\n    x.saturating_mul(2)\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn parses() {\n        assert_eq!(\"2\".parse::<u8>().unwrap(), super::double(1));\n    }\n}\n";
const BAD: &str = "pub fn parse(x: &str) -> u8 {\n    x.parse().unwrap()\n}\n";

fn clippy(root: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO"))
        .args([
            "clippy",
            "--offline",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ])
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn new_project_gets_rules_and_gate_and_a_second_run_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    single(d.path());
    let out = init(d.path(), &[]);
    assert!(
        out.contains("lint: wrote Cargo.toml, clippy.toml, gate.full"),
        "{out}"
    );
    let manifest = get(d.path(), "Cargo.toml");
    assert!(manifest.starts_with(&format!("{}# keep me\n", package("demo"))));
    assert!(manifest.contains("[lints.clippy]\nunwrap_used = \"deny\""));
    assert!(get(d.path(), "kaizen.config.json").contains("cargo clippy --manifest-path Cargo.toml"));
    let config = get(d.path(), "kaizen.config.json");
    let out = init(d.path(), &[]);
    assert!(!out.contains("lint: wrote"), "{out}");
    assert_eq!(get(d.path(), "Cargo.toml"), manifest);
    assert_eq!(get(d.path(), "kaizen.config.json"), config);
}

#[test]
fn project_with_commits_only_gets_an_offer() {
    let d = tempfile::tempdir().unwrap();
    single(d.path());
    git_isolated(d.path(), &["add", "-A"]);
    git_isolated(d.path(), &["commit", "-qm", "base"]);
    let before = get(d.path(), "Cargo.toml");
    let out = init(d.path(), &[]);
    let offer = format!("`kf init {} --lints` would write", d.path().display());
    assert!(out.contains(&offer), "{out}");
    assert_eq!(get(d.path(), "Cargo.toml"), before);
    assert!(!d.path().join("clippy.toml").exists());
    assert!(!get(d.path(), "kaizen.config.json").contains("gate"));
    let out = init(d.path(), &["--lints"]);
    assert!(out.contains("lint: wrote"), "{out}");
    assert!(d.path().join("clippy.toml").exists());
}

#[test]
fn a_folder_without_git_counts_as_existing() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Cargo.toml", &package("demo"));
    let out = init(d.path(), &[]);
    assert!(out.contains("nothing changed"), "{out}");
    assert_eq!(get(d.path(), "Cargo.toml"), package("demo"));
}

#[test]
fn existing_lint_config_and_gate_are_never_edited() {
    let d = tempfile::tempdir().unwrap();
    single(d.path());
    let manifest = format!(
        "{}\n[lints.clippy]\nunwrap_used = \"warn\"\n",
        package("demo")
    );
    put(d.path(), "Cargo.toml", &manifest);
    put(d.path(), ".clippy.toml", "too-many-lines-threshold = 10\n");
    put(
        d.path(),
        "kaizen.config.json",
        "{\"gate\":{\"full\":[\"make\"]}}",
    );
    let out = init(d.path(), &["--lints"]);
    assert_eq!(get(d.path(), "Cargo.toml"), manifest);
    assert_eq!(
        get(d.path(), ".clippy.toml"),
        "too-many-lines-threshold = 10\n"
    );
    assert!(!d.path().join("clippy.toml").exists());
    assert!(
        get(d.path(), "kaizen.config.json").contains("[\"make\"]")
            || get(d.path(), "kaizen.config.json").contains("\"make\"")
    );
    for part in [
        "not on deny: unreachable_pub, unwrap_used",
        "missing: allow-unwrap-in-tests",
        "does not run clippy",
    ] {
        assert!(out.contains(part), "{part}: {out}");
    }
}

#[test]
fn broken_manifest_and_unresolved_member_are_left_alone() {
    for manifest in ["[package", "[workspace]\nmembers = [\"gone\"]\n"] {
        let d = tempfile::tempdir().unwrap();
        git_isolated(d.path(), &["init", "-q"]);
        put(d.path(), "Cargo.toml", manifest);
        let out = init(d.path(), &[]);
        assert!(out.contains("lint: nothing changed, "), "{out}");
        assert_eq!(get(d.path(), "Cargo.toml"), manifest);
        assert!(!d.path().join("clippy.toml").exists());
    }
}

#[test]
fn other_languages_use_a_known_linter_or_say_not_covered() {
    let d = tempfile::tempdir().unwrap();
    git_isolated(d.path(), &["init", "-q"]);
    put(
        d.path(),
        "package.json",
        "{\"scripts\":{\"lint\":\"eslint .\",\"test\":\"jest\"}}",
    );
    init(d.path(), &[]);
    assert!(get(d.path(), "kaizen.config.json").contains("npm run lint"));

    let d = tempfile::tempdir().unwrap();
    git_isolated(d.path(), &["init", "-q"]);
    put(d.path(), "go.mod", "module demo\n");
    let out = init(d.path(), &[]);
    assert!(out.contains("not covered"), "{out}");
    assert!(!get(d.path(), "kaizen.config.json").contains("gate"));
}

#[test]
fn doctor_fix_and_demo_install_write_no_lint_config() {
    let d = tempfile::tempdir().unwrap();
    single(d.path());
    let before = get(d.path(), "Cargo.toml");
    kf_install::doctor::run(&[d.path().display().to_string(), "--fix".into()]);
    kf_install::init::install(d.path(), None).unwrap();
    assert_eq!(get(d.path(), "Cargo.toml"), before);
    assert!(!d.path().join("clippy.toml").exists());
}

#[test]
fn real_clippy_accepts_the_good_crate_and_names_each_violation() {
    let d = tempfile::tempdir().unwrap();
    single(d.path());
    init(d.path(), &[]);
    let (ok, err) = clippy(d.path());
    assert!(ok, "{err}");
    let long = format!("pub fn long() {{\n{}}}\n", "    println!();\n".repeat(101));
    let cases = [
        (BAD.to_string(), "unwrap_used"),
        (BAD.replace("unwrap()", "expect(\"n\")"), "expect_used"),
        (
            "mod m {\n    pub fn f() {}\n}\npub fn g() {\n    m::f();\n}\n".to_string(),
            "unreachable_pub",
        ),
        (
            "#[allow(dead_code)]\nfn f() {}\n".to_string(),
            "allow_attributes_without_reason",
        ),
        (long, "too_many_lines"),
    ];
    for (code, lint) in cases {
        put(d.path(), "src/lib.rs", &code);
        let (ok, err) = clippy(d.path());
        assert!(!ok && err.replace('-', "_").contains(lint), "{lint}: {err}");
    }
}

#[test]
fn real_clippy_fails_on_a_violation_in_either_workspace_member() {
    let d = tempfile::tempdir().unwrap();
    workspace(d.path());
    init(d.path(), &[]);
    let (ok, err) = clippy(d.path());
    assert!(ok, "{err}");
    for name in ["a", "b"] {
        let file = format!("crates/{name}/src/lib.rs");
        put(d.path(), &file, BAD);
        let (ok, err) = clippy(d.path());
        assert!(!ok && err.contains("unwrap_used"), "{name}: {err}");
        put(d.path(), &file, GOOD);
    }
}

#[test]
fn offer_quotes_the_path_and_a_mistyped_flag_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("it's here");
    put(&repo, "Cargo.toml", &package("demo"));
    let out = init(&repo, &[]);
    let quoted = repo.display().to_string().replace('\'', "'\\''");
    assert!(
        out.contains(&format!("`kf init '{quoted}' --lints`")),
        "{out}"
    );
    let (_, err, rc) = kf_install::init::run(&["--lint".to_string()]);
    assert_eq!(rc, 1);
    assert!(err.contains("unknown argument: --lint"), "{err}");
}
