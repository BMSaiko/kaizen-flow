#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn scratch(tag: &str) -> PathBuf {
    kf_test::scratch(&format!("push-guard-{tag}"))
}

fn commit(dir: &Path, file: &str, msg: &str) {
    std::fs::write(dir.join(file), msg).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", msg]);
}

fn setup(tag: &str, base: &str, gate: bool) -> (PathBuf, PathBuf) {
    let root = scratch(tag);
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", base]);
    let work = root.join("work");
    git(&root, &["clone", "-q", origin.to_str().unwrap(), "work"]);
    git(&work, &["checkout", "-q", "-B", base]);
    let config = if gate {
        format!(r#"{{"desenvolvimento":{{"ramo_principal":"{base}"}},"gate":{{"full":["true"]}}}}"#)
    } else {
        format!(r#"{{"desenvolvimento":{{"ramo_principal":"{base}"}}}}"#)
    };
    std::fs::write(work.join("kaizen.config.json"), config).unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "-q", "-m", "init"]);
    git(&work, &["push", "-q", "-u", "origin", base]);
    (origin, work)
}

fn feature(work: &Path) {
    git(work, &["checkout", "-q", "-b", "agent/x"]);
    commit(work, "a.txt", "a");
}

fn seal(work: &Path) {
    let (_, err, rc) = kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        work.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 0, "{err}");
}

fn check(work: &Path, command: &str) -> Option<String> {
    kf_guard::push_guard::evaluate(command, work.to_str().unwrap())
}

#[test]
fn push_blocked_when_base_not_ancestor_of_head() {
    let (origin, work) = setup("base", "main", true);
    feature(&work);
    seal(&work);
    let other = scratch("other").join("w");
    git(
        other.parent().unwrap(),
        &["clone", "-q", origin.to_str().unwrap(), "w"],
    );
    commit(&other, "b.txt", "b");
    git(&other, &["push", "-q", "origin", "main"]);
    git(&work, &["fetch", "-q", "origin"]);
    let reason = check(&work, "git push -u origin agent/x").expect("blocked");
    assert!(reason.contains("origin/main"), "{reason}");
}

#[test]
fn push_blocked_without_gate_seal_and_after_new_commit() {
    let (_o, work) = setup("seal", "main", true);
    feature(&work);
    let reason = check(&work, "git push origin agent/x").expect("blocked");
    assert!(reason.contains("kf gate --full"), "{reason}");
    seal(&work);
    assert_eq!(check(&work, "git push origin agent/x"), None);
    commit(&work, "c.txt", "c");
    assert!(check(&work, "git push origin agent/x").is_some());
}

#[test]
fn push_allowed_without_gate_config_when_base_integrated() {
    let (_o, work) = setup("nogate", "master", false);
    feature(&work);
    assert_eq!(check(&work, "git push origin agent/x"), None);
}

#[test]
fn commit_on_base_branch_of_vault_blocked_outside_merge() {
    let (_o, work) = setup("vault", "master", false);
    std::fs::create_dir_all(work.join("knowledge")).unwrap();
    std::fs::write(work.join("AGENTS.md"), "x").unwrap();
    let reason = check(&work, "git commit -m x").expect("blocked");
    assert!(reason.contains("master"), "{reason}");
    assert!(check(&work, "git -C . commit -m x").is_some());
    assert_eq!(
        check(&work, "KF_ALLOW_MASTER_COMMIT=sp-move git commit -m x"),
        None
    );
    std::fs::write(
        work.join(".git/MERGE_HEAD"),
        "0000000000000000000000000000000000000000\n",
    )
    .unwrap();
    assert_eq!(check(&work, "git commit --no-edit"), None);
}

#[test]
fn commit_on_feature_branch_and_in_plain_repo_allowed() {
    let (_o, work) = setup("plain", "master", false);
    assert_eq!(check(&work, "git commit -m x"), None);
    std::fs::create_dir_all(work.join("knowledge")).unwrap();
    std::fs::write(work.join("AGENTS.md"), "x").unwrap();
    git(&work, &["checkout", "-q", "-b", "agent/y"]);
    assert_eq!(check(&work, "git commit -m x"), None);
}

