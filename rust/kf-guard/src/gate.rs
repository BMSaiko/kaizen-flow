use crate::push_guard::{base_branch, gate_commands, git_out, repo_info, seal_path};
use std::process::Command;

pub fn run(args: &[String]) -> (String, String, i32) {
    if !args.iter().any(|a| a == "--full") {
        return (
            String::new(),
            "uso: kf gate --full [--repo <dir>]\n".into(),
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
    let remote_base = format!("origin/{base}");
    let fetch = Command::new("git")
        .arg("-C")
        .arg(&info.toplevel)
        .args(["fetch", "--quiet", "origin", &base])
        .output();
    if !fetch.map(|o| o.status.success()).unwrap_or(false) {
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
    if !integrated {
        return (
            String::new(),
            format!("gate: {remote_base} não é ancestral de HEAD: integra a base primeiro\n"),
            1,
        );
    }
    let commands = gate_commands(&info.toplevel);
    if commands.is_empty() {
        return (
            String::new(),
            "gate: sem `gate.full` em kaizen.config.json\n".into(),
            1,
        );
    }
    let mut out = String::new();
    for cmd in &commands {
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(&info.toplevel)
            .status();
        let rc = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        out.push_str(&format!("rc={rc} {cmd}\n"));
        if rc != 0 {
            return (out, format!("gate: falhou `{cmd}` (rc {rc})\n"), 1);
        }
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
