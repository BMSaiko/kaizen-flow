use kf_sp::sp_aprovacao::{eight_sections, pending, write_fields};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/bibliotecas/aprovacao")
        .canonicalize()
        .unwrap()
}

fn scripts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts")
        .canonicalize()
        .unwrap()
}

fn norm_updated(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if let Some(rest) = line.strip_prefix("updated:") {
                let eol = &rest[rest.trim_end_matches(['\r', '\n']).len()..];
                format!("updated: TS{eol}")
            } else {
                line.to_string()
            }
        })
        .collect()
}

fn str_field(value: Option<&Value>, key: &str) -> String {
    value
        .and_then(|v| v.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn aprovacao_rust(ent: &Value, dir: &Path) -> Value {
    let fm = ent.get("fm").cloned().unwrap_or(json!({}));
    let out = json!({
        "v": 1,
        "por_aprovar": pending(
            &str_field(Some(&fm), "date"),
            &str_field(Some(&fm), "aprovado"),
            &str_field(Some(&fm), "origem"),
        ),
    });
    let mut out = out.as_object().unwrap().clone();
    if let Some(texto) = ent.get("texto").and_then(Value::as_str) {
        out.insert("oito_secoes".into(), json!(eight_sections(texto)));
    }
    if let Some(content) = ent.get("content").and_then(Value::as_str) {
        let path = dir.join("sp.md");
        std::fs::write(&path, content.as_bytes()).unwrap();
        let campos: Vec<(String, String)> = ent
            .get("campos")
            .and_then(Value::as_object)
            .map(|obj| {
                obj.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let campos_ref: Vec<(&str, String)> = campos.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        out.insert("gravou".into(), json!(write_fields(&path, &campos_ref).unwrap()));
        if ent.get("campos2").is_some() {
            let campos2: Vec<(&str, String)> = ent["campos2"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str().unwrap_or_default().to_string()))
                .collect();
            out.insert("gravou2".into(), json!(write_fields(&path, &campos2).unwrap()));
        }
        let bruto = std::fs::read_to_string(&path).unwrap();
        out.insert("contepois".into(), json!(norm_updated(&bruto)));
    }
    Value::Object(out)
}

#[test]
fn fixtures_esperado_contra_rust() {
    let dir = std::env::temp_dir().join(format!("kf-aprovacao-cruzado-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut casos = 0;
    for caso in std::fs::read_dir(fixtures_dir()).unwrap() {
        let caso = caso.unwrap();
        let path = caso.path();
        let ent: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("entrada.json")).unwrap()).unwrap();
        let esperado: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("esperado.json")).unwrap()).unwrap();
        let obtido = aprovacao_rust(&ent, &dir);
        assert_eq!(
            esperado, obtido,
            "divergência no caso {}",
            caso.file_name().to_string_lossy()
        );
        casos += 1;
    }
    assert!(casos >= 10, "esperava >= 10 casos, encontrei {casos}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn python_escreve_rust_confere_idempotencia() {
    let dir = std::env::temp_dir().join(format!("kf-aprovacao-cruzado-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sp = dir.join("sp.md");
    std::fs::write(
        &sp,
        "---\nslug: sp-x\ndate: 2026-11-30\nupdated: 2026-11-30T00:00:00Z\n---\n# corpo\n",
    )
    .unwrap();
    let status = Command::new("python3")
        .env("PYTHONPATH", scripts_dir())
        .args([
            "-c",
            "import os\n\
             import sp_aprovacao as sa\n\
             assert sa.gravar_campos(__import__('pathlib').Path(os.environ['Sp']), {'grill': '2'})\n",
        ])
        .env("Sp", sp.to_string_lossy().to_string())
        .output()
        .expect("python3 disponível");
    assert!(
        status.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    let bruto_py = std::fs::read_to_string(&sp).unwrap();
    let campos = [("grill".to_string(), "2".to_string())];
    let campos_ref: Vec<(&str, String)> = campos.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    assert!(
        !write_fields(&sp, &campos_ref).unwrap(),
        "rust reescreveu o que python já tinha gravado"
    );
    assert_eq!(bruto_py, std::fs::read_to_string(&sp).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn rust_escreve_python_confere_idempotencia() {
    let dir = std::env::temp_dir().join(format!("kf-aprovacao-cruzado-rs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sp = dir.join("sp.md");
    std::fs::write(
        &sp,
        "---\r\nslug: sp-x\r\ndate: 2026-11-30\r\n---\r\n# corpo\r\n",
    )
    .unwrap();
    assert!(write_fields(&sp, &[("grill", "2".to_string())]).unwrap());
    let bruto_rs = std::fs::read(&sp).unwrap();
    let status = Command::new("python3")
        .env("PYTHONPATH", scripts_dir())
        .args([
            "-c",
            "import os\n\
             import sp_aprovacao as sa\n\
             assert not sa.gravar_campos(__import__('pathlib').Path(os.environ['Sp']), {'grill': '2'})\n",
        ])
        .env("Sp", sp.to_string_lossy().to_string())
        .output()
        .expect("python3 disponível");
    assert!(
        status.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert_eq!(bruto_rs, std::fs::read(&sp).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}