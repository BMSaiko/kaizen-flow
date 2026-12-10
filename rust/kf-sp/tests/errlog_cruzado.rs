use kf_sp::kf_errlog::register_at;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn scripts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts")
        .canonicalize()
        .unwrap()
}

fn run_python(code: &str, log: &Path) {
    let status = Command::new("python3")
        .env("KF_ERRLOG", log)
        .env("PYTHONPATH", scripts_dir())
        .args(["-c", code])
        .output()
        .expect("python3 disponível");
    assert!(
        status.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn python_escreve_rust_le() {
    let dir = std::env::temp_dir().join(format!("kf-errlog-cruzado-{}-py", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("errors.jsonl");
    run_python(
        "import kf_errlog\n\
         assert kf_errlog.registar(\"sp-x\", \"boom EC-001\", rc=1, args=[\"--token\", \"segredo\", \"ok\"])\n",
        &log,
    );
    let texto = std::fs::read_to_string(&log).unwrap();
    let linha: Value = serde_json::from_str(texto.lines().next().unwrap()).unwrap();
    assert_eq!(linha["script"], "sp-x");
    assert_eq!(linha["tipo"], "mensagem");
    assert_eq!(linha["rc"], json!(1));
    assert_eq!(linha["args"], json!(["--token", "***", "ok"]));
    assert_eq!(linha["mensagem"], "boom EC-001");
    assert_eq!(linha["ec"], "EC-001");
    assert!(linha.get("ts").is_some() && linha.get("branch").is_some());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn rust_escreve_python_le() {
    let dir = std::env::temp_dir().join(format!("kf-errlog-cruzado-{}-rs", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("errors.jsonl");
    let args = vec!["--model".to_string(), "x".to_string()];
    assert!(register_at(
        &log, "sp-y", "rc=2", Some(2), &args, None, None
    ));
    run_python(
        "import json, os\n\
         linha = json.loads(open(os.environ[\"KF_ERRLOG\"], encoding=\"utf-8\").read())\n\
         assert linha[\"script\"] == \"sp-y\"\n\
         assert linha[\"tipo\"] == \"mensagem\"\n\
         assert linha[\"rc\"] == 2\n\
         assert linha[\"args\"] == [\"--model\", \"x\"]\n\
         assert \"ts\" in linha and \"branch\" in linha\n",
        &log,
    );
    std::fs::remove_dir_all(&dir).ok();
}
