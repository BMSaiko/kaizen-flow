#![cfg(test)]
use std::path::Path;

fn sp_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn gate_com_viragula_sobrevive_ida_e_volta() {
    let d = kf_test::env_guard::CentralRoot::new("gate_comma");
    std::fs::create_dir_all(d.join("central/atlas/TODO")).unwrap();
    let (out, err, rc) = kf_sp::sp_new::run(&[
        "--project".into(),
        "atlas".into(),
        "--slug".into(),
        "abc".into(),
        "--priority".into(),
        "P2".into(),
        "--date".into(),
        "2026-12-17".into(),
        "--root".into(),
        d.join("central").display().to_string(),
        "--gate".into(),
        "cargo x -- a, b".into(),
    ]);
    assert_eq!(rc, 0, "stdout={out} stderr={err}");
    let text = sp_text(Path::new(out.trim()));
    let gates: Vec<String> = kf_sp::gates::parse_gates(&text)
        .into_iter()
        .map(|g| g.cmd)
        .collect();
    assert_eq!(gates, vec!["cargo x -- a, b".to_string()], "{text}");
}
