use kf_sp::sp_provas::*;
use serde_json::{json, Value};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-sp-provas-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pack(images: Value) -> Value {
    json!({
        "objetivo": "o", "feito": ["a"], "ficheiros": [], "gates": [],
        "criterios": {"cumpridos": [], "por_cumprir": []},
        "decisoes_auto": [], "experimentar": ["cmd"],
        "reverter": ["git revert --no-edit abc"], "pr": "", "imagens": images
    })
}

fn diagram() -> Value {
    json!([{"ficheiro": "d.svg", "legenda": "l", "tipo": "diagrama"}])
}

#[test]
fn sp_provas_validate_accepts_minimal_package() {
    assert!(validate(&pack(diagram()), false, None).is_empty());
}

#[test]
fn sp_provas_validate_reports_missing_fields() {
    let probs = validate(&json!({}), false, None);
    assert!(probs.contains(&"campo em falta: reverter".to_string()));
}

#[test]
fn sp_provas_validate_limits_and_danger() {
    let mut d = pack(diagram());
    d["feito"] = json!(["a", "b", "c", "d", "e", "f"]);
    d["reverter"] = json!(["git reset --hard HEAD~1"]);
    let probs = validate(&d, false, None);
    assert!(probs.iter().any(|p| p.contains("máximo 5")));
    assert!(probs.iter().any(|p| p.contains("perigoso")));
}

#[test]
fn sp_provas_validate_ui_needs_after_image() {
    let probs = validate(&pack(diagram()), true, None);
    assert!(probs.iter().any(|p| p.contains("`depois`")));
    let d = pack(json!([{"ficheiro": "a.png", "legenda": "l", "tipo": "depois"}]));
    assert!(!validate(&d, true, None)
        .iter()
        .any(|p| p.contains("`depois`")));
}

#[test]
fn sp_provas_validate_flags_secret() {
    let mut d = pack(diagram());
    d["objetivo"] = json!("ghp_abcdefghijklmnop");
    assert!(validate(&d, false, None)
        .iter()
        .any(|p| p.contains("segredo")));
}

#[test]
fn sp_provas_clean_cuts_secret_lines() {
    let out = clean("ok\ntoken = abcdef123456\nfim");
    assert_eq!(out, "ok\n[linha cortada: possível segredo]\nfim");
}

#[test]
fn sp_provas_forbidden_paths() {
    assert!(forbidden_path("/x/.env"));
    assert!(forbidden_path("id_rsa.png"));
    assert!(!forbidden_path("shot.png"));
}

#[test]
fn sp_provas_diagram_and_gates_svg_are_svg() {
    let files = vec![
        ("a/x.rs".to_string(), "M".to_string()),
        ("a/y.rs".to_string(), "N".to_string()),
    ];
    let s = diagram_svg(&files);
    assert!(s.starts_with("<svg") && s.trim_end().ends_with("</svg>"));
    let g = gates_svg(&[GateRes {
        cmd: "echo <b>".into(),
        rc: 0,
        tail: "out".into(),
    }]);
    assert!(g.contains("&lt;b&gt;"));
}

#[test]
fn sp_provas_cli_validate_roundtrip() {
    let d = tmp("cli");
    let f = d.join("provas.json");
    std::fs::write(&f, pack(diagram()).to_string()).unwrap();
    std::fs::write(d.join("d.svg"), "<svg/>").unwrap();
    let args = vec!["--validar".to_string(), f.to_string_lossy().to_string()];
    let (out, _, rc) = run_in(&args, &d);
    assert_eq!((out.as_str(), rc), ("válido\n", 0));
}

#[test]
fn sp_provas_cli_requires_slug() {
    let d = tmp("noslug");
    let (_, err, rc) = run_in(&[], &d);
    assert_eq!(rc, 2);
    assert!(err.contains("falta o slug"));
}

#[test]
fn sp_provas_assemble_experimentar_fallback_strips_outer_quotes() {
    let d = tmp("exp-fallback");
    let sp_path = d.join("sp.md");
    std::fs::write(
        &sp_path,
        "---\ngates:\n  - cmd: \"cargo test\"\n---\n# SP\n## 3. Objective\nobj\n",
    )
    .unwrap();
    let sp = kf_sp::sp_list::Sp {
        slug: "s".into(),
        status: "Done".into(),
        priority: "P2".into(),
        created: None,
        project: "p".into(),
        warning: String::new(),
        origin: String::new(),
        parent: String::new(),
        depends_on: vec![],
        kind: String::new(),
        path: sp_path,
    };
    let out = assemble(&sp, Some(d.as_path()), None, &[], "", vec![]).unwrap();
    assert_eq!(out["experimentar"], json!(["cargo test"]));
}
