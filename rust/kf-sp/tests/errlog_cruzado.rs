use kf_sp::kf_errlog::register_at;
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir_tempo(sufixo: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("kf-errlog-formato-{}-{sufixo}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn registar_escreve_jsonl_com_os_campos_do_contrato() {
    let dir = dir_tempo("rs");
    let log = dir.join("errors.jsonl");
    let args = vec!["--model".to_string(), "x".to_string()];
    assert!(register_at(
        &log,
        "sp-y",
        "boom EC-001",
        Some(1),
        &[
            "--token".to_string(),
            "segredo".to_string(),
            "ok".to_string()
        ],
        None,
        None
    ));
    let texto = std::fs::read_to_string(&log).unwrap();
    let linha: Value = serde_json::from_str(texto.lines().next().unwrap()).unwrap();
    assert_eq!(linha["script"], "sp-y");
    assert_eq!(linha["tipo"], json!("mensagem"));
    assert_eq!(linha["rc"], json!(1));
    assert_eq!(linha["args"], json!(["--token", "***", "ok"]));
    assert_eq!(linha["mensagem"], "boom EC-001");
    assert_eq!(linha["ec"], "EC-001");
    assert!(linha.get("ts").is_some() && linha.get("branch").is_some());
    std::fs::remove_dir_all(&dir).ok();
}
