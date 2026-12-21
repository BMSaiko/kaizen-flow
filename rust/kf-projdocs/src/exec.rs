use crate::bench::measure;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

type Res<T> = Result<T, String>;

fn config_modelos() -> PathBuf {
    kf_wt::root::vault_root()
        .join(".claude")
        .join("modelos.json")
}

fn sub_agente_model(cfg: &Path) -> Res<String> {
    let data = kf_modelos::load(cfg)?;
    let p = kf_modelos::papel(&data, "sub-agente")?;
    p.get("model")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("papel 'sub-agente' sem model em {}", cfg.display()))
}
const USAGE_EXEC: &str = "usage: kf docs-bench exec --task ID --arm A|B --out DIR [--dry-run]\n";
const ALLOWED: &str = "Bash(cargo:*) Bash(npm:*) Bash(npx:*) Bash(kf:*) Bash(git status:*) Bash(git diff:*) Bash(ls:*) Bash(cd:*) Bash(cat:*) Bash(head:*) Bash(tail:*) Bash(sed:*) Bash(grep:*) Bash(find:*) Bash(node:*)";

struct Task {
    id: &'static str,
    repo: &'static str,
    commit: &'static str,
    prompt: &'static str,
    gate: &'static str,
    node_modules: bool,
}

const TASKS: [Task; 9] = [
    Task { id: "S1", repo: "shrike-fleet", commit: "852746a", prompt: "Extract the router construction into `fn app() -> axum::Router` in `src/lib.rs`, with a test that an unknown route returns 404.", gate: "cargo test -- --skip done_rows --skip every_row --skip map_is_not_empty", node_modules: false },
    Task { id: "S2", repo: "shrike-fleet", commit: "852746a", prompt: "Implement `GET /health` returning 200 with body `ok`, with an integration test, and make `main` bind to 127.0.0.1 only.", gate: "cargo test -- --skip done_rows --skip every_row --skip map_is_not_empty", node_modules: false },
    Task { id: "S3", repo: "shrike-fleet", commit: "852746a", prompt: "Write a Super Prompt in `out/sp.md` for the `POST /vessels` endpoint.", gate: "kf sp-validate out/sp.md", node_modules: false },
    Task { id: "F1", repo: "foodlister", commit: "43ca2d3", prompt: "Add a test that fails if any source file imports `lucide-react`.", gate: "npm test", node_modules: true },
    Task { id: "F2", repo: "foodlister", commit: "43ca2d3", prompt: "Add a route test that mocks one app module with all of its exports.", gate: "npm test", node_modules: true },
    Task { id: "F3", repo: "foodlister", commit: "43ca2d3", prompt: "Write a Super Prompt in `out/sp.md` for a small UI improvement, with `ui: sim`.", gate: "kf sp-validate out/sp.md", node_modules: true },
    Task { id: "K1", repo: "kaizen-flow", commit: "9a40ed9e", prompt: "Make the plain output of `kf docs-spec --nivel padrao` end with a line `total<TAB><N>` and update the tests.", gate: "cd rust && cargo test --no-fail-fast -- --skip project_docs --skip repo_catalog", node_modules: false },
    Task { id: "K2", repo: "kaizen-flow", commit: "9a40ed9e", prompt: "Add a `--count` flag to `kf docs-spec` that prints only the number of docs of the level, with a test.", gate: "cd rust && cargo test --no-fail-fast -- --skip project_docs --skip repo_catalog", node_modules: false },
    Task { id: "K3", repo: "kaizen-flow", commit: "9a40ed9e", prompt: "Write a Super Prompt in `out/sp.md` for a new listing subcommand.", gate: "kf sp-validate out/sp.md", node_modules: false },
];

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn fail(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("kf docs-bench exec: {msg}\n{USAGE_EXEC}"),
        2,
    )
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

fn prompt(task: &Task, arm: &str) -> String {
    let base = format!(
        "{} Work only inside the current directory; do not push, do not open pull requests, do not touch files outside it.",
        task.prompt
    );
    if arm == "B" {
        format!(
            "{base} Before editing, run `kf docs-for --repo . --task \"{}\" --inline`: its output holds the relevant project rules in full, so do not read other docs.",
            task.prompt
        )
    } else {
        base
    }
}

fn path_with_current_exe() -> String {
    let old = std::env::var("PATH").unwrap_or_default();
    match std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        Some(dir) => format!("{}:{old}", dir.display()),
        None => old,
    }
}

fn sh(dir: &Path, cmd: &str) -> i32 {
    Command::new("bash")
        .arg("-c")
        .arg(cmd)
        .current_dir(dir)
        .status()
        .map_or(127, |s| s.code().unwrap_or(1))
}