fn make_vault(work: &Path) {
    std::fs::create_dir_all(work.join("knowledge")).unwrap();
    std::fs::write(work.join("AGENTS.md"), "x").unwrap();
}

#[test]
fn cd_and_chain_resolves_effective_cwd_for_commit() {
    let (_o, vault) = setup("cdv", "master", false);
    make_vault(&vault);
    let elsewhere = scratch("elsewhere");
    let v = vault.to_str().unwrap();
    let reason = check(&elsewhere, &format!("cd {v} && git commit -m x")).expect("blocked");
    assert!(reason.contains("master"), "{reason}");
    assert!(reason.contains("kf sb-worktree ensure"), "{reason}");
    let (_o2, plain) = setup("cdp", "master", false);
    assert_eq!(
        check(
            &vault,
            &format!("cd {} && git commit -m x", plain.display())
        ),
        None
    );
}

#[test]
fn cd_into_worktree_branch_passes_and_missing_dir_uses_event_cwd() {
    let (_o, vault) = setup("cdw", "master", false);
    make_vault(&vault);
    let wt = vault.parent().unwrap().join("wt");
    git(
        &vault,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/x",
            wt.to_str().unwrap(),
        ],
    );
    let w = wt.to_str().unwrap();
    assert_eq!(check(&vault, &format!("cd {w} && git commit -m x")), None);
    assert!(check(&vault, "cd /inexistente-kf && git commit -m x").is_some());
    assert!(check(&wt, "cd /inexistente-kf && git commit -m x").is_none());
}

#[test]
fn cd_with_variable_target_keeps_last_resolved_cwd() {
    let (_o, vault) = setup("cdvar", "master", false);
    make_vault(&vault);
    let (_o2, plain) = setup("cdvar2", "master", false);
    assert_eq!(
        check(
            &vault,
            &format!(
                "cd {} && WT=$(pwd) && cd $WT && git commit -m x",
                plain.display()
            )
        ),
        None
    );
    assert!(check(
        &plain,
        &format!(
            "cd {} && WT=$(pwd) && cd $WT && git commit -m x",
            vault.display()
        )
    )
    .is_some());
}

#[test]
fn missing_dir_after_resolved_cd_keeps_last_cwd_not_event_cwd() {
    let (_o, vault) = setup("cdmiss", "master", false);
    make_vault(&vault);
    let (_o2, plain) = setup("cdmiss2", "master", false);
    assert_eq!(
        check(
            &vault,
            &format!(
                "cd {} && cd /inexistente-kf && git commit -m x",
                plain.display()
            )
        ),
        None
    );
    assert!(check(&vault, "cd /inexistente-kf && git commit -m x").is_some());
}

#[test]
fn cd_with_chain_assigned_variable_resolves_target() {
    let (_o, vault) = setup("cdasg", "master", false);
    make_vault(&vault);
    let (_o2, plain) = setup("cdasg2", "master", false);
    assert_eq!(
        check(
            &vault,
            &format!("WT={} && cd $WT && git commit -m x", plain.display())
        ),
        None
    );
    assert!(check(
        &vault,
        &format!("WT={} && cd $OTHER && git commit -m x", plain.display())
    )
    .is_some());
}

#[test]
fn cd_outside_repo_then_git_dash_c_other_repo_passes() {
    let (_o, vault) = setup("cdc", "master", false);
    make_vault(&vault);
    let (_o2, other) = setup("cdc2", "master", false);
    let outside = scratch("outside");
    let cmd = format!(
        "cd {} && git -C {} commit -m x",
        outside.display(),
        other.display()
    );
    assert_eq!(check(&vault, &cmd), None);
}

