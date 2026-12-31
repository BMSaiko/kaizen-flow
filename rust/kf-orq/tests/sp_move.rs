#![cfg(test)]
use kf_orq::sp_move::{advance, close_warnings, move_sp, run, start, Env};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-sp-move-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

static KF_BIN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn env(dir: &Path) -> Env {
    let fake = dir.join("kf-fake.sh");
    std::fs::write(&fake, "#!/bin/sh\necho ignorado\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::env::set_var("KF_BIN", &fake);
    std::env::set_var("KF_SP_ROOT", dir.join("central"));
    Env {
        root: dir.to_path_buf(),
        repo: dir.to_path_buf(),
    }
}

fn env_com(dir: &Path, script: &str) -> Env {
    let fake = dir.join("kf-fake-metricas.sh");
    std::fs::write(&fake, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::env::set_var("KF_BIN", &fake);
    std::env::set_var("KF_SP_ROOT", dir.join("central"));
    Env {
        root: dir.to_path_buf(),
        repo: dir.to_path_buf(),
    }
}

fn make_sp(dir: &Path, rel: &str, slug: &str, status: &str, project: &str, body: &str) -> PathBuf {
    let path = dir.join("central").join(rel).join(format!("{slug}.md"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let head = format!("---\nstatus: {status}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: {project}\n---\n");
    std::fs::write(&path, format!("{head}{body}")).unwrap();
    path
}

fn make_child(dir: &Path, folder: &str, slug: &str, deps: &str) -> PathBuf {
    let path = dir.join(format!("central/atlas/{folder}/{slug}.md"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        format!("---\nstatus: {folder}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: atlas\nparent: mae\n{deps}---\n# {slug}\n"),
    )
    .unwrap();
    path
}

fn make_mother(dir: &Path, folder: &str, slug: &str, parent: &str) -> PathBuf {
    let path = dir.join(format!("central/atlas/{folder}/{slug}.md"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let parent_line = if parent.is_empty() {
        String::new()
    } else {
        format!("parent: {parent}\n")
    };
    std::fs::write(
        &path,
        format!("---\nstatus: {folder}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: atlas\n{parent_line}kind: program\nchildren:\n  - slug: a\n    depends_on: []\n    state: Doing\n  - slug: b\n    depends_on: [a]\n    state: TODO\n---\n# mother\n"),
    )
    .unwrap();
    path
}

#[test]
fn move_updates_folder_status_and_updated() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("basic");
    let src = make_sp(
        &d,
        "atlas/TODO",
        "abc",
        "TODO",
        "atlas",
        "# body\r\nline 2\r\n",
    );
    let msg = move_sp(&env(&d), "abc", "doing", None).unwrap();
    let dst = d.join("central/atlas/Doing/abc.md");
    assert!(!src.exists() && dst.exists());
    let text = std::fs::read_to_string(&dst).unwrap();
    assert!(text.contains("status: Doing\n"));
    assert!(!text.contains("updated: 2026-10-01T10:00:00Z"));
    assert!(text.contains("created: 2026-10-01T10:00:00Z"));
    assert!(msg.starts_with("abc: TODO → Doing"));
    assert!(text.ends_with("# body\r\nline 2\r\n"));
}

#[test]
fn move_done_metricas_ok_e_falha() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("metrics-ok");
    make_sp(&d, "atlas/Doing", "abc", "Doing", "atlas", "x\n");
    let env = env_com(&d, "#!/bin/sh\necho 'métricas: /tmp/abc.md'\n");
    let msg = move_sp(&env, "abc", "done", None).unwrap();
    assert!(msg.contains("(+métricas)"), "{msg}");

    let d2 = tmp("metrics-fail");
    make_sp(&d2, "atlas/Doing", "abc", "Doing", "atlas", "x\n");
    let env2 = env_com(&d2, "#!/bin/sh\necho boom >&2\nexit 1\n");
    let msg2 = move_sp(&env2, "abc", "done", None).unwrap();
    assert!(msg2.contains("(métricas falharam: boom)"), "{msg2}");
}

#[test]
fn already_in_destination_is_noop() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("noop");
    let path = make_sp(&d, "atlas/Doing", "abc", "Doing", "atlas", "x\n");
    let before = std::fs::read(&path).unwrap();
    let msg = move_sp(&env(&d), "abc", "doing", None).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(msg.contains("já está"));
}

#[test]
fn errors_for_missing_invalid_and_ambiguous() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("errors");
    make_sp(&d, "atlas/TODO", "abc", "TODO", "atlas", "x\n");
    make_sp(&d, "kaizen/TODO", "abc", "TODO", "kaizen", "x\n");
    let e = move_sp(&env(&d), "xyz", "doing", None).unwrap_err();
    assert!(e.contains("não encontrado") && e.contains("pasta central"));
    assert!(move_sp(&env(&d), "abc", "nope", None)
        .unwrap_err()
        .contains("destino inválido"));
    let amb = move_sp(&env(&d), "abc", "doing", None).unwrap_err();
    assert!(amb.contains("ambíguo") && amb.contains("atlas") && amb.contains("kaizen"));
    move_sp(&env(&d), "abc", "doing", Some("kaizen")).unwrap();
    assert!(
        d.join("central/kaizen/Doing/abc.md").exists()
            && d.join("central/atlas/TODO/abc.md").exists()
    );
}

#[test]
fn duplicate_todo_copy_is_removed_on_close() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("dup");
    let todo = make_sp(&d, "atlas/TODO", "mae", "TODO", "atlas", "x\n");
    make_sp(&d, "atlas/Doing", "mae", "Doing", "atlas", "x\n");
    move_sp(&env(&d), "mae", "done", None).unwrap();
    assert!(!todo.exists() && d.join("central/atlas/Done/mae.md").exists());
}

#[test]
fn proofs_follow_the_sp_and_others_stay() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("proofs");
    make_sp(&d, "atlas/Doing", "abc", "Doing", "atlas", "x\n");
    let proofs = d.join("central/atlas/Doing/proofs");
    std::fs::create_dir_all(&proofs).unwrap();
    std::fs::write(proofs.join("abc-1.txt"), "p").unwrap();
    std::fs::write(proofs.join("other-1.txt"), "p").unwrap();
    let msg = move_sp(&env(&d), "abc", "done", None).unwrap();
    assert!(msg.contains("(+1 provas)"));
    assert!(
        d.join("central/atlas/Done/proofs/abc-1.txt").exists()
            && proofs.join("other-1.txt").exists()
    );
}

#[test]
fn no_proofs_dir_created_without_proofs() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("noproofs");
    make_sp(&d, "atlas/Doing", "abc", "Doing", "atlas", "x\n");
    move_sp(&env(&d), "abc", "done", None).unwrap();
    assert!(!d.join("central/atlas/Done/proofs").exists());
}

