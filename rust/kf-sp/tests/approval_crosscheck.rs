#![cfg(test)]
use kf_sp::sp_approval::{eight_sections, pending, write_fields};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/bibliotecas/aprovacao")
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
        let campos_ref: Vec<(&str, String)> = campos
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        out.insert(
            "gravou".into(),
            json!(write_fields(&path, &campos_ref).unwrap()),
        );
        if ent.get("campos2").is_some() {
            let campos2: Vec<(&str, String)> = ent["campos2"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str().unwrap_or_default().to_string()))
                .collect();
            out.insert(
                "gravou2".into(),
                json!(write_fields(&path, &campos2).unwrap()),
            );
        }
        let bruto = std::fs::read_to_string(&path).unwrap();
        out.insert("contepois".into(), json!(norm_updated(&bruto)));
    }
    Value::Object(out)
}

#[test]
fn fixtures_esperado_contra_rust() {
    let dir = kf_test::scratch(&format!("kf-aprovacao-cruzado-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut casos = 0;
    for caso in std::fs::read_dir(fixtures_dir()).unwrap() {
        let caso = caso.unwrap();
        let path = caso.path();
        let ent: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("entrada.json")).unwrap())
                .unwrap();
        let esperado: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("esperado.json")).unwrap())
                .unwrap();
        let obtido = aprovacao_rust(&ent, &dir);
        assert_eq!(
            esperado,
            obtido,
            "divergência no caso {}",
            caso.file_name().to_string_lossy()
        );
        casos += 1;
    }
    assert!(casos >= 10, "esperava >= 10 casos, encontrei {casos}");
    std::fs::remove_dir_all(&dir).ok();
}
