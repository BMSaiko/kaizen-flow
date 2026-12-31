#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const JOURNAL: &str = r#"{"ts":"2026-12-02T10:00:00.000+00:00","fase":"da","passo":"a","evento":"inicio"}
{"ts":"2026-12-02T11:00:00.000+00:00","fase":"da","passo":"a","evento":"fim"}
"#;

const TRANSCRIPT: &str = r#"{"type":"user","timestamp":"2026-12-02T10:00:00Z","message":{"content":"run alpha-2026-12-02 please"}}
{"type":"assistant","timestamp":"2026-12-02T10:01:00Z","requestId":"r1","message":{"id":"m1","model":"claude-opus-5-6","usage":{"input_tokens":1000000,"output_tokens":0},"content":[]}}
{"type":"user","timestamp":"2026-12-02T10:02:00Z","message":{"content":[{"type":"tool_result","content":"listing beta-2026-12-02"}]}}
{"type":"assistant","timestamp":"2026-12-02T10:03:00Z","requestId":"r2","message":{"id":"m2","model":"claude-opus-5-6","usage":{"input_tokens":1000000,"output_tokens":0},"content":[]}}
"#;

fn setup(name: &str) -> PathBuf {
    let root = kf_test::scratch(&format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in [
        "knowledge/infra/reports",
        "state",
        "projects/p",
        "sps/kf/Done",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("projects/p/s1.jsonl"), TRANSCRIPT).unwrap();
    std::fs::write(root.join("state/alpha-2026-12-02.journal.jsonl"), JOURNAL).unwrap();
    for slug in ["alpha-2026-12-02", "beta-2026-12-02"] {
        std::fs::write(
            root.join(format!("sps/kf/Done/{slug}.md")),
            format!("---\nstatus: Done\nslug: {slug}\nproject: kf\ncreated: 2026-12-02T10:00:00Z\nupdated: 2026-12-02T12:00:00Z\n---\n# SP\n"),
        )
        .unwrap();
    }
    root
}

fn invoke(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(root)
        .env("KF_STATE_DIR", root.join("state"))
        .env("KF_SP_ROOT", root.join("sps"))
        .env("KF_CLAUDE_PROJECTS", root.join("projects"))
        .env("KF_ERRLOG", root.join("errlog.jsonl"))
        .output()
        .unwrap()
}

fn kf(root: &Path, args: &[&str]) -> String {
    let out = invoke(root, args);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn table(root: &Path) -> String {
    std::fs::read_to_string(root.join("knowledge/infra/reports/sp-metricas.md")).unwrap()
}

#[test]
fn cost_follows_the_referenced_sp_and_ignores_tool_results() {
    let root = setup("kf-metrics-cost");
    let sp = root.join("sps/kf/Done/alpha-2026-12-02.md");
    kf(&root, &["sp-metricas", sp.to_str().unwrap()]);
    let row = table(&root).lines().last().unwrap().to_string();
    let cost: f64 = row.split('|').nth(5).unwrap().trim().parse().unwrap();
    assert!(cost > 0.0, "{row}");
    assert!(row.contains("da 1.0h"), "{row}");
}

#[test]
fn reprocess_rewrites_old_rows_once_and_keeps_hours() {
    let root = setup("kf-metrics-reprocess");
    std::fs::write(
        root.join("knowledge/infra/reports/sp-metricas.md"),
        "# Métricas por SP\n\n| data | projeto | slug | horas | custo USD | reflects | gates à 1ª |\n|---|---|---|---|---|---|---|\n| 2026-11-01 | kf | old | 1.0 | 0.00 | 1 | sim |\n| 2026-12-02 | kf | alpha-2026-12-02 | 9.9 | 0.00 | 3 | n/d |\n| 2026-12-02 | kf | renamed-2026-12-02 | 1.0 | 0.00 | 0 | n/d |\n",
    )
    .unwrap();
    kf(&root, &["sp-metricas", "--reprocessar", "2026-12-01"]);
    let first = table(&root);
    assert!(
        first.contains("| 2026-11-01 | kf | old | 1.0 | 0.00 | 1 | sim |"),
        "{first}"
    );
    assert!(first.contains("| alpha-2026-12-02 | 9.9 |"), "{first}");
    assert!(first.contains("| 3 | n/d | da 1.0h |"), "{first}");
    assert!(
        first.contains("| renamed-2026-12-02 | 1.0 | n/d |"),
        "{first}"
    );
    assert!(first.contains("| beta-2026-12-02 | 2.0 | n/d |"), "{first}");
    assert_eq!(first.matches("alpha-2026-12-02").count(), 1);
    kf(&root, &["sp-metricas", "--reprocessar", "2026-12-01"]);
    assert_eq!(table(&root), first);
}

#[test]
fn timings_without_root_argument_read_the_central_journals() {
    let root = setup("kf-metrics-timings");
    let central = root.join("xdg/kaizen-flow/estado");
    std::fs::create_dir_all(&central).unwrap();
    std::fs::write(central.join("alpha.journal.jsonl"), JOURNAL).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("sp-tempos")
        .current_dir(&root)
        .env_remove("KF_STATE_DIR")
        .env("XDG_DATA_HOME", root.join("xdg"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout);
    assert!(out.starts_with("journals: 1 "), "{out}");
}

#[test]
fn every_gate_run_is_counted_until_the_first_green() {
    let root = setup("kf-metrics-gates");
    let sp = root.join("gated-2026-12-02.md");
    std::fs::write(
        &sp,
        "---\nslug: gated-2026-12-02\ngates:\n  - cmd: test -f ok\n    cache: false\n---\n# SP\n",
    )
    .unwrap();
    let read = || std::fs::read_to_string(&sp).unwrap();
    invoke(&root, &["sp-gates", sp.to_str().unwrap()]);
    assert!(read().contains("gates_tentativas: 1\n"), "{}", read());
    std::fs::write(root.join("ok"), "").unwrap();
    invoke(&root, &["sp-gates", sp.to_str().unwrap()]);
    invoke(&root, &["sp-gates", sp.to_str().unwrap()]);
    assert!(read().contains("gates_tentativas: 2\n"), "{}", read());
}