#[test]
fn next_closes_child_and_opens_next_eligible() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("next");
    let mae = make_mother(&d, "TODO", "mae", "");
    make_child(&d, "Doing", "a", "");
    make_child(&d, "TODO", "b", "depends_on: [a]\n");
    let out = advance(&env(&d), "a", Some("atlas")).unwrap();
    assert!(
        d.join("central/atlas/Done/a.md").exists() && d.join("central/atlas/Doing/b.md").exists()
    );
    let text = std::fs::read_to_string(&mae).unwrap();
    assert!(text.contains("  - slug: a\n    depends_on: []\n    state: Done\n"));
    assert!(text.contains("  - slug: b\n    depends_on: [a]\n    state: Doing\n"));
    assert_eq!(
        out.lines().last().unwrap(),
        format!("/michi {}", d.join("central/atlas/Doing/b.md").display())
    );
}

#[test]
fn next_opens_children_in_the_order_listed_in_the_mother() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("nextorder");
    let mae = make_mother(&d, "Doing", "mae", "");
    let text = std::fs::read_to_string(&mae).unwrap().replace(
        "  - slug: b\n",
        "  - slug: z\n    depends_on: []\n    state: TODO\n  - slug: b\n",
    );
    std::fs::write(&mae, text).unwrap();
    make_child(&d, "Doing", "a", "");
    make_child(&d, "TODO", "b", "");
    make_child(&d, "TODO", "z", "");
    advance(&env(&d), "a", Some("atlas")).unwrap();
    assert!(d.join("central/atlas/Doing/z.md").exists());
    assert!(d.join("central/atlas/TODO/b.md").exists());
}

