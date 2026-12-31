#![cfg(test)]
#![cfg(unix)]

use kf_orq::release::run_cli;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const CL: &str = "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n\n- velho\n";
const CL_ENTRADAS: &str =
    "# Changelog\n\n## [Unreleased]\n\n### Added\n- coisa\n\n## [1.0.0] - 2026-01-01\n\n- velho\n";

struct Opts {
    changelog: &'static str,
    tag: bool,
}

fn repo(base: &Path, commits: &[(&str, &str)], o: &Opts) -> PathBuf {
    let origin = base.join("r-o.git");
    let repo = base.join("r");
    let init = |args: &[&str]| {
        assert!(kf_test::git_command()
            .args(args)
            .status()
            .unwrap()
            .success());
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
    kf_test::git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    fs::write(
        repo.join("package.json"),
        "{\n  \"name\": \"x\",\n  \"version\": \"1.0.0\"\n}\n",
    )
    .unwrap();
    fs::write(repo.join("CHANGELOG.md"), o.changelog).unwrap();
    kf_test::git(&repo, &["add", "."]);
    kf_test::git(&repo, &["commit", "-q", "-m", "chore: init"]);
    if o.tag {
        kf_test::git(&repo, &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    }
    for (i, (assunto, corpo)) in commits.iter().enumerate() {
        fs::write(repo.join(format!("f{i}.txt")), assunto).unwrap();
        kf_test::git(&repo, &["add", "."]);
        let msg = if corpo.is_empty() {
            assunto.to_string()
        } else {
            format!("{assunto}\n\n{corpo}")
        };
        kf_test::git(&repo, &["commit", "-q", "-m", &msg]);
    }
    kf_test::git(&repo, &["push", "-q", "-u", "origin", "main"]);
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
    kf_test::git(repo, &["add", "."]);
    kf_test::git(repo, &["commit", "-q", "-m", "chore: release v1.0.1"]);
    kf_test::git(repo, &["push", "-q", "origin", "main"]);
}

#[test]
fn release_golden_do_python_removido() {
    let root = fake_release_environment();
    let golden: Value = serde_json::from_str(include_str!("fixtures/release_golden.json")).unwrap();
    let mut suite = Suite {
        root,
        golden,
        count: 0,
    };
    plan_cases(&mut suite);
    prepare_cases(&mut suite);
    publish_cases(&mut suite);

    for args in [vec!["xpto"], vec![], vec!["plan", "--nada"]] {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        assert_eq!(run_cli(&a).2, 2, "{args:?}");
    }
}

fn fake_release_environment() -> std::path::PathBuf {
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
    root
}

const FIX: [(&str, &str); 1] = [("fix: a", "")];
const FEAT: [(&str, &str); 2] = [("fix: a", ""), ("feat(x): b", "")];
const PLAN: [&str; 3] = ["plan", "--data", "2026-02-02"];

fn std_opts() -> Opts {
    Opts {
        changelog: CL,
        tag: true,
    }
}

fn untouched(_: &Path, _: &Path) {}

struct Suite {
    root: std::path::PathBuf,
    golden: Value,
    count: u32,
}

impl Suite {
    fn caso(
        &mut self,
        nome: &str,
        commits: &[(&str, &str)],
        o: Opts,
        args: &[&str],
        preparar: &dyn Fn(&Path, &Path),
    ) {
        self.count += 1;
        let base = self.root.join(format!("c{}", self.count));
        fs::create_dir_all(&base).unwrap();
        let r = repo(&base, commits, &o);
        preparar(&r, &base);
        let (rc, out) = run(&base, &r, args);
        let esperado = &self.golden[nome];
        assert_eq!(esperado[0].as_i64().unwrap() as i32, rc, "{nome} rc");
        assert_eq!(esperado[1].as_str().unwrap(), out, "{nome} stdout");
    }
}

fn plan_cases(suite: &mut Suite) {
    suite.caso(
        "plan_nada",
        &[("docs: x", "")],
        std_opts(),
        &PLAN,
        &untouched,
    );
    suite.caso("plan_fix", &FIX, std_opts(), &PLAN, &untouched);
    suite.caso("plan_feat", &FEAT, std_opts(), &PLAN, &untouched);
    suite.caso(
        "plan_breaking",
        &[("feat!: c", "")],
        std_opts(),
        &PLAN,
        &untouched,
    );
    suite.caso(
        "plan_breaking-corpo",
        &[("docs: x", "BREAKING CHANGE: y")],
        std_opts(),
        &PLAN,
        &untouched,
    );
    suite.caso(
        "plan_entradas",
        &FEAT,
        Opts {
            changelog: CL_ENTRADAS,
            tag: true,
        },
        &PLAN,
        &untouched,
    );
    suite.caso(
        "plan_sem-unreleased",
        &FIX,
        Opts {
            changelog: "# C\n\n## [1.0.0] - x\n",
            tag: true,
        },
        &PLAN,
        &untouched,
    );
    suite.caso(
        "plan_sem-tag",
        &FIX,
        Opts {
            changelog: CL,
            tag: false,
        },
        &PLAN,
        &untouched,
    );
    suite.caso(
        "plan_so-docs-vazio",
        &[("feat: z", "")],
        Opts {
            changelog: "# C\n\n## [Unreleased]\n",
            tag: true,
        },
        &PLAN,
        &untouched,
    );
}

fn prepare_cases(suite: &mut Suite) {
    let gh_failure = suite.root.join("gh-falha");
    suite.caso(
        "prepare_ok",
        &FEAT,
        std_opts(),
        &[
            "prepare",
            "--data",
            "2026-02-02",
            "--gate",
            "true",
            "--gate",
            "echo ola",
        ],
        &untouched,
    );
    suite.caso(
        "prepare_vermelho",
        &FIX,
        std_opts(),
        &[
            "prepare",
            "--data",
            "2026-02-02",
            "--gate",
            "true",
            "--gate",
            "false",
        ],
        &untouched,
    );
    suite.caso(
        "prepare_gh",
        &FIX,
        std_opts(),
        &["prepare", "--data", "2026-02-02", "--gate", "true"],
        &|_, _| fs::write(&gh_failure, "").unwrap(),
    );
    fs::remove_file(gh_failure).unwrap();
    suite.caso("prepare_suja", &FIX, std_opts(), &["prepare"], &|r, _| {
        fs::write(r.join("sujo.txt"), "x").unwrap()
    });
    suite.caso(
        "prepare_nada",
        &[("docs: x", "")],
        std_opts(),
        &["prepare"],
        &untouched,
    );
}

fn publish_cases(suite: &mut Suite) {
    suite.caso(
        "publish_sem_confirmo",
        &FIX,
        std_opts(),
        &["publish"],
        &untouched,
    );
    suite.caso(
        "publish_ok",
        &FIX,
        std_opts(),
        &["publish", "--confirmo"],
        &|r, _| commit_pronto(r),
    );
    suite.caso(
        "publish_tag_existe",
        &FIX,
        std_opts(),
        &["publish", "--confirmo"],
        &untouched,
    );
    suite.caso(
        "publish_outro_ramo",
        &FIX,
        std_opts(),
        &["publish", "--confirmo"],
        &|r, _| {
            kf_test::git(r, &["switch", "-q", "-c", "outro"]);
        },
    );
}
