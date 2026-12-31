#![cfg(test)]
use std::path::PathBuf;

fn inherits(manifest: &str) -> bool {
    let mut in_lints = false;
    manifest.lines().any(|line| {
        let line = line.trim();
        if line.starts_with('[') {
            in_lints = line == "[lints]";
        }
        in_lints && line.replace(' ', "") == "workspace=true"
    })
}

fn members(workspace: &str) -> Vec<String> {
    let list = workspace
        .split_once("members = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list)
        .expect("members list");
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

#[test]
fn every_crate_inherits_the_workspace_lints() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let workspace = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace manifest");
    let names = members(&workspace);
    assert!(
        names.len() > 1,
        "no members read from the workspace manifest"
    );
    let missing: Vec<String> = names
        .into_iter()
        .filter(|name| {
            let manifest = std::fs::read_to_string(root.join(name).join("Cargo.toml"))
                .expect("member manifest");
            !inherits(&manifest)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "add `[lints] workspace = true` to {missing:?}"
    );
}

#[test]
fn a_manifest_without_inheritance_is_rejected() {
    assert!(inherits(
        "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n"
    ));
    assert!(!inherits("[package]\nversion.workspace = true\n"));
    assert!(!inherits(
        "[lints.rust]\nunsafe_code = \"deny\"\n\n[dependencies]\nworkspace = true\n"
    ));
}