#[test]
fn cd_with_semicolon_or_or_stays_blocked() {
    let (_o, work) = setup("cdsemi", "main", false);
    feature(&work);
    let dir = work.to_str().unwrap();
    let reason = check(&work, &format!("cd {dir}; git commit -m x")).expect("blocked");
    assert!(reason.contains("git -C"), "{reason}");
    assert!(
        reason.contains("`;`") && reason.contains("`||`"),
        "{reason}"
    );
    let or_reason = check(&work, &format!("cd {dir} || git push origin agent/x")).expect("blocked");
    assert!(or_reason.contains("`||`"), "{or_reason}");
    assert!(check(&work, &format!("cd {dir} && cd {dir} && git commit -m x")).is_none());
    assert!(check(&work, &format!("cd {dir} && cd {dir}; git commit -m x")).is_some());
    assert_eq!(check(&work, "cd /tmp && ls"), None);
    assert_eq!(check(&work, "echo cd && git status"), None);
}

#[test]
fn stale_remote_ref_is_synced_before_ancestor_check() {
    let (origin, work) = setup("stale", "main", true);
    feature(&work);
    seal(&work);
    let other = scratch("stale-other").join("w");
    git(
        other.parent().unwrap(),
        &["clone", "-q", origin.to_str().unwrap(), "w"],
    );
    commit(&other, "b.txt", "b");
    git(&other, &["push", "-q", "origin", "main"]);
    let reason = check(&work, "git push origin agent/x").expect("blocked after fetch");
    assert!(
        reason.contains("git fetch origin main && git merge origin/main"),
        "{reason}"
    );
}

#[test]
fn fetch_failure_warns_and_falls_back_to_local_ref() {
    let (origin, work) = setup("nofetch", "main", false);
    feature(&work);
    std::fs::rename(&origin, origin.with_extension("gone")).unwrap();
    let (reason, warnings) = kf_guard::push_guard::evaluate_with_warnings(
        "git push origin agent/x",
        work.to_str().unwrap(),
    );
    assert_eq!(reason, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("origin/main"), "{warnings:?}");
    let payload = format!(
        r#"{{"tool_name":"Bash","cwd":"{}","tool_input":{{"command":"git push origin agent/x"}}}}"#,
        work.display()
    );
    let (_, err, rc) = kf_guard::push_guard::run(payload.as_bytes());
    assert_eq!(rc, 0);
    assert!(err.contains("aviso"), "{err}");
}

#[test]
fn unrelated_commands_pass_without_touching_git() {
    assert_eq!(
        kf_guard::push_guard::evaluate("ls -la && git status", "/nonexistent"),
        None
    );
    assert_eq!(
        kf_guard::push_guard::evaluate("git push", "/nonexistent"),
        None
    );
}

#[test]
fn allowed_push_is_fast() {
    let (_o, work) = setup("fast", "main", true);
    feature(&work);
    seal(&work);
    let best = (0..5)
        .map(|_| {
            let start = std::time::Instant::now();
            assert_eq!(check(&work, "git push origin agent/x"), None);
            start.elapsed()
        })
        .min()
        .unwrap();
    assert!(best.as_millis() < 100, "{best:?}");
}

#[test]
fn hook_exits_2_with_reason_on_stderr() {
    let (_o, work) = setup("hook", "main", true);
    feature(&work);
    let payload = serde_json::json!({
        "tool_name": "Bash",
        "cwd": work.to_str().unwrap(),
        "tool_input": {"command": "git push origin agent/x"}
    })
    .to_string();
    let (out, err, rc) = kf_guard::push_guard::run(payload.as_bytes());
    assert_eq!(rc, 2);
    assert!(out.is_empty());
    assert!(err.contains("kf gate --full"), "{err}");
    let (_, err, rc) = kf_guard::push_guard::run(b"not json");
    assert_eq!((rc, err.as_str()), (0, ""));
    let other = serde_json::json!({"tool_name": "Read", "tool_input": {}}).to_string();
    assert_eq!(kf_guard::push_guard::run(other.as_bytes()).2, 0);
}

