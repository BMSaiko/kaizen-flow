use std::path::PathBuf;

fn core(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core")
        .join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn templates_share_required_fields() {
    let claude = core("commands/sp-handoff.md");
    let pi = core("pi/extensions/kf-context.ts");
    for field in kf_orq::sp_progress::REQUIRED_FIELDS {
        assert!(claude.contains(field), "claude template misses {field}");
        assert!(pi.contains(field), "pi template misses {field}");
    }
    assert!(
        claude.contains("kf dossier"),
        "claude template misses dossier draft"
    );
    assert!(
        pi.contains("kf dossier"),
        "pi template misses dossier draft"
    );
}
