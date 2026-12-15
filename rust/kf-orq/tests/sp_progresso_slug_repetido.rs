use std::path::PathBuf;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kf-progresso-dup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sp_md(slug: &str, project: &str) -> String {
    format!("---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: {project}\n---\n# {slug}\n")
}

#[test]
fn progresso_resolve_slug_repetido_entre_projetos_lista_ambos() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tmp("resolve");
    std::env::set_var("KF_SP_ROOT", dir.join("central"));

    let vault = dir.join("knowledge/projects/alfa/sp/TODO");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("dup.md"), sp_md("dup", "alfa")).unwrap();

    let central = dir.join("central/beta/TODO");
    std::fs::create_dir_all(&central).unwrap();
    std::fs::write(central.join("dup.md"), sp_md("dup", "beta")).unwrap();

    let err = kf_orq::sp_progresso::resolve(&dir, Some("dup"), None, None).unwrap_err();
    assert!(err.contains("vários projetos"), "{err}");
    assert!(err.contains("dup (alfa)"), "{err}");
    assert!(err.contains("dup (beta)"), "{err}");
}
