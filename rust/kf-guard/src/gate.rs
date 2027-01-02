use crate::push_guard::{
    base_branch, docs_check_cmd, gate_commands, git_out, repo_info, seal_path, RepoInfo,
};
use kf_sp::sp_gates::{default_cache_path, input_hash, remember, RunGate};
use std::path::Path;
use std::process::Command;

struct GateTmp(std::path::PathBuf);

impl GateTmp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("kf-gate-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        GateTmp(dir)
    }
}

impl Drop for GateTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    run_with_cache(args, &default_cache_path())
}

type Outcome = (String, String, i32);

fn refused(err: String, rc: i32) -> Outcome {
    (String::new(), err, rc)
}

fn check_base_integrated(toplevel: &str) -> Result<bool, Outcome> {
    let base = base_branch(toplevel);
    let has_origin = git_out(toplevel, &["remote"])
        .is_none_or(|names| names.lines().any(|n| n.trim() == "origin"));
    let remote_base = if has_origin {
        format!("origin/{base}")
    } else {
        base.clone()
    };
    let unborn = git_out(toplevel, &["rev-list", "-n", "1", "--all"])
        .is_some_and(|commits| commits.is_empty());
    let fetched = unborn
        || !has_origin
        || kf_git::command_in(toplevel)
            .args(["fetch", "--quiet", "origin", &base])
            .output()
            .is_ok_and(|o| o.status.success());
    if !fetched {
        return Err(refused(
            format!("gate: git fetch origin {base} falhou\n"),
            1,
        ));
    }
    let integrated = kf_git::command_in(toplevel)
        .args(["merge-base", "--is-ancestor", &remote_base, "HEAD"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let no_base =
        !has_origin && git_out(toplevel, &["rev-parse", "--verify", "-q", &remote_base]).is_none();
    if !integrated && !unborn && !no_base {
        return Err(refused(
            format!("gate: {remote_base} não é ancestral de HEAD: integra a base primeiro\n"),
            1,
        ));
    }
    Ok(unborn)
}

fn check_bug_rules(toplevel: &str) -> Result<(), Outcome> {
    let base = base_branch(toplevel);
    let remote = format!("origin/{base}");
    let known = git_out(toplevel, &["rev-parse", "--verify", "-q", &remote]).is_some();
    let base = if known { remote } else { base };
    if git_out(toplevel, &["rev-parse", "--verify", "-q", &base]).is_none() {
        return Ok(());
    }
    crate::bug_rules::check_range(toplevel, &base)
        .map_err(|text| refused(format!("gate: {text}\n"), 1))
}

fn configured_commands(toplevel: &str) -> Result<Vec<String>, Outcome> {
    let mirror = crate::mirror::skills_mirror_diff(Path::new(toplevel));
    if !mirror.is_empty() {
        return Err(refused(
            format!(
                "gate: espelho core/skills -> .claude/skills diverge: {} (o espelho é renderizado: corre `kf guard mirror`; `kf link --apply` é só para projetos consumidores)\n",
                mirror.join(", ")
            ),
            1,
        ));
    }
    let mut commands = gate_commands(toplevel);
    if let Some(cmd) = docs_check_cmd(toplevel) {
        commands.push(cmd);
    }
    if commands.is_empty() {
        return Err(refused(
            "gate: sem `gate.full` em kaizen.config.json\n".into(),
            1,
        ));
    }
    Ok(commands)
}

fn run_commands(commands: &[String], toplevel: &str, cache: &Path) -> Result<String, Outcome> {
    let tmp = GateTmp::new();
    let mut out = String::new();
    for cmd in commands {
        let gate = RunGate::new(cmd, toplevel, 0);
        let digest = input_hash(&gate);
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(toplevel)
            .env("TMPDIR", &tmp.0)
            .env_remove("KF_SLUG")
            .status();
        let rc = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        remember(cache, &gate, digest, rc == 0);
        out.push_str(&format!("rc={rc} {cmd}\n"));
        if rc != 0 {
            return Err((out, format!("gate: falhou `{cmd}` (rc {rc})\n"), 1));
        }
    }
    Ok(out)
}

fn seal(info: &RepoInfo, mut out: String) -> Outcome {
    let dirty = git_out(
        &info.toplevel,
        &["status", "--porcelain", "--untracked-files=no"],
    )
    .map(|s| !s.is_empty())
    .unwrap_or(true);
    if dirty {
        return (
            out,
            "gate: árvore com alterações por comitar: sem selo\n".into(),
            1,
        );
    }
    let Some(head) = git_out(&info.toplevel, &["rev-parse", "HEAD"]) else {
        return (out, "gate: HEAD ilegível\n".into(), 4);
    };
    if std::fs::write(seal_path(&info.git_dir), format!("{head}\n")).is_err() {
        return (out, "gate: não consegui escrever o selo\n".into(), 4);
    }
    out.push_str(&format!("selo {head}\n"));
    (out, String::new(), 0)
}

fn full_gate(repo: &str, cache: &Path) -> Result<Outcome, Outcome> {
    let Some(info) = repo_info(repo) else {
        return Err(refused(format!("gate: {repo} não é um repo git\n"), 4));
    };
    let unborn = check_base_integrated(&info.toplevel)?;
    let commands = configured_commands(&info.toplevel)?;
    if !unborn {
        check_bug_rules(&info.toplevel)?;
    }
    let mut out = run_commands(&commands, &info.toplevel, cache)?;
    if unborn {
        out.push_str("sem commits ainda: sem selo\n");
        return Ok((out, String::new(), 0));
    }
    Ok(seal(&info, out))
}

pub fn run_with_cache(args: &[String], cache: &Path) -> (String, String, i32) {
    if args.iter().any(|a| a == "--mutate") {
        return crate::mutate::run(args);
    }
    if !args.iter().any(|a| a == "--full") {
        return refused(
            "uso: kf gate --full [--repo <dir>] | kf gate --mutate <sp> [--budget <s>] [--json]\n"
                .into(),
            64,
        );
    }
    let repo = args
        .iter()
        .position(|a| a == "--repo")
        .and_then(|i| args.get(i + 1))
        .map_or(".", String::as_str);
    full_gate(repo, cache).unwrap_or_else(|refusal| refusal)
}

#[cfg(test)]
mod tmp_tests {
    use super::GateTmp;

    #[test]
    fn gate_tmp_is_removed_on_drop() {
        let path = {
            let t = GateTmp::new();
            std::fs::write(t.0.join("leak"), "x").unwrap();
            assert!(t.0.join("leak").exists());
            t.0.clone()
        };
        assert!(!path.exists());
    }
}
