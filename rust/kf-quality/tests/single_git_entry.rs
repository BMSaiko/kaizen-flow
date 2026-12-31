use std::path::PathBuf;

const SHARED: [&str; 2] = ["rust/kf-git/src/", "rust/kf-test/src/"];

fn line_of(source: &str, offset: usize) -> usize {
    source[..offset].matches('\n').count() + 1
}

fn starts_git(rest: &str) -> bool {
    rest.trim_start()
        .strip_prefix("\"git\"")
        .map(|after| after.trim_start().trim_start_matches(',').trim_start())
        .is_some_and(|after| after.starts_with(')'))
}

fn violations(path: &str, source: &str) -> Vec<String> {
    let constructor = ["Command", "::new("].concat();
    let definition = ["fn ", "git("].concat();
    let spawned = source
        .match_indices(&constructor)
        .filter(|(at, found)| starts_git(&source[at + found.len()..]))
        .map(|(at, _)| {
            format!(
                "{path}:{}: starts git directly; use kf_git::command_in (tests: kf_test::git)",
                line_of(source, at)
            )
        });
    let defined = source.match_indices(&definition).map(|(at, _)| {
        format!(
            "{path}:{}: defines its own git helper; use kf-git (tests: kf-test)",
            line_of(source, at)
        )
    });
    spawned.chain(defined).collect()
}

#[test]
fn only_the_shared_crates_start_git() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = kf_test::git(
        &root,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "rust/*.rs",
        ],
    );
    let found: Vec<String> = listed
        .lines()
        .filter(|path| !SHARED.iter().any(|shared| path.starts_with(shared)))
        .filter_map(|path| {
            std::fs::read_to_string(root.join(path))
                .ok()
                .map(|source| violations(path, &source))
        })
        .flatten()
        .collect();
    assert!(listed.lines().count() > 100, "the scan saw too few files");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_check_rejects_every_way_of_adding_a_copy() {
    let constructor = ["Command", "::new("].concat();
    let split = format!("let a = 1;\n{constructor}\n    \"git\",\n)");
    let qualified = format!("std::process::{constructor}\"git\")");
    let helper = ["pub fn ", "git(dir: &Path) {}"].concat();
    assert_eq!(violations("a.rs", &split).len(), 1);
    assert!(violations("a.rs", &split)[0].starts_with("a.rs:2:"));
    assert_eq!(violations("a.rs", &qualified).len(), 1);
    assert_eq!(violations("a.rs", &helper).len(), 1);
}

#[test]
fn the_check_accepts_shared_and_unrelated_commands() {
    let constructor = ["Command", "::new("].concat();
    let good = format!(
        "kf_git::command_in(dir);\n{constructor}\"gh\");\n{constructor}\"git-lfs\");\nfn git_bytes() {{}}"
    );
    assert_eq!(violations("a.rs", &good), Vec::<String>::new());
}
