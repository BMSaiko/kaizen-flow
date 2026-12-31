#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Env {
    root: PathBuf,
    repo: PathBuf,
}

fn git(repo: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn env(name: &str, projects: &[&str]) -> Env {
    let base = kf_test::scratch(&format!("kf-spnew-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("vault");
    let repo = base.join("repo");
    for p in projects {
        std::fs::create_dir_all(root.join(p).join("sp/TODO")).unwrap();
        std::fs::create_dir_all(root.join("_sp_root").join(p).join("TODO")).unwrap();
    }
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "master"]);
    std::fs::write(repo.join("seed.txt"), "x").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "seed"]);
    Env { root, repo }
}

fn run(e: &Env, args: &[&str]) -> Output {
    run_with_date(e, args, "2026-10-18")
}

fn run_with_date(e: &Env, args: &[&str], date: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("KF_SP_ROOT", e.root.join("_sp_root"))
        .env("SB_CODE_ROOT", e.root.join("_code_root"))
        .current_dir(&e.repo)
        .arg("sp-new")
        .args(args)
        .arg("--root")
        .arg(&e.root)
        .args(["--date", date])
        .output()
        .unwrap()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn only(e: &Env, proj: &str) -> String {
    let mut it = std::fs::read_dir(e.root.join("_sp_root").join(proj).join("TODO")).unwrap();
    let f = it.next().unwrap().unwrap().path();
    std::fs::read_to_string(f).unwrap()
}

fn cleanup(e: &Env) {
    let _ = std::fs::remove_dir_all(e.root.parent().unwrap());
}

#[test]
fn every_project_is_born_full_auto() {
    let projects = ["vault", "kaizen-flow", "atlas", "foodlister"];
    let e = env("dest", &projects);
    for p in projects {
        let o = run(&e, &["--project", p, "--slug", "a", "--priority", "P2"]);
        assert_eq!(rc(&o), 0, "{p}: {}", err(&o));
        let t = only(&e, p);
        assert!(t.contains("\nmodo: auto\n"), "{p}: {t}");
        assert!(
            t.contains("commit: auto\npush: auto\npr: auto\nmerge: auto\n"),
            "{p}: {t}"
        );
    }
    cleanup(&e);
}

#[test]
fn explicit_flags_win_over_the_full_auto_default() {
    let e = env("flagwin", &["atlas", "foodlister"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--merge",
            "nunca",
        ],
    );
    assert_eq!(rc(&o), 0);
    assert!(only(&e, "atlas").contains("pr: auto\nmerge: nunca\n"));
    let o = run(
        &e,
        &[
            "--project",
            "foodlister",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--permissoes",
            "commit",
        ],
    );
    assert_eq!(rc(&o), 0);
    assert!(only(&e, "foodlister").contains("commit: auto\npush: nunca\npr: nunca\nmerge: nunca\n"));
    cleanup(&e);
}

#[test]
fn explicit_flags_win_and_downgrade_derived() {
    let e = env("flags", &["kaizen-flow"]);
    let o = run(
        &e,
        &[
            "--project",
            "kaizen-flow",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--modo",
            "manual",
            "--commit",
            "pergunta",
            "--pr",
            "nunca",
        ],
    );
    assert_eq!(rc(&o), 0);
    let t = only(&e, "kaizen-flow");
    assert!(
        t.contains("\nmodo: manual\n")
            && t.contains("commit: pergunta\n")
            && t.contains("pr: nunca\n")
    );
    assert!(!t.contains("merge: auto"));
    cleanup(&e);
    let e = env("push", &["kaizen-flow"]);
    assert_eq!(
        rc(&run(
            &e,
            &[
                "--project",
                "kaizen-flow",
                "--slug",
                "a",
                "--priority",
                "P2",
                "--push",
                "pergunta"
            ]
        )),
        0
    );
    let t = only(&e, "kaizen-flow");
    assert!(
        t.contains("push: pergunta\n") && t.contains("pr: nunca\n") && t.contains("merge: nunca\n")
    );
    cleanup(&e);
}

#[test]
fn invalid_merge_and_modo_exit_nonzero() {
    let e = env("bad", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--merge",
            "talvez",
        ],
    );
    assert_ne!(rc(&o), 0);
    assert!(err(&o).contains("merge"));
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--modo",
            "x",
        ],
    );
    assert_ne!(rc(&o), 0);
    assert!(err(&o).contains("modo"));
    assert!(std::fs::read_dir(e.root.join("_sp_root/atlas/TODO"))
        .unwrap()
        .next()
        .is_none());
    cleanup(&e);
}