fn mangled(dir: &Path) -> String {
    dir.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

pub(crate) fn run_exec(args: &[String]) -> (String, String, i32) {
    let Some(task) = option(args, "--task").and_then(|id| TASKS.iter().find(|t| t.id == id)) else {
        return fail("--task must be one of S1 S2 S3 F1 F2 F3 K1 K2 K3");
    };
    let arm = match option(args, "--arm") {
        Some(a @ ("A" | "B")) => a,
        _ => return fail("--arm must be A or B"),
    };
    let Some(out) = option(args, "--out") else {
        return fail("--out needs a directory");
    };
    if args.iter().any(|a| a == "--dry-run") {
        return (format!("{}\n", prompt(task, arm)), String::new(), 0);
    }
    let model = match sub_agente_model(&config_modelos()) {
        Ok(m) => m,
        Err(e) => return fail(&format!("cannot resolve the sub-agente model: {e}")),
    };
    let code = home().join("Documents/code");
    let wt = home().join(format!("Documents/code-wt/bench-{}-{arm}", task.id));
    let repo = code.join(task.repo);
    let _ = std::fs::remove_dir_all(&wt);
    let _ = std::fs::create_dir_all(&wt);
    let export = sh(
        &repo,
        &format!("git archive {} | tar -x -C '{}'", task.commit, wt.display()),
    );
    if export != 0 {
        return fail("cannot export the pinned commit");
    }
    let init = sh(
        &wt,
        "git init -q && git add -A && git -c user.name=bench -c user.email=bench@localhost commit -q -m base",
    );
    if init != 0 {
        return fail("cannot initialise the isolated repo");
    }
    if task.node_modules {
        let _ = std::os::unix::fs::symlink(repo.join("node_modules"), wt.join("node_modules"));
    }
    if arm == "A" {
        for p in ["AGENTS.md", "CLAUDE.md", "docs"] {
            let _ = sh(&wt, &format!("rm -rf {p}"));
        }
    }
    let _ = std::fs::create_dir_all(wt.join("out"));
    let baseline = if task.gate.starts_with("kf sp-validate") {
        0
    } else {
        sh(&wt, task.gate)
    };
    let session = std::fs::read_to_string("/proc/sys/kernel/random/uuid")
        .unwrap_or_default()
        .trim()
        .to_string();
    let status = Command::new("claude")
        .args([
            "-p",
            &prompt(task, arm),
            "--model",
            &model,
            "--session-id",
            &session,
        ])
        .args([
            "--permission-mode",
            "acceptEdits",
            "--allowedTools",
            ALLOWED,
            "--output-format",
            "text",
        ])
        .current_dir(&wt)
        .env("PATH", path_with_current_exe())
        .status();
    let ran = status.is_ok_and(|s| s.success());
    let transcript = home().join(format!(".claude/projects/{}/{session}.jsonl", mangled(&wt)));
    let text = std::fs::read_to_string(&transcript).unwrap_or_default();
    let m = measure(&text);
    let gate = sh(&wt, task.gate);
    let gates_first: Value = if baseline == 0 && ran {
        json!(gate == 0)
    } else {
        Value::Null
    };
    let v = json!({
        "v": 1, "arm": arm, "task": task.id, "repo": task.repo, "model": model,
        "tool_calls": m.tool_calls, "reads_before_edit": m.reads_before_edit,
        "docs_reads": m.docs_reads, "tokens": m.tokens, "gates_first": gates_first,
        "baseline_rc": baseline, "gate_rc": gate, "agent_ok": ran,
        "transcript": transcript.to_string_lossy(),
    });
    let _ = std::fs::create_dir_all(out);
    let file = Path::new(out).join(format!("{}-{arm}.json", task.id));
    if let Err(e) = std::fs::write(&file, format!("{v}\n")) {
        return fail(&format!("cannot write {}: {e}", file.display()));
    }
    (
        format!("{}\n", file.display()),
        String::new(),
        if ran { 0 } else { 1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arm_b_prompt_routes_through_the_docs_commands() {
        let t = &TASKS[1];
        assert!(prompt(t, "B").contains("kf docs-for"));
        assert!(!prompt(t, "A").contains("kf docs-for"));
        assert!(prompt(t, "A").starts_with(t.prompt));
    }

    #[test]
    fn agent_path_starts_with_the_binary_under_test() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().to_string_lossy().to_string();
        assert!(path_with_current_exe().starts_with(&format!("{dir}:")));
    }

    #[test]
    fn dry_run_and_bad_args() {
        assert_eq!(
            run_exec(&a(&[
                "--task",
                "S2",
                "--arm",
                "A",
                "--out",
                "x",
                "--dry-run"
            ]))
            .2,
            0
        );
        assert_eq!(
            run_exec(&a(&["--task", "Z9", "--arm", "A", "--out", "x"])).2,
            2
        );
        assert_eq!(
            run_exec(&a(&["--task", "S1", "--arm", "C", "--out", "x"])).2,
            2
        );
        assert_eq!(run_exec(&a(&["--task", "S1", "--arm", "A"])).2, 2);
    }

    #[test]
    fn task_ids_are_unique_and_nine() {
        let mut ids: Vec<_> = TASKS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 9);
    }

    #[test]
    fn mangled_matches_the_project_dir_scheme() {
        assert_eq!(mangled(Path::new("/a/b_c")), "-a-b-c");
    }

    #[test]
    fn sub_agente_model_reads_the_role_from_config() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("modelos.json");
        std::fs::write(
            &cfg,
            r#"{"papeis": {"sub-agente": {"model": "claude-sonnet-5-5", "effort": "low"}}}"#,
        )
        .unwrap();
        assert_eq!(sub_agente_model(&cfg).unwrap(), "claude-sonnet-5-5");
    }

    #[test]
    fn sub_agente_model_errors_clearly_without_config_or_role() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("modelos.json");
        let e = sub_agente_model(&absent).unwrap_err();
        assert!(e.contains("config não encontrada"), "{e}");
        let cfg = dir.path().join("sem-papel.json");
        std::fs::write(&cfg, r#"{"papeis": {"revisor": {"model": "m"}}}"#).unwrap();
        let e = sub_agente_model(&cfg).unwrap_err();
        assert!(e.contains("sub-agente"), "{e}");
    }
}
