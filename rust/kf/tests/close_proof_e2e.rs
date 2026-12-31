#![cfg(test)]
use std::path::Path;
use std::process::Command;

fn kf(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("KF_SP_ROOT", dir.join("central"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn recorded_table_unblocks_the_close_check() {
    let dir = kf_test::scratch(&format!("kf-close-proof-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let doing = dir.join("central/demo/Doing");
    std::fs::create_dir_all(&doing).unwrap();
    std::fs::write(
        doing.join("a.md"),
        "---\nstatus: Doing\nslug: a\nproject: demo\ndate: 2026-12-28\nsem_e2e: fixture\ngates:\n  - cmd: true\n---\n# a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("table.md"),
        "| Action | Expected | Result |\n|---|---|---|\n| run | works | OK |\n\nDogfood: usable.\n",
    )
    .unwrap();
    let check = ["sp-fechar", "a", "--check"];
    let (rc, before) = kf(&dir, &check);
    assert_eq!(rc, 1, "{before}");
    assert!(
        before.contains("kf sp-prova a-verify --arquivo"),
        "{before}"
    );
    let (rc, recorded) = kf(&dir, &["sp-prova", "a-verify", "--arquivo", "table.md"]);
    assert_eq!(rc, 0, "{recorded}");
    let (_, after) = kf(&dir, &check);
    assert!(!after.contains("tabela de verify"), "{after}");
}
