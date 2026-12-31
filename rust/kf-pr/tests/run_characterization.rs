#![cfg(test)]
#![cfg(unix)]
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const SP: &str = "---\nslug: demo\npr: POL\n---\n# Super Prompt\n\n## 3. Objective (single sentence)\n\nFazer a coisa.\n\n## Decisões\n\n- Usar X.\n\n## Progresso\n\n- feito Y.\n\n## Prova de done\n\n- teste 4/4.\n";

fn script(path: &Path, body: &str) {
    fs::write(
        path,
        format!("#!/bin/sh\n[ -n \"$KF_PROBE\" ] && exit 0\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    kf_test::wait_until_executable(path);
}

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        script(
            &bin.join("gh"),
            "echo \"$@\" >> \"$FAKE_LOG/gh.log\"; exit 0",
        );
        script(
            &bin.join("kf"),
            "echo \"$@\" >> \"$FAKE_LOG/kf.log\"; echo hit; exit \"${FAKE_KF_RC:-0}\"",
        );
        script(&bin.join("git"), "printf '%s' \"$FAKE_BRANCHES\"");
        Env { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn log(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    fn sp(&self, policy: &str, verdict: &str, extra: &str) -> Vec<String> {
        let sp = self.path("sp.md");
        fs::write(&sp, SP.replace("POL", policy) + extra).unwrap();
        let verdict_file = self.path("r.json");
        fs::write(
            &verdict_file,
            format!("{{\"veredicto\":\"{verdict}\",\"iteracao\":2}}"),
        )
        .unwrap();
        vec![
            sp.to_string_lossy().into_owned(),
            "--veredicto".into(),
            verdict_file.to_string_lossy().into_owned(),
        ]
    }

    fn kaizen_repo(&self) -> String {
        let repo = self.path("repo");
        fs::create_dir_all(&repo).unwrap();
        repo.to_string_lossy().into_owned()
    }

    fn run(&self, mut args: Vec<String>, extra: &[&str]) -> (String, String, i32) {
        args.extend(extra.iter().map(|s| s.to_string()));
        kf_pr::run(&args)
    }
}

fn reset_log(env: &Env) {
    let _ = fs::remove_file(env.path("gh.log"));
    let _ = fs::remove_file(env.path("kf.log"));
}

#[test]
fn pr_corpo_characterization() {
    let env = Env::new();
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{old}", env.path("bin").display()));
    std::env::set_var("FAKE_LOG", env.dir.path());
    std::env::set_var("FAKE_BRANCHES", "  origin/main\n");

    writes_every_section(&env);
    creates_only_after_the_privacy_audit(&env);
    refuses_without_authorization_or_a_clear_base(&env);
    lists_proofs_and_drops_attribution(&env);
}

fn writes_every_section(env: &Env) {
    let (out, _, rc) = env.run(env.sp("auto", "APROVADO", ""), &[]);
    assert_eq!(rc, 0);
    for t in [
        "## O que foi feito",
        "## Decisões tomadas",
        "## O que ficou por fazer",
        "## Prova",
        "Fazer a coisa",
        "Usar X",
        "teste 4/4",
    ] {
        assert!(out.contains(t), "missing {t}");
    }
    assert!(!out.contains('{') && !out.contains("Co-Authored-By"));
}

fn creates_only_after_the_privacy_audit(env: &Env) {
    reset_log(env);
    let (_, _, rc) = env.run(
        env.sp("auto", "APROVADO", ""),
        &["--criar", "--base", "main"],
    );
    assert_eq!(rc, 0);
    let gh = env.log("gh.log");
    assert!(gh.starts_with("pr create --base main --title demo --body "));
    assert!(!gh.contains("Co-Authored-By"));
    assert!(env.log("kf.log").trim().ends_with("privacy-audit ."));

    reset_log(env);
    let repo = env.kaizen_repo();
    std::env::set_var("FAKE_KF_RC", "1");
    let (_, err, rc) = env.run(
        env.sp("auto", "APROVADO", ""),
        &["--criar", "--base", "main", "--repo", &repo],
    );
    assert_eq!(rc, 1);
    assert!(err.contains("privacy-audit"));
    assert!(env.log("kf.log").trim().ends_with("privacy-audit ."));
    assert!(env.log("gh.log").is_empty());

    reset_log(env);
    std::env::set_var("FAKE_KF_RC", "0");
    let (_, _, rc) = env.run(
        env.sp("auto", "APROVADO", ""),
        &["--criar", "--base", "main", "--repo", &repo],
    );
    assert_eq!(rc, 0);
    assert!(env.log("gh.log").starts_with("pr create"));
}

fn refuses_without_authorization_or_a_clear_base(env: &Env) {
    reset_log(env);
    assert_eq!(
        env.run(
            env.sp("pergunta", "APROVADO", ""),
            &["--criar", "--base", "main"]
        )
        .2,
        3
    );
    assert_eq!(
        env.run(
            env.sp("nunca", "APROVADO", ""),
            &["--criar", "--base", "main"]
        )
        .2,
        4
    );
    assert_eq!(
        env.run(
            env.sp("auto", "ESCALAR", ""),
            &["--criar", "--base", "main"]
        )
        .2,
        2
    );
    assert!(env.log("gh.log").is_empty());

    let (out, err, rc) = env.run(
        env.sp("auto", "APROVADO", ""),
        &["--criar", "--dry-run", "--base", "main"],
    );
    assert_eq!(rc, 0);
    assert!(out.contains("## Prova") && err.contains("Base: main"));
    assert!(env.log("gh.log").is_empty());

    std::env::set_var("FAKE_BRANCHES", "  origin/main\n  origin/master\n");
    let (_, err, rc) = env.run(env.sp("auto", "APROVADO", ""), &["--criar"]);
    assert_eq!(rc, 6);
    assert!(err.contains("base ambígua"));
    assert!(env.log("gh.log").is_empty());
    std::env::set_var("FAKE_BRANCHES", "  origin/main\n");
}

fn lists_proofs_and_drops_attribution(env: &Env) {
    let extra = "\nVer proofs/dry-run.txt\n";
    let mut args = env.sp("auto", "APROVADO", extra);
    let sp = fs::read_to_string(&args[0])
        .unwrap()
        .replace("slug: demo", "slug: demo\ngates:\n  - cmd: python -I x.py");
    fs::write(&args[0], sp).unwrap();
    let (out, _, _) = env.run(std::mem::take(&mut args), &[]);
    assert!(out.contains("`proofs/dry-run.txt`") && out.contains("`python -I x.py`"));

    let (out, _, _) = env.run(
        env.sp(
            "auto",
            "APROVADO",
            "\nCo-Authored-By: bot\nGenerated with tool\n",
        ),
        &[],
    );
    assert!(!out.contains("Co-Authored-By") && !out.contains("Generated with"));
}

#[test]
fn bloco_provas_has_validate_revert_and_images() {
    let t = tempfile::tempdir().unwrap();
    fs::write(
        t.path().join("provas.json"),
        r#"{"experimentar":["kf run"],"reverter":["kf undo"],"imagens":[{"ficheiro":"d.svg","legenda":"l","tipo":"diagrama"}]}"#,
    )
    .unwrap();
    let out = kf_pr::proofs_block(
        &t.path().to_string_lossy(),
        "https://github.com/o/r/blob/abc123",
    )
    .unwrap();
    assert!(out.contains("## Como validar") && out.contains("## Como reverter"));
    assert!(out.contains("![l](https://github.com/o/r/blob/abc123/d.svg?raw=true)"));
    assert!(!out.contains("git reset"));
}

#[test]
fn proofs_block_carries_the_mermaid_diagram_only_when_present() {
    let dir = kf_test::scratch(&format!("kf-pr-mermaid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let render = |package: &str| {
        std::fs::write(dir.join("provas.json"), package).unwrap();
        kf_pr::proofs_block(&dir.to_string_lossy(), "").unwrap()
    };
    let with = render(r#"{"mermaid":"flowchart LR\n  a --> b"}"#);
    assert!(with.contains("```mermaid\nflowchart LR\n  a --> b\n```"));
    assert!(!render(r#"{"mermaid":""}"#).contains("mermaid"));
}

#[test]
fn pr_body_draws_the_diagram_once_and_has_no_unreachable_images() {
    let dir = kf_test::scratch(&format!("kf-pr-once-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("provas.json"),
        r#"{"mermaid":"flowchart LR\n  a --> b","imagens":[{"ficheiro":"g.svg","legenda":"l","tipo":"terminal"}]}"#,
    )
    .unwrap();
    let sp = "## 3. Objective\nx\n\n## Prova\n```mermaid\nflowchart LR\n  a --> b\n```\n- ran it\n";
    let (body, _) = kf_pr::corpo(sp, None, &dir.to_string_lossy(), "", "").unwrap();
    assert_eq!(body.matches("```mermaid").count(), 1, "{body}");
    assert!(
        body.contains("- ran it") && !body.contains("g.svg"),
        "{body}"
    );
}

#[test]
fn unreadable_inputs_stop_with_rc1() {
    let dir = tempfile::tempdir().unwrap();
    let sp = dir.path().join("sp.md");
    std::fs::write(&sp, "---\nslug: demo\n---\n").unwrap();
    let bad = dir.path().join("bad.json");
    std::fs::write(&bad, "not json").unwrap();
    let missing = dir.path().join("missing");
    let (sp, bad, missing) = (
        sp.to_str().unwrap(),
        bad.to_str().unwrap(),
        missing.to_str().unwrap(),
    );
    for args in [
        vec![missing],
        vec![sp, "--veredicto", bad],
        vec![sp, "--veredicto", missing],
        vec![sp, "--auditoria", missing],
    ] {
        let args: Vec<String> = args.into_iter().map(str::to_string).collect();
        let (out, err, rc) = kf_pr::run(&args);
        assert_eq!((out.as_str(), rc), ("", 1), "{args:?} {err}");
        assert!(err.starts_with("ERRO: "), "{err}");
    }
}
