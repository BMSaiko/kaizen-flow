use std::process::Command;

fn run(root: &std::path::Path, date: &str) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env("KF_SP_ROOT", root.join("_sp_root"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args([
            "sp-new",
            "--project",
            "demo",
            "--slug",
            "x",
            "--priority",
            "P2",
            "--root",
        ])
        .arg(root)
        .args(["--date", date])
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn date_flag_sets_the_slug_date() {
    let root = std::env::temp_dir().join(format!("kf-spnew-date-{}", std::process::id()));
    std::fs::create_dir_all(root.join("demo")).unwrap();
    assert_eq!(run(&root, "2026-11-03").0, 0);
    assert!(root
        .join("_sp_root/demo/TODO/demo-x-2026-11-03.md")
        .is_file());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn invalid_date_is_rejected() {
    let root = std::env::temp_dir().join(format!("kf-spnew-baddate-{}", std::process::id()));
    std::fs::create_dir_all(root.join("demo")).unwrap();
    let (rc, err) = run(&root, "03-11-2026");
    assert_eq!(rc, 1);
    assert!(err.contains("--date inválido"));
    std::fs::remove_dir_all(&root).unwrap();
}