#[test]
fn next_without_eligible_says_what_waits() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("wait");
    make_mother(&d, "TODO", "mae", "");
    make_child(&d, "Doing", "a", "");
    make_child(&d, "Doing", "x", "");
    make_child(&d, "TODO", "b", "depends_on: [a, x]\n");
    let out = advance(&env(&d), "a", Some("atlas")).unwrap();
    assert!(d.join("central/atlas/TODO/b.md").exists());
    assert!(out.contains("próximo elegível: nenhum (b aguarda: x)"));
}

#[test]
fn next_does_not_open_second_child_while_one_is_doing() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("second");
    make_mother(&d, "TODO", "mae", "");
    make_child(&d, "Doing", "a", "");
    make_child(&d, "Doing", "x", "");
    make_child(&d, "TODO", "b", "depends_on: [a]\n");
    let out = advance(&env(&d), "a", Some("atlas")).unwrap();
    assert!(d.join("central/atlas/TODO/b.md").exists());
    assert!(out.contains("x já está em Doing"));
}

#[test]
fn next_without_parent_only_closes() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("solo");
    make_sp(&d, "atlas/Doing", "solto", "Doing", "atlas", "x\n");
    let out = advance(&env(&d), "solto", Some("atlas")).unwrap();
    assert!(d.join("central/atlas/Done/solto.md").exists() && !out.contains("/michi"));
}

#[test]
fn next_last_child_reports_program_complete() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("last");
    let mae = make_mother(&d, "TODO", "mae", "");
    make_child(&d, "Done", "a", "");
    make_child(&d, "Doing", "b", "depends_on: [a]\n");
    let out = advance(&env(&d), "b", Some("atlas")).unwrap();
    assert!(out.contains("programa completo: mae") && mae.exists());
}

#[test]
fn start_moves_chain_and_not_siblings() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("start");
    make_mother(&d, "TODO", "avo", "");
    make_mother(&d, "TODO", "mae", "avo");
    make_child(&d, "TODO", "a", "");
    make_child(&d, "TODO", "b", "");
    start(&env(&d), "a", Some("atlas")).unwrap();
    for slug in ["a", "mae", "avo"] {
        assert!(
            d.join(format!("central/atlas/Doing/{slug}.md")).exists(),
            "{slug}"
        );
    }
    assert!(d.join("central/atlas/TODO/b.md").exists());
}

#[test]
fn start_is_idempotent() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("idem");
    make_mother(&d, "TODO", "mae", "");
    make_child(&d, "TODO", "a", "");
    start(&env(&d), "a", Some("atlas")).unwrap();
    let snap: Vec<Vec<u8>> = ["a", "mae"]
        .iter()
        .map(|s| std::fs::read(d.join(format!("central/atlas/Doing/{s}.md"))).unwrap())
        .collect();
    let out = start(&env(&d), "a", Some("atlas")).unwrap();
    let after: Vec<Vec<u8>> = ["a", "mae"]
        .iter()
        .map(|s| std::fs::read(d.join(format!("central/atlas/Doing/{s}.md"))).unwrap())
        .collect();
    assert_eq!(snap, after);
    assert!(out.contains("já está"));
}

