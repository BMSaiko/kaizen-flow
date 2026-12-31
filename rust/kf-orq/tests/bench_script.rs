#![cfg(test)]
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAKE_HYPERFINE: &str = r#"#!/usr/bin/env bash
set -euo pipefail
out=""
cmds=()
while [ $# -gt 0 ]; do
  case "$1" in
    -N) shift ;;
    --warmup|--runs) shift 2 ;;
    --export-json) out="$2"; shift 2 ;;
    *) cmds+=("$1"); shift ;;
  esac
done
printf '%s\n' "${cmds[@]}" > "$FAKE_RAN"
for i in "${!cmds[@]}"; do
  jq -n --arg c "${cmds[$i]}" --argjson v "$FAKE_SECONDS" \
    '{command: $c, summary: {time_wall_clock: {median: $v, min: $v}}}'
done | jq -s '{results: .}' > "$out"
"#;

fn core_scripts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts")
}

fn setup(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-bench-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let fake = dir.join("bin/hyperfine");
    std::fs::write(&fake, FAKE_HYPERFINE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn bench(dir: &Path, mode: &str, seconds: &str) -> Output {
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    Command::new("bash")
        .arg(core_scripts().join("kf-bench.sh"))
        .arg(mode)
        .env("PATH", path)
        .env("KF_BIN", "/opt/build/kf")
        .env("KF_BENCH_BASELINE", dir.join("baseline.json"))
        .env("FAKE_SECONDS", seconds)
        .env("FAKE_RAN", dir.join("ran.txt"))
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn save_records_portable_names_and_runs_the_given_binary() {
    let d = setup("save");
    let o = bench(&d, "save", "0.002");
    assert!(o.status.success(), "{}", text(&o));
    let saved = std::fs::read_to_string(d.join("baseline.json")).unwrap();
    assert!(!saved.contains("/opt/build"), "{saved}");
    for name in ["\"kf version\"", "\"kf help\"", "\"kf sp-list\""] {
        assert!(saved.contains(name), "{name}: {saved}");
    }
    let ran = std::fs::read_to_string(d.join("ran.txt")).unwrap();
    assert!(ran.contains("/opt/build/kf version"), "{ran}");
}

#[test]
fn check_compares_kf_commands_with_an_absolute_binary() {
    let d = setup("check");
    assert!(bench(&d, "save", "0.002").status.success());
    let same = bench(&d, "check", "0.002");
    assert!(same.status.success(), "{}", text(&same));
    assert!(text(&same).contains("kf sp-list\t"), "{}", text(&same));
    let slow = bench(&d, "check", "0.004");
    assert_eq!(slow.status.code(), Some(1), "{}", text(&slow));
    assert!(text(&slow).contains("FAIL"), "{}", text(&slow));
}

#[test]
fn check_fails_when_a_command_has_no_baseline() {
    let d = setup("missing");
    std::fs::write(
        d.join("baseline.json"),
        r#"[{"command": "/bin/true", "median_ms": 2, "min_ms": 2}, {"command": "/old/kf help", "median_ms": 2, "min_ms": 2}]"#,
    )
    .unwrap();
    let o = bench(&d, "check", "0.002");
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("kf help: no baseline"), "{}", text(&o));
}

#[test]
fn published_baseline_has_no_machine_path() {
    let saved = std::fs::read_to_string(core_scripts().join("kf-bench-baseline.json")).unwrap();
    assert!(!saved.contains("/home/"), "{saved}");
    assert!(saved.contains("\"kf sp-list\""), "{saved}");
}
