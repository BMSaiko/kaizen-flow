#![cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("kf-metrics-central-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn done_sp(home: &Path) -> PathBuf {
    let dir = home.join(".local/share/kaizen-flow/sps/demo/Done");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("central-one.md");
    fs::write(
        &path,
        "---\nslug: central-one\nproject: demo\nstatus: Done\ncreated: 2026-01-01T00:00:00Z\nupdated: 2026-01-01T01:00:00Z\ngates_tentativas: 1\n---\n",
    )
    .unwrap();
    path
}

fn record(home: &Path, sp: &Path) {
    let status = Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("sp-metricas")
        .arg(sp)
        .current_dir(home)
        .env("HOME", home)
        .env_remove("KF_SP_ROOT")
        .env_remove("KF_ROOT")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn central_sp_without_reports_folder_is_recorded_next_to_the_sp_store() {
    let home = scratch("fallback");
    let sp = done_sp(&home);
    record(&home, &sp);
    let table = home.join(".local/share/kaizen-flow/reports/sp-metricas.md");
    let text = fs::read_to_string(table).unwrap();
    assert!(text.contains("| central-one |"), "{text}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn configured_reports_root_receives_central_sp_metrics() {
    let home = scratch("configured");
    let sp = done_sp(&home);
    let vault = home.join("vault");
    fs::create_dir_all(vault.join("knowledge/infra/reports")).unwrap();
    fs::write(
        home.join(".local/share/kaizen-flow/kaizen.config.json"),
        format!("{{\"reportsRoot\": {:?}}}", vault.to_str().unwrap()),
    )
    .unwrap();
    record(&home, &sp);
    let text = fs::read_to_string(vault.join("knowledge/infra/reports/sp-metricas.md")).unwrap();
    assert!(text.contains("| central-one |"), "{text}");
    fs::remove_dir_all(home).unwrap();
}
