#![cfg(test)]
#![cfg(unix)]
use std::path::Path;
use std::process::Command;

const WORKFLOW: &str = include_str!("../../../.github/workflows/bug-rules.yml");
const MANIFEST: &str =
    "[package]\nname = \"a\"\n\n[dependencies]\n\n[lints.clippy]\nunwrap_used = \"deny\"\n";

fn script() -> String {
    let step = WORKFLOW.split("- name: protected files").nth(1).unwrap();
    let body = step.split("run: |\n").nth(1).unwrap();
    body.lines()
        .map(|l| l.strip_prefix("          ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn write(repo: &Path, file: &str, text: &str) {
    let path = repo.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn verdict(name: &str, change: impl Fn(&Path), message: &str) -> i32 {
    let dir = kf_test::scratch(name);
    kf_test::git(&dir, &["init", "-q", "-b", "main"]);
    write(&dir, ".kaizen/rules/a.yml", "id: a\n");
    write(
        &dir,
        ".kaizen/protegidos.txt",
        "# list\n.kaizen/rules/*\n.kaizen/protegidos.txt\n",
    );
    write(&dir, "Cargo.toml", MANIFEST);
    kf_test::git(&dir, &["add", "-A"]);
    kf_test::git(&dir, &["commit", "-qm", "base"]);
    change(&dir);
    kf_test::git(&dir, &["add", "-A"]);
    kf_test::git(&dir, &["commit", "-qm", message]);
    Command::new("bash")
        .arg("-c")
        .arg(script())
        .current_dir(&dir)
        .env("BASE", "HEAD~1")
        .env("HEAD", "HEAD")
        .status()
        .unwrap()
        .code()
        .unwrap()
}

#[test]
fn rule_and_list_changes_need_the_trailer() {
    let edit = |d: &Path| write(d, ".kaizen/rules/a.yml", "id: b\n");
    let delete = |d: &Path| std::fs::remove_file(d.join(".kaizen/rules/a.yml")).unwrap();
    let rename = |d: &Path| {
        std::fs::rename(d.join(".kaizen/rules/a.yml"), d.join("a.yml")).unwrap();
    };
    let unlist = |d: &Path| write(d, ".kaizen/protegidos.txt", "");
    assert_eq!(verdict("wf-edit", edit, "x"), 1);
    assert_eq!(verdict("wf-delete", delete, "x"), 1);
    assert_eq!(verdict("wf-rename", rename, "x"), 1);
    assert_eq!(verdict("wf-unlist", unlist, "x"), 1);
    assert_eq!(verdict("wf-trailer", edit, "x\n\nProtected-Files: ok"), 0);
}

#[test]
fn only_lint_tables_of_a_manifest_are_protected() {
    let dependency = |d: &Path| {
        let text = MANIFEST.replace("[dependencies]\n", "[dependencies]\nserde = \"1\"\n");
        write(d, "Cargo.toml", &text);
    };
    let lints = |d: &Path| write(d, "Cargo.toml", &MANIFEST.replace("deny", "allow"));
    let added = |d: &Path| write(d, "other.txt", "x\n");
    assert_eq!(verdict("wf-dependency", dependency, "x"), 0);
    assert_eq!(verdict("wf-lints", lints, "x"), 1);
    assert_eq!(verdict("wf-added", added, "x"), 0);
}