#[test]
fn close_warnings_list_what_is_missing() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("warn");
    make_sp(&d, "atlas/TODO", "abc", "TODO", "atlas", "x\n");
    std::env::set_var("KF_SP_ROOT", d.join("central"));
    let w = close_warnings("abc", "");
    assert!(w.iter().any(|l| l.contains("gates:")) && w.iter().any(|l| l.contains("## Decisões")));
    let path = d.join("central/atlas/TODO/xyz.md");
    std::fs::write(
        &path,
        "---\nstatus: TODO\nslug: xyz\nproject: atlas\ngates:\n  - cmd: true\n---\n## Decisões\n",
    )
    .unwrap();
    assert!(close_warnings("xyz", "").is_empty());
}

#[test]
fn cli_flags() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("cli");
    make_sp(&d, "atlas/TODO", "abc", "TODO", "atlas", "x\n");
    std::env::set_var("KF_SP_ROOT", d.join("central"));
    let root = d.display().to_string();
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (_, err, rc) = run(&a(&["--root", &root, "abc", "doing", "--next"]));
    assert_eq!(rc, 1);
    assert!(err.contains("--next"));
    make_mother(&d, "TODO", "mae", "");
    make_child(&d, "TODO", "a", "");
    let (out, _, rc) = run(&a(&["--root", &root, "a", "--start"]));
    assert_eq!(rc, 0);
    assert!(out.contains("a: TODO → Doing") && d.join("central/atlas/Doing/mae.md").exists());
    let (_, _, rc) = run(&a(&["--root", &root, "--slug", "abc", "doing"]));
    assert_eq!(rc, 0);
    assert!(d.join("central/atlas/Doing/abc.md").exists());
}

#[test]
fn tipo_dr_moves_a_doc() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("dr");
    let p = d.join("atlas/dr/TODO/x.md");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "---\nstatus: TODO\n---\nbody").unwrap();
    let root = d.display().to_string();
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (_, _, rc) = run(&a(&["--root", &root, "--tipo", "dr", "x", "doing"]));
    let dst = d.join("atlas/dr/Doing/x.md");
    assert_eq!(rc, 0);
    assert!(
        dst.exists()
            && !p.exists()
            && std::fs::read_to_string(&dst)
                .unwrap()
                .contains("status: Doing")
    );
    let (_, _, rc) = run(&a(&[
        "--root", &root, "--tipo", "dr", "x", "done", "--start",
    ]));
    assert_eq!(rc, 2);
    let (_, err, rc) = run(&a(&["--root", &root, "--tipo", "dr", "nao-existe", "done"]));
    assert_eq!(rc, 1);
    assert!(err.contains("não encontrado"));
}

#[test]
fn missing_slug_points_to_central_folder() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("missing-central");
    let e = env(&d);
    std::fs::create_dir_all(d.join("central")).unwrap();
    let err = move_sp(&e, "only-in-vault", "doing", None).unwrap_err();
    assert!(err.contains("pasta central"), "{err}");
}

#[test]
fn start_and_advance_find_a_mother_in_another_project() {
    let _g = KF_BIN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("cross");
    let env = env(&d);
    make_sp(&d, "infra/TODO", "mother-x", "TODO", "infra", "# m\n");
    let kid = d.join("central/atlas/TODO/kid.md");
    std::fs::create_dir_all(kid.parent().unwrap()).unwrap();
    std::fs::write(
        &kid,
        "---\nstatus: TODO\nupdated: 2026-10-01T10:00:00Z\nslug: kid\nproject: atlas\nparent: mother-x\n---\n",
    )
    .unwrap();
    start(&env, "kid", None).unwrap();
    assert!(d.join("central/atlas/Doing/kid.md").exists());
    assert!(d.join("central/infra/Doing/mother-x.md").exists());
    advance(&env, "kid", None).unwrap();
    assert!(d.join("central/atlas/Done/kid.md").exists());
}
