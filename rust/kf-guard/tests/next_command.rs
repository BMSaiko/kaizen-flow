#![cfg(test)]
use kf_guard::push_guard;
use kf_guard::rewrite::guard_cd;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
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
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn vault(tag: &str) -> PathBuf {
    let root = kf_test::scratch(&format!("next-{tag}"));
    git(&root, &["init", "-q", "-b", "master"]);
    std::fs::create_dir_all(root.join("knowledge")).unwrap();
    std::fs::write(root.join("AGENTS.md"), "x").unwrap();
    std::fs::write(
        root.join("kaizen.config.json"),
        r#"{"desenvolvimento":{"ramo_principal":"master"}}"#,
    )
    .unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "init"]);
    root
}

fn repo(tag: &str) -> PathBuf {
    let root = kf_test::scratch(&format!("next-{tag}"));
    git(&root, &["init", "-q", "-b", "agent/x"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
    root
}

fn next_of(reason: &str) -> &str {
    let lines: Vec<&str> = reason
        .lines()
        .filter(|l| l.trim_start().starts_with("Próximo: "))
        .collect();
    assert_eq!(lines.len(), 1, "{reason}");
    lines[0].trim_start().trim_start_matches("Próximo: ")
}

#[test]
fn cd_followed_by_newline_or_semicolon_gets_an_exit_guard() {
    for (input, expected) in [
        ("cd /a\ngit commit -m x", "cd /a || exit 1\ngit commit -m x"),
        ("cd /a; git commit -m x", "cd /a || exit 1; git commit -m x"),
        (
            "cd \"/a b\" 2>&1 ; git commit -m 'cd z; y'",
            "cd \"/a b\" 2>&1 || exit 1 ; git commit -m 'cd z; y'",
        ),
        (
            "cd /a # go\ngit commit -m x",
            "cd /a || exit 1 # go\ngit commit -m x",
        ),
        (
            "cd /a\ncat > f <<'EOF'\ncd /b; z\nEOF\ngit commit -m x",
            "cd /a || exit 1\ncat > f <<'EOF'\ncd /b; z\nEOF\ngit commit -m x",
        ),
    ] {
        assert_eq!(guard_cd(input).as_deref(), Some(expected), "{input:?}");
        let ok = Command::new("bash")
            .args(["-n", "-c", expected])
            .status()
            .unwrap()
            .success();
        assert!(ok, "{expected}");
    }
}

#[test]
fn cd_is_left_alone_when_an_exit_guard_would_change_the_meaning() {
    for input in [
        "cd /a && git commit -m x",
        "cd /a || echo no; git commit -m x",
        "true && cd /a; git commit -m x",
        "true &&\ncd /a; git commit -m x",
        "(cd /a; ls); git commit -m x",
        "echo 'cd /a; b'",
        "git commit -m x",
        "cd /a\necho \"unterminated",
    ] {
        assert_eq!(guard_cd(input), None, "{input:?}");
    }
}

#[test]
fn explicit_exit_guard_is_accepted_and_the_commit_is_checked_in_that_directory() {
    let work = repo("accepted");
    let other = vault("accepted-vault");
    let cwd = other.to_str().unwrap();
    let command = format!("cd {} || exit 1\ngit commit -m x", work.display());
    assert_eq!(push_guard::evaluate(&command, cwd), None);
    let command = format!("cd {} || exit 1\ngit commit -m x", other.display());
    assert!(push_guard::evaluate(&command, work.to_str().unwrap()).is_some());
}

#[test]
fn every_push_guard_refusal_names_the_next_command() {
    let root = vault("push");
    let cwd = root.to_str().unwrap();
    std::fs::write(root.join("Note File.md"), "x").unwrap();

    let reason = push_guard::evaluate("git commit -m x", cwd).unwrap();
    assert_eq!(
        next_of(&reason),
        format!("kf sb-worktree ensure note-file --repo \"{cwd}\"")
    );

    let command = format!("cd {cwd}; git push origin master");
    let reason = push_guard::evaluate(&command, cwd).unwrap();
    assert_eq!(
        next_of(&reason),
        format!("cd {cwd} || exit 1; git push origin master")
    );
}

fn hook(command: &str, cwd: &Path, rewrites: bool) -> (String, String, i32) {
    let event = serde_json::json!({
        "tool_name": "Bash",
        "cwd": cwd,
        "tool_input": {"command": command, "description": "d"},
    });
    push_guard::respond(event.to_string().as_bytes(), rewrites)
}

#[test]
fn safe_commit_command_is_rewritten_only_when_the_harness_applies_it() {
    let work = repo("rewrite");
    let command = format!("cd {}\ngit commit -m x", work.display());
    let fixed = format!("cd {} || exit 1\ngit commit -m x", work.display());

    let (out, err, rc) = hook(&command, &work, true);
    assert_eq!(rc, 0, "{err}");
    let out: serde_json::Value = serde_json::from_str(&out).unwrap();
    let specific = &out["hookSpecificOutput"];
    assert_eq!(specific["updatedInput"]["command"], fixed.as_str());
    assert_eq!(specific["updatedInput"]["description"], "d");
    assert!(specific.get("permissionDecision").is_none());
    assert!(specific["additionalContext"]
        .as_str()
        .unwrap()
        .contains("|| exit 1"));

    let (out, err, rc) = hook(&command, &work, false);
    assert_eq!((out.as_str(), rc), ("", 2));
    next_of(&err);
    assert!(
        err.trim_end().ends_with(&format!("Próximo: {fixed}")),
        "{err}"
    );
}

#[test]
fn external_and_destructive_commands_are_never_rewritten() {
    let work = repo("external");
    for tail in [
        "git commit -m x && git push origin agent/x",
        "rm -rf build; git commit -m x",
        "git reset --hard; git commit -m x",
        "gh pr create; git commit -m x",
        "/bin/rm -rf b; git commit -m x",
        "find . -delete; git commit -m x",
        "git branch -D foo; git commit -m x",
        "git checkout -- .; git commit -m x",
        "curl -X POST http://localhost; git commit -m x",
        "bash -c 'git push -f'; git commit -m x",
        "echo \"$(rm -rf b)\"; git commit -m x",
        "echo a > f; git commit -m x",
        "ls & rm b; git commit -m x",
        "git commit --amend -m x",
        "sudo ls; git commit -m x",
        "cat <<EOF\n$(rm -rf b)\nEOF\ngit commit -m x",
        "echo \\'; rm -rf b; echo \\'; git commit -m x",
        "ls # don't\nrm -rf b\n# can't\ngit commit -m x",
        "GIT_EXTERNAL_DIFF='rm -rf b' git diff; git commit -m x",
        "cd -; git commit -m x",
        "cd; git commit -m x",
        "git -C \"$UNK\" commit -m x",
        "git --git-dir=/v/.git --work-tree=/v commit -m x",
    ] {
        let command = format!("cd {}\n{tail}", work.display());
        let (out, err, rc) = hook(&command, &work, true);
        assert_eq!((out.as_str(), rc), ("", 2), "{tail}: {err}");
    }
}

#[test]
fn every_repo_guard_refusal_names_the_next_command() {
    let root = vault("repo-guard");
    let cwd = root.to_str().unwrap();
    std::env::set_var("CLAUDE_PROJECT_DIR", cwd);
    let check = |command: &str| {
        let event = serde_json::json!({"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}});
        kf_guard::repo_guard::check_input(&event, None)
    };

    let reason = check("git merge agent/topic").unwrap();
    assert_eq!(
        next_of(&reason),
        format!("kf sb-worktree merge topic --repo \"{cwd}\"")
    );

    for command in [
        "git merge --no-ff -m 'my msg' agent/topic",
        "git merge -s ort -X ours agent/topic",
        "git merge -Xours agent/topic",
        "git merge -m\"fix bugs\" agent/topic",
    ] {
        assert_eq!(
            next_of(&check(command).unwrap()),
            format!("kf sb-worktree merge topic --repo \"{cwd}\""),
            "{command}"
        );
    }
    for (command, slug) in [
        ("git switch -c topic master", "topic"),
        ("git checkout -b feat/new origin/master", "new"),
        ("git checkout -qB topic master", "topic"),
        ("git switch --create=topic master", "topic"),
        ("git switch -d origin/master", "<slug>"),
        ("git merge origin/master", "<slug>"),
    ] {
        assert_eq!(
            next_of(&check(command).unwrap()),
            format!("kf sb-worktree ensure {slug} --repo \"{cwd}\""),
            "{command}"
        );
    }

    let reason = check("git switch -c agent/topic").unwrap();
    assert_eq!(
        next_of(&reason),
        format!("kf sb-worktree ensure topic --repo \"{cwd}\"")
    );

    git(&root, &["checkout", "-q", "-b", "side"]);
    let reason = check("git commit -m x").unwrap();
    assert_eq!(
        next_of(&reason),
        format!("git -C \"{cwd}\" checkout master")
    );

    let root = vault("vars");
    let cwd = root.to_str().unwrap();
    let work = repo("vars-work");
    std::env::set_var("CLAUDE_PROJECT_DIR", cwd);
    let command = format!(
        "cd {} && W=$PWD && cd {cwd} && git -C $W commit -am x",
        work.display()
    );
    let event =
        serde_json::json!({"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}});
    assert_eq!(kf_guard::repo_guard::check_worktree(&event), None);
}

#[test]
fn long_command_gets_only_the_fixed_cd_line() {
    let work = repo("long");
    let dir = work.display();
    let command = format!(
        "cd {dir} 2>&1; git commit -m '{}' && git push",
        "m".repeat(500)
    );
    let (_, err, rc) = hook(&command, &work, true);
    assert_eq!(rc, 2);
    assert_eq!(next_of(&err), format!("cd {dir} 2>&1 || exit 1"));
}

#[test]
fn unresolved_cd_target_is_never_rewritten() {
    let work = repo("unresolved");
    for command in [
        "cd \"$KF_UNKNOWN_DIR\"; git commit -m x",
        "cd /nonexistent-kf; git commit -m x",
    ] {
        let (out, err, rc) = hook(command, &work, true);
        assert_eq!((out.as_str(), rc), ("", 2), "{command}: {err}");
    }
}

#[test]
fn cd_with_a_fallback_gets_the_whole_git_command_with_the_directory() {
    let work = repo("fallback");
    let dir = work.display();
    let command = format!("cd {dir} || echo no; K=1 git commit -m 'costs $HOME'; ls");
    let reason = push_guard::evaluate(&command, work.to_str().unwrap()).unwrap();
    assert_eq!(
        next_of(&reason),
        format!("cd \"{dir}\" && K=1 git commit -m 'costs $HOME'")
    );
}

#[test]
fn suggested_command_is_accepted_when_run() {
    let a = repo("accepted-a");
    let b = repo("accepted-b");
    let (a, b) = (a.display(), b.display());
    let cwd = a.to_string();
    for command in [
        format!("cd {a} || echo no; cd {b}; git commit -m x"),
        format!("cd {a} && cd {b}; cd {a}; git commit -m x"),
        format!("cd {a}; cd {b}; git commit -m x"),
        "cd \"$KF_UNKNOWN_DIR\"; git commit -m x".to_string(),
        "cd \"$KF_UNKNOWN_DIR\" || exit 1; git commit -m x".to_string(),
    ] {
        let reason = push_guard::evaluate(&command, &cwd).expect("blocked");
        let next = next_of(&reason);
        assert_eq!(
            push_guard::evaluate(next, &cwd),
            None,
            "{command} -> {next}"
        );
    }
}

#[test]
fn conventional_commit_message_does_not_stop_the_rewrite() {
    let work = repo("conventional");
    let command = format!(
        "cd {}; git add a.txt && git commit -qm \"feat(guards): next command\" 2>&1 | tail -1",
        work.display()
    );
    let (out, err, rc) = hook(&command, &work, true);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("updatedInput"), "{out}");
}

#[test]
fn exit_guard_counts_only_when_the_cd_leads_the_command() {
    let vault = vault("leads");
    let work = repo("leads-work");
    let work = work.display();
    for command in [
        format!("(ls; cd {work} || exit 1; make); git commit -m x"),
        format!("true || cd {work} || exit 1; git commit -m x"),
    ] {
        assert!(
            push_guard::evaluate(&command, vault.to_str().unwrap()).is_some(),
            "{command}"
        );
    }
}

#[test]
fn cd_into_the_vault_goes_straight_to_the_worktree_command() {
    let vault = vault("straight");
    let work = repo("straight-work");
    let dir = vault.display();
    let command = format!("cd {dir}; git commit -m x");
    let reason = push_guard::evaluate(&command, work.to_str().unwrap()).unwrap();
    assert_eq!(
        next_of(&reason),
        format!("kf sb-worktree ensure <slug> --repo \"{dir}\"")
    );
}

#[test]
fn home_shortcut_in_a_missing_directory_is_expanded_in_the_suggestion() {
    let work = repo("tilde");
    let reason = push_guard::evaluate(
        "cd ~/kf-missing-dir; git commit -m x",
        work.to_str().unwrap(),
    )
    .unwrap();
    let home = std::env::var("HOME").unwrap();
    assert_eq!(
        next_of(&reason),
        format!("cd \"{home}/kf-missing-dir\" && git commit -m x")
    );
}
