#![cfg(test)]
use std::path::Path;
use std::process::Command;

fn run(home: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(home)
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("KF_SP_ROOT", home.join("central"))
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_ENV")
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("KF_HANDOFF_DIR")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn handoff_and_sp_handoff_fail_the_same_way_on_missing_input() {
    let home = kf_test::scratch(&format!("kf-handoff-exits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    for (args, message) in [
        (
            vec!["handoff", "--write", "--auto"],
            "--auto só com --launch",
        ),
        (vec!["handoff", "--write"], "--write exige --file"),
        (vec!["handoff", "--verify", "missing.md"], "missing.md"),
        (vec!["handoff", "--claim", "missing.md"], "missing.md"),
        (
            vec!["sp-handoff", "--write", "missing.md", "--auto"],
            "--auto só com --launch",
        ),
        (
            vec!["sp-handoff", "--write", "missing.md"],
            "--write exige --file",
        ),
        (
            vec!["sp-handoff", "--write", "missing.md", "--file", "none.md"],
            "",
        ),
    ] {
        let (rc, _, err) = run(&home, &args);
        assert_ne!(rc, 0, "{args:?}: {err}");
        assert!(err.contains(message), "{args:?}: {err}");
    }
    let (rc, out, _) = run(&home, &["handoff", "--stats"]);
    assert_eq!(rc, 0);
    assert!(!out.is_empty());
    let (rc, out, _) = run(&home, &["sp-handoff", "--stats"]);
    assert_eq!(rc, 0);
    assert!(!out.is_empty());
    let (rc, out, _) = run(&home, &["sp-handoff", "--ack", "missing.md"]);
    assert_eq!((rc, out.as_str()), (0, "sem pedido pendente\n"));
}
