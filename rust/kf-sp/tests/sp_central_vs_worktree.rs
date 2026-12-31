#![cfg(test)]
use kf_sp::sp_find::{collect_with_central, find};

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Env {
    _lock: kf_test::env_guard::EnvLock,
}

impl Env {
    fn new() -> Self {
        Self {
            _lock: kf_test::env_guard::lock(),
        }
    }
}

struct Fixtures {
    _env: Env,
    vault: PathBuf,
    base: PathBuf,
    _tmp_vault: tempfile::TempDir,
    _tmp_central: tempfile::TempDir,
}

fn sp_md(slug: &str, status: &str) -> String {
    format!("---\nstatus: {status}\nslug: {slug}\nproject: demo\n---\n# {slug}\n")
}

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn touch(path: &Path, when: SystemTime) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(when).unwrap();
}

fn fixtures() -> Fixtures {
    let env = Env::new();
    let vault = tempfile::tempdir().unwrap();
    let central = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", central.path());
    let main = vault.path().join("main");
    std::fs::create_dir_all(main.join("knowledge/projects/demo/sp/TODO")).unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    std::fs::write(
        main.join("knowledge/projects/demo/sp/TODO/keep.md"),
        sp_md("keep", "TODO"),
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let base = main.join("knowledge/projects/demo");
    Fixtures {
        _env: env,
        vault: main,
        base,
        _tmp_vault: vault,
        _tmp_central: central,
    }
}

fn add_worktree(f: &Fixtures, name: &str, branch: &str) -> PathBuf {
    let wt = f.vault.parent().unwrap().join(name);
    git(
        &f.vault,
        &["worktree", "add", "-q", "-b", branch, wt.to_str().unwrap()],
    );
    std::fs::create_dir_all(wt.join("knowledge/projects/demo/sp/TODO")).unwrap();
    wt
}

fn central_dir(f: &Fixtures, project: &str, state: &str) -> PathBuf {
    let dir = f._tmp_central.path().join(project).join(state);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn copia_central_mais_recente_ganha_sobre_worktree_obsoleta() {
    let f = fixtures();
    let slug = "handoff-velho-2026-12-03";
    let wt = add_worktree(&f, "wt-velha", "agent/outra-coisa");
    let stale = wt
        .join("knowledge/projects/demo/sp/TODO")
        .join(format!("{slug}.md"));
    std::fs::write(&stale, sp_md(slug, "TODO")).unwrap();
    touch(&stale, SystemTime::UNIX_EPOCH + Duration::from_secs(1000));

    let fresh = central_dir(&f, "demo", "Doing").join(format!("{slug}.md"));
    std::fs::write(&fresh, sp_md(slug, "Doing")).unwrap();
    touch(&fresh, SystemTime::UNIX_EPOCH + Duration::from_secs(5000));

    let sps = collect_with_central(&f.base);
    let found = find(&sps, slug, "");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, fresh);
    assert_eq!(found[0].status, "Doing");
}

#[test]
fn slug_repetido_entre_projetos_mantem_ambas_as_copias() {
    let f = fixtures();
    let slug = "slug-comum-2026-12-15";
    let local = f.base.join("sp/TODO").join(format!("{slug}.md"));
    std::fs::write(&local, sp_md(slug, "TODO")).unwrap();
    touch(&local, SystemTime::UNIX_EPOCH + Duration::from_secs(1000));

    let central = central_dir(&f, "outro", "Doing").join(format!("{slug}.md"));
    std::fs::write(
        &central,
        format!("---\nstatus: Doing\nslug: {slug}\nproject: outro\n---\n# {slug}\n"),
    )
    .unwrap();
    touch(&central, SystemTime::UNIX_EPOCH + Duration::from_secs(9000));

    let sps = collect_with_central(&f.base);
    let found = find(&sps, slug, "");
    assert_eq!(found.len(), 2);
    let paths: Vec<&Path> = found.iter().map(|s| s.path.as_path()).collect();
    assert!(paths.contains(&local.as_path()), "copia local perdeu-se");
    assert!(
        paths.contains(&central.as_path()),
        "copia central perdeu-se"
    );
}

#[test]
fn worktree_com_ramo_do_slug_mantem_se_copia_mais_nova() {
    let f = fixtures();
    let slug = "trabalho-activo-2026-12-15";
    let wt = add_worktree(&f, "wt-activa", "agent/trabalho-activo");
    let local = wt
        .join("knowledge/projects/demo/sp/Doing")
        .join(format!("{slug}.md"));
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    std::fs::write(&local, sp_md(slug, "Doing")).unwrap();
    touch(&local, SystemTime::UNIX_EPOCH + Duration::from_secs(1000));

    let central = central_dir(&f, "demo", "Doing").join(format!("{slug}.md"));
    std::fs::write(&central, sp_md(slug, "Doing")).unwrap();
    touch(&central, SystemTime::UNIX_EPOCH + Duration::from_secs(5000));

    let sps = collect_with_central(&f.base);
    let found = find(&sps, slug, "");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, local);
}

#[test]
fn central_listing_ignores_sps_only_in_worktrees() {
    let f = fixtures();
    let wt = add_worktree(&f, "wt-only", "agent/wt-only");
    std::fs::write(
        wt.join("knowledge/projects/demo/sp/TODO/ghost-2026-12-15.md"),
        sp_md("ghost-2026-12-15", "TODO"),
    )
    .unwrap();
    std::fs::write(
        central_dir(&f, "demo", "TODO").join("real-2026-12-15.md"),
        sp_md("real-2026-12-15", "TODO"),
    )
    .unwrap();
    let slugs: Vec<String> = kf_sp::sp_resolve::central_sps()
        .into_iter()
        .map(|s| s.slug)
        .collect();
    assert_eq!(slugs, vec!["real-2026-12-15".to_string()]);
}

#[test]
fn missing_slug_error_suggests_central_folder() {
    let _f = fixtures();
    let out = kf_sp::sp_state::estado(&_f.base, "ghost-2026-12-15", None, &[], 0);
    assert!(out.starts_with("SP não encontrado"), "{out}");
    assert!(out.contains("pasta central"), "{out}");
}
