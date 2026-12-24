#[test]
fn sp_metricas_escreve_errlog_em_uso_e_falha() {
    let base = kf_test::scratch(&format!("kf-errlog-metricas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let log = base.join("errors.jsonl");
    std::env::set_var("KF_ERRLOG", &log);
    std::env::set_var("KF_CLAUDE_PROJECTS", base.join("projects"));
    std::env::set_var("KF_SP_ROOT", base.join("sps"));

    let (_out, _err, rc) = kf_sp::sp_metrics::run(&[]);
    assert_eq!(rc, 2);
    let texto = std::fs::read_to_string(&log).unwrap();
    assert!(texto.contains("sp-metricas"), "{texto}");
    assert!(texto.contains("rc=2"), "{texto}");

    std::fs::create_dir_all(base.join("knowledge/infra/reports")).unwrap();
    let spdir = base.join("um-diretorio");
    std::fs::create_dir_all(&spdir).unwrap();
    let (_out, _err, rc) = kf_sp::sp_metrics::run(&[spdir.to_string_lossy().into_owned()]);
    assert_eq!(rc, 1);
    let texto = std::fs::read_to_string(&log).unwrap();
    assert_eq!(texto.lines().count(), 2, "{texto}");
    assert!(texto.contains("\"rc\": 1"), "{texto}");

    let _ = std::fs::remove_dir_all(&base);
}