#[test]
fn gate_full_fails_without_integrated_base_and_on_failing_command() {
    let (origin, work) = setup("gatefail", "main", true);
    feature(&work);
    let other = scratch("gf-other").join("w");
    git(
        other.parent().unwrap(),
        &["clone", "-q", origin.to_str().unwrap(), "w"],
    );
    commit(&other, "b.txt", "b");
    git(&other, &["push", "-q", "origin", "main"]);
    let (_, err, rc) = kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        work.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 1);
    assert!(err.contains("origin/main"), "{err}");
    assert!(check(&work, "git push origin agent/x").is_some());
    let (_o2, w2) = setup("gatered", "main", true);
    std::fs::write(
        w2.join("kaizen.config.json"),
        r#"{"desenvolvimento":{"ramo_principal":"main"},"gate":{"full":["false"]}}"#,
    )
    .unwrap();
    let (_, _, rc) = kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        w2.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 1);
    let (_, err, rc) = kf_guard::gate::run(&[]);
    assert_eq!(rc, 64, "{err}");
}

fn vault_with_worktree(tag: &str) -> (PathBuf, PathBuf) {
    let (_o, work) = setup(tag, "master", false);
    std::fs::create_dir_all(work.join("knowledge")).unwrap();
    commit(&work, "AGENTS.md", "x");
    let tree = work.parent().unwrap().join("tree");
    git(
        &work,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/w",
            tree.to_str().unwrap(),
        ],
    );
    (work, tree)
}

#[test]
fn newline_separates_commands() {
    let (work, tree) = vault_with_worktree("newline");
    let t = tree.display();
    for ok in [
        format!("W={t}; S=/tmp\ncd $W && git add a && git commit -m x"),
        format!("echo a\ncd {t} && git commit -m x"),
        format!("W={t} S=/tmp; cd $W && git commit -m x"),
        format!("cd {t} &&\n  git commit -m x"),
        format!("W={t}\ngit -C \"$W\" commit -m x"),
        "cat <<'EOF'\ngit commit -m x\nEOF".to_string(),
        "echo a # don't\necho git commit".to_string(),
    ] {
        assert_eq!(check(&work, &ok), None, "{ok}");
    }
    for bad in [
        "echo a\ngit commit -m x".to_string(),
        "# don't\ngit commit -m x".to_string(),
        "cat <<EOF\nbody\nEOF\ngit commit -m x".to_string(),
        format!("W={}\ngit -C $W commit -m x", work.display()),
        format!("cd {t}\ngit commit -m x"),
    ] {
        assert!(check(&work, &bad).is_some(), "{bad}");
    }
}

#[test]
fn newline_does_not_hide_forbidden_commands() {
    let deny = |c: &str| {
        kf_guard::avaliar("Bash", &serde_json::json!({ "command": c }), ".", &|_| true).is_some()
    };
    assert!(deny("echo a\ngit push --force"));
    assert!(deny("echo a\ncat .env"));
    assert!(deny("n=2; echo $((1<<n))\ngit push --force"));
    assert!(deny("cat <<EOF\nbody\nEOF\ngit push --force"));
    assert!(!deny("cat > n.md <<'EOF'\ngit push --force\nEOF"));
    assert!(!deny("git commit -m 'a\ngit push --force'"));
}

#[test]
fn full_gate_records_results_for_reuse() {
    let (_, work) = setup("reuse", "main", true);
    feature(&work);
    let top = work.canonicalize().unwrap();
    let cache = top.parent().unwrap().join("cache.json");
    let gate = kf_sp::sp_gates::RunGate::new("true", top.to_str().unwrap(), 30);
    let args = [
        "--full".to_string(),
        "--repo".to_string(),
        top.to_string_lossy().into_owned(),
    ];
    let (_, err, rc) = kf_guard::gate::run_with_cache(&args, &cache);
    assert_eq!(rc, 0, "{err}");
    let out = kf_sp::sp_gates::run_gates(std::slice::from_ref(&gate), Some(&cache));
    assert!(out[0].cached);
    kf_sp::sp_gates::remember(&cache, &gate, kf_sp::sp_gates::input_hash(&gate), false);
    let out = kf_sp::sp_gates::run_gates(std::slice::from_ref(&gate), Some(&cache));
    assert!(!out[0].cached);
}