#[test]
fn destinos_override_in_config_json() {
    let e = env("cfg", &["meu", "atlas"]);
    std::fs::write(
        e.repo.join("kaizen.config.json"),
        r#"{"destinos": {"meu": "repo", "atlas": "vault"}}"#,
    )
    .unwrap();
    assert_eq!(
        rc(&run(
            &e,
            &["--project", "meu", "--slug", "a", "--priority", "P2"]
        )),
        0
    );
    assert!(only(&e, "meu").contains("pr: auto\nmerge: nunca\n"));
    assert_eq!(
        rc(&run(
            &e,
            &["--project", "atlas", "--slug", "a", "--priority", "P2"]
        )),
        0
    );
    assert!(only(&e, "atlas").contains("pr: auto\nmerge: nunca\n"));
    cleanup(&e);
}

#[test]
fn program_inherits_defaults_without_warning_and_manual_warns() {
    let e = env("prog", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--program",
            "prog",
            "--children",
            "a,b:a",
            "--priority",
            "P2",
        ],
    );
    assert_eq!(rc(&o), 0);
    assert_eq!(out(&o).lines().count(), 3);
    assert!(!err(&o).contains("aviso"));
    for f in std::fs::read_dir(e.root.join("_sp_root/atlas/TODO")).unwrap() {
        let t = std::fs::read_to_string(f.unwrap().path()).unwrap();
        assert!(
            t.contains("\nmodo: auto\n") && t.contains("commit: auto") && t.contains("merge: auto")
        );
    }
    cleanup(&e);
    let e = env("progm", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--program",
            "prog",
            "--children",
            "a,b",
            "--priority",
            "P2",
            "--modo",
            "manual",
        ],
    );
    assert_eq!(rc(&o), 0);
    assert!(err(&o).contains("aviso") && err(&o).contains("manual"));
    cleanup(&e);
}

#[test]
fn program_without_children_or_slug_fails() {
    let e = env("noargs", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--program",
            "prog",
            "--priority",
            "P2",
        ],
    );
    assert_eq!(rc(&o), 1);
    assert!(err(&o).contains("--children"));
    let o = run(&e, &["--project", "atlas", "--priority", "P2"]);
    assert_eq!(rc(&o), 1);
    assert!(err(&o).contains("--slug"));
    cleanup(&e);
}

#[test]
fn window_warning_names_metric_and_can_be_disabled() {
    let e = env("janela", &["atlas"]);
    let base = ["--project", "atlas", "--ficheiros", "20", "--horas", "1"];
    let mut a = base.to_vec();
    a.extend(["--slug", "big"]);
    let o = run(&e, &a);
    assert_eq!(rc(&o), 0);
    assert!(err(&o).contains("SP grande para uma janela (20 ficheiros > 15)"));
    assert!(err(&o).contains("--program big"));
    let mut b = base.to_vec();
    b.extend(["--slug", "big2", "--sem-aviso-janela"]);
    let o = run(&e, &b);
    assert_eq!(rc(&o), 0);
    assert!(!err(&o).contains("SP grande para uma janela"));
    let mut c = ["--project", "atlas", "--ficheiros", "2", "--horas", "1"].to_vec();
    c.extend(["--slug", "steps", "--passos", "13"]);
    let o = run(&e, &c);
    assert!(err(&o).contains("SP grande para uma janela (13 passos > 12)"));
    let mut d = ["--project", "atlas", "--ficheiros", "2", "--horas", "1"].to_vec();
    d.extend(["--slug", "small"]);
    assert!(!err(&run(&e, &d)).contains("SP grande para uma janela"));
    cleanup(&e);
}

#[test]
fn sizing_proposes_escalao_and_defaults_to_p2() {
    let e = env("size", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "abc",
            "--ficheiros",
            "2",
            "--horas",
            "1",
        ],
    );
    assert_eq!(rc(&o), 0);
    assert!(err(&o).contains("escalão proposto: pequena"));
    assert!(only(&e, "atlas").contains("priority: P2"));
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "big",
            "--ficheiros",
            "20",
            "--horas",
            "10",
        ],
    );
    assert!(err(&o).contains("escalão proposto: grande") && err(&o).contains("--program"));
    let o = run(&e, &["--project", "atlas", "--slug", "abc"]);
    assert_eq!(rc(&o), 1);
    assert!(err(&o).contains("falta --priority"));
    cleanup(&e);
}

#[test]
fn short_slug_gets_project_and_date() {
    let e = env("short", &["atlas"]);
    let o = run(
        &e,
        &["--project", "atlas", "--slug", "abc", "--priority", "P2"],
    );
    assert_eq!(rc(&o), 0);
    let p = out(&o);
    assert!(
        p.trim()
            .ends_with("_sp_root/atlas/TODO/atlas-abc-2026-10-18.md"),
        "{p}"
    );
    cleanup(&e);
}

