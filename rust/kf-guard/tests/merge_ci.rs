#![cfg(unix)]
use kf_guard::ci::CiTarget;
use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;

fn target(command: &str, cwd: &str) -> Option<CiTarget> {
    let seen = RefCell::new(None);
    let input = serde_json::json!({ "command": command });
    let blocked = kf_guard::evaluate_in("Bash", &input, "/", cwd, &|t| {
        *seen.borrow_mut() = Some(t.clone());
        false
    });
    let seen = seen.into_inner();
    assert_eq!(
        blocked.map(|b| b.code),
        seen.as_ref().map(|_| "ci-not-green")
    );
    seen
}

fn expect(dir: Option<&str>, selector: Option<&str>, repo: Option<&str>) -> Option<CiTarget> {
    Some(CiTarget {
        dir: dir.map(String::from),
        selector: selector.map(String::from),
        repo: repo.map(String::from),
    })
}

#[test]
fn merge_target_follows_the_command() {
    let root = kf_test::scratch("kf-guard-merge-target");
    let sub = root.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let (r, s) = (root.to_str().unwrap(), sub.to_str().unwrap());
    let cases = [
        ("gh pr merge".to_string(), expect(Some(r), None, None)),
        (
            "gh pr merge 5 --squash --delete-branch 2>&1|tail -2".into(),
            expect(Some(r), Some("5"), None),
        ),
        (
            "gh pr merge --squash -t 'a b' --body x 5 > out".into(),
            expect(Some(r), Some("5"), None),
        ),
        (
            "cd sub && gh pr merge 5".into(),
            expect(Some(s), Some("5"), None),
        ),
        (
            "cd sub\ngh pr merge 5".into(),
            expect(Some(s), Some("5"), None),
        ),
        (
            format!("W={s}; N=7; cd $W && gh pr merge $N"),
            expect(Some(s), Some("7"), None),
        ),
        (
            "cd $UNKNOWN && gh pr merge 5".into(),
            expect(None, Some("5"), None),
        ),
        (
            "gh pr merge 5 --repo o/r --squash".into(),
            expect(Some(r), Some("5"), Some("o/r")),
        ),
        (
            "gh pr merge --repo=o/r 5".into(),
            expect(Some(r), Some("5"), Some("o/r")),
        ),
        (
            "gh pr -R o/r merge 5".into(),
            expect(Some(r), Some("5"), Some("o/r")),
        ),
        (
            "gh pr merge 5 -sdR o/r".into(),
            expect(Some(r), Some("5"), Some("o/r")),
        ),
        ("gh pr view 5".into(), None),
        ("gh pr comment 5 --body 'pr merge'".into(), None),
    ];
    for (command, expected) in cases {
        assert_eq!(target(&command, r), expected, "{command}");
    }
}

#[test]
fn checks_run_for_the_pr_and_repo_of_the_command() {
    let root = kf_test::scratch("kf-guard-merge-gh");
    let (bin, repo) = (root.join("bin"), root.join("repo"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    let calls = root.join("calls");
    let gh = bin.join("gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\ncase \"$1 $2\" in 'pr view') echo '{{\"number\":5,\"headRefOid\":\"abc\",\"baseRefName\":\"main\",\"changedFiles\":0,\"url\":\"https://github.com/o/r/pull/5\"}}'; exit 0;; 'api '*) echo 'HTTP 404' >&2; exit 1;; esac\necho \"$PWD $*\" >> '{}'\ncase \"$*\" in *' 5 '*) echo '[{{\"state\":\"SUCCESS\"}},{{\"state\":\"NEUTRAL\"}}]';; *) echo '[{{\"state\":\"IN_PROGRESS\"}}]';; esac\n",
            calls.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{path}", bin.display()));
    std::env::set_var("KF_GUARD", "enforce");
    std::env::set_var("KF_GUARD_LOG", root.join("log"));
    let run = |command: &str| {
        let payload = serde_json::json!({"tool_name": "Bash", "cwd": repo, "tool_input": {"command": command}});
        kf_guard::run(&[], payload.to_string().as_bytes())
    };
    assert_eq!(run("gh pr merge 5 --squash").2, 0);
    assert_eq!(run("cd $NOPE && gh pr merge 5 -R o/r").2, 0);
    let (_, err, rc) = run("gh pr merge 6 --squash");
    assert_eq!(rc, 2);
    assert!(err.contains("PR 6"), "{err}");
    assert_eq!(run("cd $NOPE && gh pr merge 5").2, 2);
    let calls = std::fs::read_to_string(&calls).unwrap();
    let repo = std::fs::canonicalize(&repo).unwrap();
    let expected = format!(
        "{0} pr checks 5 --json state\n/ pr checks 5 --repo o/r --json state\n{0} pr checks 6 --json state\n",
        repo.display()
    );
    assert_eq!(calls, expected);
}
