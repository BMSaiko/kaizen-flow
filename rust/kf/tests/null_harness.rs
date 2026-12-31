#![cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SLUG: &str = "demo-null-2026-12-22";
const DATE: &str = "2026-12-22";

struct Harness {
    base: tempfile::TempDir,
    vars: Vec<(&'static str, String)>,
    log: Vec<String>,
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl Harness {
    fn new(vars: Vec<(&'static str, String)>) -> Self {
        let base = tempfile::tempdir().unwrap();
        for name in ["vault", "repo"] {
            let dir = base.path().join(name);
            fs::create_dir_all(&dir).unwrap();
            git(&dir, &["init", "-q", "-b", "master"]);
            write(&dir.join(".gitignore"), ".kaizen/\n");
            git(&dir, &["add", "."]);
            git(&dir, &["commit", "-q", "-m", "seed"]);
        }
        fs::create_dir_all(base.path().join("home")).unwrap();
        fs::create_dir_all(base.path().join("sps/demo/TODO")).unwrap();
        let queue = base.path().join("queue/q1");
        write(
            &queue.join("fila.json"),
            r#"{"fila": "q1", "criada": "2026-12-22T09:00:00"}"#,
        );
        write(
            &queue.join(format!("{SLUG}.json")),
            &format!(
                r#"{{"slug": "{SLUG}", "estado": "pendente", "inicio": null, "pergunta": null}}"#
            ),
        );
        Harness {
            base,
            vars,
            log: Vec::new(),
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.path().join(rel)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
        c.args(args)
            .current_dir(self.path("repo"))
            .env_clear()
            .env(
                "KF_ERRLOG",
                concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
            )
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.path("home"))
            .env("KF_SP_ROOT", self.path("sps"))
            .env("SB_CODE_ROOT", self.path("code"))
            .env("KF_QUESTION_DIR", self.path("questions"))
            .env("SB_LOOPS_DIR", self.path("loops"))
            .env("SP_FILA_ROOT", self.path("queue"))
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t");
        for (k, v) in &self.vars {
            c.env(k, v);
        }
        c
    }

    fn kf(&mut self, args: &[&str], expected: i32) -> String {
        let out = self.command(args).output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let rc = out.status.code().unwrap_or(-1);
        assert_eq!(rc, expected, "kf {args:?}: {text}");
        self.log.push(format!("{} rc={rc}", args[0]));
        text
    }

    fn sp_file(&self, state: &str) -> PathBuf {
        self.path(&format!("sps/demo/{state}/{SLUG}.md"))
    }
}

fn scenario(vars: Vec<(&'static str, String)>) -> Vec<String> {
    let mut h = Harness::new(vars);
    let vault = h.path("vault").to_string_lossy().into_owned();

    h.kf(
        &[
            "sp-new",
            "--project",
            "demo",
            "--slug",
            "null",
            "--ficheiros",
            "8",
            "--horas",
            "16",
            "--gate",
            "true",
            "--decisao",
            "null harness",
            "--root",
            &vault,
            "--date",
            DATE,
        ],
        0,
    );
    h.kf(&["sp-move", SLUG, "--start", "--root", &vault], 0);

    write(
        &h.path(&format!(
            "repo/knowledge/projects/demo/plans/_approved/_PLAN_{SLUG}.md"
        )),
        &format!("# Plan {SLUG}\n\n## Cortes\n- nenhum: demo\n"),
    );
    for phase in ["entender/dr", "plano/dp", "fazer/p1"] {
        h.kf(&["sp-journal", "passo", phase, "--slug", SLUG], 0);
    }
    let asked = h.kf(
        &[
            "perguntar",
            "--pergunta",
            "Avançar?",
            "--opcao",
            "Sim",
            "--opcao",
            "Não",
        ],
        0,
    );
    assert!(asked.contains("kf resposta"), "{asked}");
    h.kf(&["resposta", "Sim"], 0);

    let guarded = h.kf(&["guard", "check", "--only", "worktree"], 0);
    h.log.push(format!("guard output {}", guarded.trim().len()));
    h.kf(&["painel", "vivo", "--slug", SLUG], 0);
    let context = h.kf(
        &["context-guard", "--tokens", "120000", "--limit", "100000"],
        0,
    );
    assert!(context.contains("limite"), "{context}");
    h.log.push(format!("context {}", context.trim()));

    let body = h.path("handoff-body.md");
    write(
        &body,
        "Objetivo: null cycle\nPróximo passo: kf sp-journal estado\n",
    );
    let written = h.kf(
        &[
            "handoff",
            "--write",
            "--slug",
            "null",
            "--file",
            &body.to_string_lossy(),
        ],
        0,
    );
    let note = written
        .lines()
        .find_map(|l| l.split_whitespace().find(|w| w.ends_with(".md")))
        .unwrap_or_else(|| panic!("no handoff path in {written}"))
        .to_string();
    let consumed = h.kf(&["handoff", "--consume", &note], 0);
    assert!(consumed.contains("Próximo passo"), "{consumed}");

    h.vars.retain(|(k, _)| !k.ends_with("SESSION_ID"));
    let state = h.kf(&["sp-journal", "estado", "--slug", SLUG], 0);
    assert!(state.contains("fazer/p1"), "{state}");
    h.kf(&["sp-journal", "passo", "fazer/p1", "--slug", SLUG], 0);
    h.kf(&["sp-gates", SLUG], 0);
    for phase in ["verificar/gates", "verificar/review", "ship/merge"] {
        h.kf(&["sp-journal", "fim", "--slug", SLUG], 0);
        h.kf(&["sp-journal", "passo", phase, "--slug", SLUG], 0);
    }
    h.kf(&["sp-journal", "fim", "--slug", SLUG], 0);
    h.kf(&["fase-check", "--slug", SLUG], 0);

    let doing = h.sp_file("Doing");
    let mut text = fs::read_to_string(&doing).unwrap();
    text.push_str("\n## Report\ndone\n\n## Docs\nDocs: skip — demo\n\n## Prova de done\n- gate true\n\n## Reflect\nReflect fazer: no gaps\n");
    fs::write(&doing, text).unwrap();
    h.kf(&["sp-fechar", SLUG], 0);
    assert!(h.sp_file("Done").is_file());
    assert!(!h.path("home/.claude/settings.json").exists());
    h.log
}

#[test]
fn null_harness_runs_a_full_sp_cycle_and_resumes_cold() {
    let log = scenario(Vec::new());
    assert!(log.iter().any(|l| l == "sp-fechar rc=0"), "{log:#?}");
}

#[test]
fn simulated_claude_and_pi_adapters_give_the_same_results() {
    let claude = scenario(vec![
        ("CLAUDE_CODE_SESSION_ID", "sim-session".into()),
        ("CLAUDE_PID", std::process::id().to_string()),
    ]);
    let pi = scenario(vec![
        ("PI_SESSION_ID", "sim-session".into()),
        ("KF_HARNESS_PID", std::process::id().to_string()),
    ]);
    assert_eq!(claude, pi);
}
