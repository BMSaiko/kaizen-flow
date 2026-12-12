#[test]
fn sp_metricas_escreve_errlog_em_uso_e_falha() {
    let base = std::env::temp_dir().join(format!("kf-errlog-metricas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let log = base.join("errors.jsonl");
    std::env::set_var("KF_ERRLOG", &log);

    let (_out, _err, rc) = kf_sp::sp_metricas::run(&[]);
    assert_eq!(rc, 2);
    let texto = std::fs::read_to_string(&log).unwrap();
    assert!(texto.contains("sp-metricas"), "{texto}");
    assert!(texto.contains("rc=2"), "{texto}");

    std::fs::create_dir_all(base.join("knowledge/infra/reports")).unwrap();
    let spdir = base.join("um-diretorio");
    std::fs::create_dir_all(&spdir).unwrap();
    let (_out, _err, rc) = kf_sp::sp_metricas::run(&[spdir.to_string_lossy().into_owned()]);
    assert_eq!(rc, 1);
    let texto = std::fs::read_to_string(&log).unwrap();
    assert_eq!(texto.lines().count(), 2, "{texto}");
    assert!(texto.contains("\"rc\": 1"), "{texto}");

    let _ = std::fs::remove_dir_all(&base);
}
