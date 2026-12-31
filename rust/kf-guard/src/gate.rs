use crate::push_guard::{
    base_branch, docs_check_cmd, gate_commands, git_out, repo_info, seal_path,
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

pub fn run_with_cache(args: &[String], cache: &Path) -> (String, String, i32) {
    if args.iter().any(|a| a == "--mutate") {
        return crate::mutate::run(args);
    }
    if !args.iter().any(|a| a == "--full") {
        return (
            String::new(),
            "uso: kf gate --full [--repo <dir>] | kf gate --mutate <sp> [--budget <s>] [--json]\n"
                .into(),
            64,
        );
    }
    let repo = args
        .iter()
        .position(|a| a == "--repo")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| ".".into());
    let Some(info) = repo_info(&repo) else {
        return (
            String::new(),
            format!("gate: {repo} não é um repo git\n"),
            4,
        );
    };
    let base = base_branch(&info.toplevel);
    let has_origin = git_out(&info.toplevel, &["remote"])
        .is_none_or(|names| names.lines().any(|n| n.trim() == "origin"));
    let remote_base = if has_origin {
        format!("origin/{base}")
    } else {
        base.clone()
    };
    let unborn = git_out(&info.toplevel, &["rev-list", "-n", "1", "--all"])
        .is_some_and(|commits| commits.is_empty());
    let fetched = unborn
        || !has_origin
        || Command::new("git")
            .arg("-C")
            .arg(&info.toplevel)
            .args(["fetch", "--quiet", "origin", &base])
            .output()
            .is_ok_and(|o| o.status.success());
    if !fetched {
        return (
            String::new(),
            format!("gate: git fetch origin {base} falhou\n"),
            1,
        );
    }
    let integrated = Command::new("git")
        .arg("-C")
        .arg(&info.toplevel)
        .args(["merge-base", "--is-ancestor", &remote_base, "HEAD"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let no_base = !has_origin
        && git_out(
            &info.toplevel,
            &["rev-parse", "--verify", "-q", &remote_base],
        )
        .is_none();
    if !integrated && !unborn && !no_base {
        return (
            String::new(),
            format!("gate: {remote_base} não é ancestral de HEAD: integra a base primeiro\n"),
            1,
        );
    }
    let mirror = crate::mirror::skills_mirror_diff(std::path::Path::new(&info.toplevel));
    if !mirror.is_empty() {
        return (
            String::new(),
            format!(
                "gate: espelho core/skills -> .claude/skills diverge: {} (o espelho é renderizado: corre `kf guard mirror`; `kf link --apply` é só para projetos consumidores)\n",
                mirror.join(", ")
            ),
            1,
        );
    }
    let mut commands = gate_commands(&info.toplevel);
    if let Some(cmd) = docs_check_cmd(&info.toplevel) {
        commands.push(cmd);
    }
    if commands.is_empty() {
        return (
            String::new(),
            "gate: sem `gate.full` em kaizen.config.json\n".into(),
            1,
        );
    }
    let tmp = GateTmp::new();
    let mut out = String::new();
    for cmd in &commands {
        let gate = RunGate::new(cmd, &info.toplevel, 0);
        let digest = input_hash(&gate);
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(&info.toplevel)
            .env("TMPDIR", &tmp.0)
            .env_remove("KF_SLUG")
            .status();
        let rc = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        remember(cache, &gate, digest, rc == 0);
        out.push_str(&format!("rc={rc} {cmd}\n"));
        if rc != 0 {
            return (out, format!("gate: falhou `{cmd}` (rc {rc})\n"), 1);
        }
    }
    if unborn {
        out.push_str("sem commits ainda: sem selo\n");
        return (out, String::new(), 0);
    }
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
