#![cfg(test)]
use kf_sp::cli::sp_validate;
use std::path::Path;

const SP_VALIDO: &str = "---\nstatus: TODO\ncreated: 2026-10-18T00:00:00Z\nupdated: 2026-10-18T00:00:00Z\nphase: SP\nslug: abc\ndate: 2026-10-18\nproject: atlas\npriority: P2\n---\n# Super Prompt - abc\n\n## 1. Role\nÉs o agente.\n\n## 2. Context\n- Repo: Second Brain.\n\n## 3. Objective (single sentence)\nFazer uma coisa.\n\n## 4. Success criteria (verifiable)\n- [ ] RC 0.\n\n## 5. Constraints / invariants\n- Must keep: X.\n\n## 6. Seams (public interfaces to test / change)\n- `scripts/x.py`.\n\n## 7. Steps (numbered, ordered)\n1. Fazer.\n\n## 8. Done-when\nTestes verdes.\n";

const SP_INVALIDO: &str = "---\nstatus: TODO\n---\nx\n";

fn escrever(dir: &Path, nome: &str, texto: &str) -> String {
    let p = dir.join(nome);
    std::fs::write(&p, texto).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn sp_validate_json_com_sp_valido_da_ok_e_rc_0() {
    let dir = tempfile::tempdir().unwrap();
    let sp = escrever(dir.path(), "x.md", SP_VALIDO);
    let (out, _, rc) = sp_validate(&["--json".to_string(), sp]);
    assert_eq!(rc, 0, "stderr: {out}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], serde_json::json!(true));
    assert!(!v["reason"].as_str().unwrap().is_empty());
    assert!(!v["next"].as_str().unwrap().is_empty());
}

#[test]
fn sp_validate_json_com_sp_invalido_da_bloqueio_e_rc_1() {
    let dir = tempfile::tempdir().unwrap();
    let sp = escrever(dir.path(), "y.md", SP_INVALIDO);
    let (out, err, rc) = sp_validate(&["--json".to_string(), sp]);
    assert_eq!(rc, 1, "stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], serde_json::json!(false));
    assert!(v["reason"].as_str().unwrap().contains("y.md"));
    assert!(!v["next"].as_str().unwrap().is_empty());
}

#[test]
fn sp_validate_json_sem_args_da_uso_e_rc_2() {
    let (_, err, rc) = sp_validate(&["--json".to_string()]);
    assert_eq!(rc, 2, "stderr: {err}");
}

#[test]
fn sp_validate_json_eh_uma_linha() {
    let dir = tempfile::tempdir().unwrap();
    let sp = escrever(dir.path(), "x.md", SP_VALIDO);
    let (out, _, _) = sp_validate(&["--json".to_string(), sp]);
    assert!(!out.trim().contains('\n'));
}
