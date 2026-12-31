#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::Command;

const OLD_TABLE: &str = "# Métricas por SP\n\n| data | projeto | slug | horas | custo USD | reflects | gates à 1ª |\n|---|---|---|---|---|---|---|\n| 2026-09-01 | atlas | old | 1.0 | 0.00 | 1 | sim |\n";

const JOURNAL: &str = r#"{"ts":"2026-11-18T10:00:00.000+00:00","fase":"da","passo":"a","evento":"inicio"}
{"ts":"2026-11-18T12:00:00.000+00:00","fase":"da","passo":"a","evento":"fim"}
{"ts":"2026-11-18T12:00:00.000+00:00","fase":"dp","passo":"b","evento":"inicio"}
{"ts":"2026-11-18T12:24:00.000+00:00","fase":"dp","passo":"b","evento":"fim"}
"#;

fn setup(name: &str, tries: &str, journal: bool) -> (PathBuf, PathBuf) {
    let root = kf_test::scratch(&format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("knowledge/infra/reports")).unwrap();
    std::fs::create_dir_all(root.join("state")).unwrap();
    std::fs::write(
        root.join("knowledge/infra/reports/sp-metricas.md"),
        OLD_TABLE,
    )
    .unwrap();
    let sp = root.join("sp-demo-2026-11-18.md");
    std::fs::write(
        &sp,
        format!("---\nslug: sp-demo\nproject: atlas\ncreated: 2026-11-18T10:00:00Z\nupdated: 2026-11-18T13:00:00Z\ngates_tentativas: {tries}\n---\n# SP\n"),
    )
    .unwrap();
    if journal {
        std::fs::write(root.join("state/sp-demo.journal.jsonl"), JOURNAL).unwrap();
    }
    (root, sp)
}

fn run(root: &Path, sp: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("sp-metricas")
        .arg(sp)
        .current_dir(root)
        .env("KF_STATE_DIR", root.join("state"))
        .env("KF_CLAUDE_PROJECTS", root.join("projects"))
        .env("KF_SP_ROOT", root.join("sps"))
        .env("KF_ERRLOG", root.join("errlog.jsonl"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(root.join("knowledge/infra/reports/sp-metricas.md")).unwrap()
}

#[test]
fn closed_sp_with_journal_gets_phase_hours_and_first_try_flag() {
    let (root, sp) = setup("kf-metrics-phases-yes", "1", true);
    let table = run(&root, &sp);
    let row = table.lines().last().unwrap();
    assert!(row.ends_with("| sim | da 2.0h · dp 0.4h |"), "{row}");
    assert!(table.starts_with(OLD_TABLE), "{table}");
}

#[test]
fn several_attempts_mean_not_first_try_and_missing_journal_is_nd() {
    let (root, sp) = setup("kf-metrics-phases-no", "3", false);
    let table = run(&root, &sp);
    let row = table.lines().last().unwrap();
    assert!(row.ends_with("| não | n/d |"), "{row}");
    assert!(table.starts_with(OLD_TABLE), "{table}");
}