#[test]
fn project_with_slash_uses_last_component() {
    let e = env("slash", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "knowledge/projects/atlas",
            "--slug",
            "x",
            "--priority",
            "P2",
        ],
    );
    assert_eq!(rc(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("_sp_root/atlas/TODO/atlas-x-2026-10-18.md"));
    cleanup(&e);
}

#[test]
fn project_traversal_rejeitado() {
    for mau in ["..", ".", "a/..", "/"] {
        let e = env(&format!("trav-{}", mau.replace('/', "-")), &["atlas"]);
        let o = run(&e, &["--project", mau, "--slug", "x", "--priority", "P2"]);
        assert_eq!(rc(&o), 2, "--project {mau:?}: {}", err(&o));
        assert!(
            err(&o).contains("valor inválido para --project"),
            "{}",
            err(&o)
        );
        cleanup(&e);
    }
}

#[test]
fn duplicate_in_master_is_refused_and_behind_master_warns() {
    let e = env("master", &["atlas"]);
    std::fs::create_dir_all(e.repo.join("x/atlas/sp/Done")).unwrap();
    std::fs::write(e.repo.join("x/atlas/sp/Done/atlas-dup-2026-10-18.md"), "x").unwrap();
    git(&e.repo, &["add", "."]);
    git(&e.repo, &["commit", "-q", "-m", "dup"]);
    let o = run(
        &e,
        &["--project", "atlas", "--slug", "dup", "--priority", "P2"],
    );
    assert_eq!(rc(&o), 1);
    assert!(err(&o).contains("master"));
    git(&e.repo, &["checkout", "-q", "-b", "feature", "HEAD~1"]);
    let o = run(
        &e,
        &["--project", "atlas", "--slug", "novo", "--priority", "P2"],
    );
    assert_eq!(rc(&o), 0);
    assert!(err(&o).contains("atrás de master"));
    cleanup(&e);
}

#[test]
fn existing_slug_and_missing_project_are_refused() {
    let e = env("dup", &["atlas"]);
    assert_eq!(
        rc(&run(
            &e,
            &["--project", "atlas", "--slug", "abc", "--priority", "P2"]
        )),
        0
    );
    let o = run(
        &e,
        &["--project", "atlas", "--slug", "abc", "--priority", "P2"],
    );
    assert_eq!(rc(&o), 1);
    assert!(err(&o).contains("já existe"));
    let o = run(
        &e,
        &["--project", "ghost", "--slug", "abc", "--priority", "P2"],
    );
    assert_eq!(rc(&o), 1);
    assert!(!e.root.join("ghost").exists());
    cleanup(&e);
}

#[test]
fn sp_novo_avisa_gates_e_decisoes_em_falta() {
    let e = env("aviso", &["atlas"]);
    let o = run_with_date(
        &e,
        &["--project", "atlas", "--slug", "a", "--priority", "P2"],
        "2026-12-01",
    );
    assert_eq!(rc(&o), 0, "{}", err(&o));
    let stderr = err(&o);
    assert!(stderr.contains("SP novo exige 'gates:'"), "{stderr}");
    assert!(stderr.contains("SP novo exige '## Decisões'"), "{stderr}");
    cleanup(&e);
    let e = env("aviso2", &["atlas"]);
    let o = run_with_date(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--gate",
            "cargo test",
            "--decisao",
            "d",
        ],
        "2026-12-01",
    );
    assert_eq!(rc(&o), 0, "{}", err(&o));
    assert!(!err(&o).contains("SP novo exige"), "{}", err(&o));
    cleanup(&e);
}

#[test]
fn gate_perfil_and_escalar_flags_reach_frontmatter() {
    let e = env("fm", &["atlas"]);
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "a",
            "--priority",
            "P2",
            "--gate",
            "cargo test",
            "--gate",
            "cargo clippy",
            "--prova",
            "cargo test",
            "--perfil",
            "autonomo",
            "--max-tentativas",
            "3",
            "--escalar",
            "sim",
            "--michi",
            "complexo",
        ],
    );
    assert_eq!(rc(&o), 0, "{}", err(&o));
    let t = only(&e, "atlas");
    assert!(
        t.contains("perfil: autonomo")
            && t.contains("max_tentativas: 3")
            && t.contains("escalar: sim")
    );
    assert!(t.contains("michi_modelo: complexo") && t.contains("cargo clippy"));
    let o = run(
        &e,
        &[
            "--project",
            "atlas",
            "--slug",
            "b",
            "--priority",
            "P2",
            "--michi",
            "x",
        ],
    );
    assert_eq!(rc(&o), 1);
    cleanup(&e);
}
