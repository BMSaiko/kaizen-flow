#![cfg(test)]
use std::fs;
use std::process::Command;

#[test]
fn a_proof_of_a_central_story_is_written_next_to_it() {
    let central = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    kf_test::git(repo.path(), &["init", "-q"]);
    let doing = central.path().join("proj/Doing");
    fs::create_dir_all(&doing).unwrap();
    for slug in ["story", "story-long"] {
        fs::write(
            doing.join(format!("{slug}.md")),
            format!(
                "---\nstatus: Doing\nslug: {slug}\nproject: proj\npriority: P2\n---\n# {slug}\n"
            ),
        )
        .unwrap();
    }
    let source = central.path().join("source.txt");
    fs::write(&source, "proof").unwrap();
    for name in ["story-shot", "story-long-shot", "story-verify"] {
        let out = Command::new(env!("CARGO_BIN_EXE_kf"))
            .env("KF_SP_ROOT", central.path())
            .env(
                "KF_ERRLOG",
                concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
            )
            .current_dir(repo.path())
            .args(["sp-prova", name, "--arquivo"])
            .arg(&source)
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}");
        let written = central.path().join(format!("proj/proofs/{name}.md"));
        assert!(written.is_file(), "{name}");
    }
    assert!(!repo.path().join("knowledge").exists());
}
