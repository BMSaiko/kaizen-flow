#![cfg(test)]
#![cfg(unix)]

use kf_orq::release::run_cli;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CL: &str = "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n\n- velho\n";
const CL_ENTRADAS: &str =
    "# Changelog\n\n## [Unreleased]\n\n### Added\n- coisa\n\n## [1.0.0] - 2026-01-01\n\n- velho\n";

struct Opts {
    changelog: &'static str,
    tag: bool,
}

fn git(repo: &Path, args: &[&str]) {
    let s = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(s.status.success(), "git {args:?}: {s:?}");
}

fn repo(base: &Path, commits: &[(&str, &str)], o: &Opts) -> PathBuf {
    let origin = base.join("r-o.git");
    let repo = base.join("r");
    let init = |args: &[&str]| {
        assert!(Command::new("git").args(args).status().unwrap().success());
    };
    init(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        origin.to_str().unwrap(),
    ]);
    init(&["init", "-q", "-b", "main", repo.to_str().unwrap()]);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    fs::write(
        repo.join("package.json"),
        "{\n  \"name\": \"x\",\n  \"version\": \"1.0.0\"\n}\n",
    )
    .unwrap();
    fs::write(repo.join("CHANGELOG.md"), o.changelog).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "chore: init"]);
    if o.tag {
        git(&repo, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    }
    for (i, (assunto, corpo)) in commits.iter().enumerate() {
        fs::write(repo.join(format!("f{i}.txt")), assunto).unwrap();
        git(&repo, &["add", "."]);
        let msg = if corpo.is_empty() {
            assunto.to_string()
        } else {
            format!("{assunto}\n\n{corpo}")
        };
        git(&repo, &["commit", "-q", "-m", &msg]);
    }
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    repo
}

fn run(base: &Path, repo: &Path, args: &[&str]) -> (i32, String) {
    let mut v: Vec<String> = vec![args[0].into(), "--repo".into(), repo.display().to_string()];
    v.extend(args[1..].iter().map(|s| s.to_string()));
    let (out, _, rc) = run_cli(&v);
    (rc, out.replace(&base.display().to_string(), "<B>"))
}

fn commit_pronto(repo: &Path) {
    let pkg = repo.join("package.json");
    fs::write(
        &pkg,
        fs::read_to_string(&pkg).unwrap().replace("1.0.0", "1.0.1"),
    )
    .unwrap();
    fs::write(
        repo.join("CHANGELOG.md"),
        CL.replace("## [1.0.0]", "## [1.0.1] - d\n\n- n\n\n## [1.0.0]"),
    )
    .unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "chore: release v1.0.1"]);
    git(repo, &["push", "-q", "origin", "main"]);
}

#[test]
fn release_golden_do_python_removido() {
    let root = kf_test::scratch(&format!("kf-release-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let gh = bin.join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\n[ -n \"$KF_PROBE\" ] && exit 0\n[ -f '{}/gh-falha' ] && {{ echo boom >&2; exit 1; }}\necho https://github.com/a/b/pull/9\n",
            root.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    kf_test::wait_until_executable(&gh);
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    std::env::set_var("PATH", path);
    std::env::set_var("GIT_AUTHOR_NAME", "t");
    std::env::set_var("GIT_AUTHOR_EMAIL", "t@t");
    std::env::set_var("GIT_COMMITTER_NAME", "t");
    std::env::set_var("GIT_COMMITTER_EMAIL", "t@t");
    std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
    std::env::set_var("GIT_CONFIG_SYSTEM", "/dev/null");

    let golden: Value = serde_json::from_str(include_str!("fixtures/release_golden.json")).unwrap();
    let mut n = 0;
    let mut caso = |nome: &str,
                    commits: &[(&str, &str)],
                    o: Opts,
                    args: &[&str],
                    preparar: &dyn Fn(&Path, &Path)| {
        n += 1;
        let base = root.join(format!("c{n}"));
        fs::create_dir_all(&base).unwrap();
        let r = repo(&base, commits, &o);
        preparar(&r, &base);
        let (rc, out) = run(&base, &r, args);
        let esperado = &golden[nome];
        assert_eq!(esperado[0].as_i64().unwrap() as i32, rc, "{nome} rc");
        assert_eq!(esperado[1].as_str().unwrap(), out, "{nome} stdout");
    };
    let nada = |_: &Path, _: &Path| {};
    let std_o = || Opts {
        changelog: CL,
        tag: true,
    };
    let fix = [("fix: a", "")];
    let feat = [("fix: a", ""), ("feat(x): b", "")];
    let plan = ["plan", "--data", "2026-02-02"];

    caso("plan_nada", &[("docs: x", "")], std_o(), &plan, &nada);
    caso("plan_fix", &fix, std_o(), &plan, &nada);
    caso("plan_feat", &feat, std_o(), &plan, &nada);
    caso("plan_breaking", &[("feat!: c", "")], std_o(), &plan, &nada);
    caso(
        "plan_breaking-corpo",
        &[("docs: x", "BREAKING CHANGE: y")],
        std_o(),
        &plan,
        &nada,
    );
    caso(
        "plan_entradas",
        &feat,
        Opts {
            changelog: CL_ENTRADAS,
            tag: true,
        },
        &plan,
        &nada,
    );
    caso(
        "plan_sem-unreleased",
        &fix,
        Opts {
            changelog: "# C\n\n## [1.0.0] - x\n",
            tag: true,
        },
        &plan,
        &nada,
    );
    caso(
        "plan_sem-tag",
        &fix,
        Opts {
            changelog: CL,
            tag: false,
        },
        &plan,
        &nada,
    );
    caso(
        "plan_so-docs-vazio",
        &[("feat: z", "")],
        Opts {
            changelog: "# C\n\n## [Unreleased]\n",
            tag: true,
        },
        &plan,
        &nada,
    );
    caso(
        "prepare_ok",
        &feat,
        std_o(),
        &[
            "prepare",
            "--data",
            "2026-02-02",
            "--gate",
            "true",
            "--gate",
            "echo ola",
        ],
        &nada,
    );
    caso(
        "prepare_vermelho",
        &fix,
        std_o(),
        &[
            "prepare",
            "--data",
            "2026-02-02",
            "--gate",
            "true",
            "--gate",
            "false",
        ],
        &nada,
    );
    caso(
        "prepare_gh",
        &fix,
        std_o(),
        &["prepare", "--data", "2026-02-02", "--gate", "true"],
        &|_, _| fs::write(root.join("gh-falha"), "").unwrap(),
    );
    fs::remove_file(root.join("gh-falha")).unwrap();
    caso("prepare_suja", &fix, std_o(), &["prepare"], &|r, _| {
        fs::write(r.join("sujo.txt"), "x").unwrap()
    });
    caso(
        "prepare_nada",
        &[("docs: x", "")],
        std_o(),
        &["prepare"],
        &nada,
    );
    caso("publish_sem_confirmo", &fix, std_o(), &["publish"], &nada);
    caso(
        "publish_ok",
        &fix,
        std_o(),
        &["publish", "--confirmo"],
        &|r, _| commit_pronto(r),
    );
    caso(
        "publish_tag_existe",
        &fix,
        std_o(),
        &["publish", "--confirmo"],
        &nada,
    );
    caso(
        "publish_outro_ramo",
        &fix,
        std_o(),
        &["publish", "--confirmo"],
        &|r, _| git(r, &["switch", "-q", "-c", "outro"]),
    );

    for args in [vec!["xpto"], vec![], vec!["plan", "--nada"]] {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        assert_eq!(run_cli(&a).2, 2, "{args:?}");
    }
}
