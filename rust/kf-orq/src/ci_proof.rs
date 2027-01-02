use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn normalize(command: &str) -> String {
    let mut text = command.trim();
    if let Some(rest) = text.strip_prefix("cd ") {
        if let Some((_, after)) = rest.split_once("&&") {
            text = after;
        }
    }
    let mut words = Vec::new();
    let mut iter = text.split_whitespace();
    while let Some(word) = iter.next() {
        match word {
            "--manifest-path" => {
                iter.next();
            }
            "--workspace" => {}
            _ => words.push(word),
        }
    }
    words.join(" ")
}

fn covers(commands: &[String], workflows: &[String]) -> bool {
    let steps: Vec<String> = workflows
        .iter()
        .flat_map(|w| w.lines())
        .map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("- ").unwrap_or(line);
            normalize(line.strip_prefix("run:").unwrap_or(line))
        })
        .map(|step| whole_suite(step, workflows))
        .collect();
    !commands.is_empty() && commands.iter().all(|c| step_covers(&steps, &normalize(c)))
}

fn whole_suite(step: String, workflows: &[String]) -> String {
    let Some((command, total)) = step.split_once(" --partition count:${{ matrix.shard }}/") else {
        return step;
    };
    let every_shard = total.parse::<u32>().ok().map(|total| {
        let list: Vec<String> = (1..=total).map(|shard| shard.to_string()).collect();
        format!("shard: [{}]", list.join(", "))
    });
    match every_shard {
        Some(matrix) if workflows.iter().any(|w| w.contains(&matrix)) => command.to_string(),
        _ => step,
    }
}

fn step_covers(steps: &[String], command: &str) -> bool {
    let has = |wanted: &str| steps.iter().any(|s| s == wanted);
    if has(command) {
        return true;
    }
    if command == "cargo test" {
        return has("cargo nextest run") && has("cargo test --doc");
    }
    command.starts_with("cargo clippy")
        && !command.contains("--all-targets")
        && steps
            .iter()
            .any(|s| s.replacen(" --all-targets", "", 1) == command)
}

fn green_head(json: &str) -> Option<String> {
    let pr: Value = serde_json::from_str(json).ok()?;
    if pr.get("state")?.as_str()? != "MERGED" {
        return None;
    }
    let mut succeeded = 0;
    for check in pr.get("statusCheckRollup")?.as_array()? {
        let field = |key: &str| check.get(key).and_then(Value::as_str).unwrap_or("");
        let outcome = if field("conclusion").is_empty() {
            field("state")
        } else {
            field("conclusion")
        };
        match outcome {
            "SUCCESS" => succeeded += 1,
            "NEUTRAL" | "SKIPPED" => {}
            _ => return None,
        }
    }
    let head = pr.get("headRefOid")?.as_str()?;
    (succeeded > 0).then(|| head.to_string())
}

fn pr_workflows(repo: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(repo.join(".github/workflows")) else {
        return Vec::new();
    };
    let files: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            std::fs::read_to_string(e.path()).ok().map(|t| (name, t))
        })
        .collect();
    let on_pr: Vec<&String> = files
        .iter()
        .filter(|(_, t)| t.contains("pull_request"))
        .map(|(_, t)| t)
        .collect();
    files
        .iter()
        .filter(|(name, t)| {
            let used = format!("uses: ./.github/workflows/{name}");
            t.contains("pull_request") || on_pr.iter().any(|w| w.contains(&used))
        })
        .map(|(_, t)| t.clone())
        .collect()
}

fn same_repo(repo: &Path, url: &str) -> bool {
    let Some(slug) = url
        .strip_prefix("https://github.com/")
        .and_then(|rest| rest.split("/pull/").next())
    else {
        return false;
    };
    kf_git::trimmed_stdout_in(repo, &["remote", "get-url", "origin"]).is_some_and(|remote| {
        let remote = remote.trim_end_matches(".git");
        remote.ends_with(&format!("/{slug}")) || remote.ends_with(&format!(":{slug}"))
    })
}

fn nothing_outside_pr(worktree: &Path, head: &str) -> bool {
    kf_git::trimmed_stdout_in(worktree, &["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|s| s.is_empty())
        && kf_git::trimmed_stdout_in(worktree, &["merge-base", "--is-ancestor", "HEAD", head])
            .is_some()
}

fn view(url: &str) -> Option<String> {
    let out = Command::new("gh")
        .args([
            "pr",
            "view",
            url,
            "--json",
            "state,headRefOid,statusCheckRollup",
        ])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn proven_by_ci(
    repo: &Path,
    worktree: Option<&Path>,
    url: &str,
    commands: &[String],
    view: impl Fn(&str) -> Option<String>,
) -> bool {
    if !same_repo(repo, url) || !covers(commands, &pr_workflows(repo)) {
        return false;
    }
    let Some(head) = view(url).as_deref().and_then(green_head) else {
        return false;
    };
    worktree.is_none_or(|w| nothing_outside_pr(w, &head))
}

pub fn proven_by_merged_pr(repo: &Path, slug: &str, url: &str, commands: &[String]) -> bool {
    let worktree = kf_wt::sb_worktree::worktree_for_slug(repo, slug)
        .ok()
        .flatten();
    proven_by_ci(repo, worktree.as_deref(), url, commands, view)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = "on:\n  pull_request:\njobs:\n  rust:\n    steps:\n      - run: cargo test --manifest-path rust/Cargo.toml\n      - run: cargo clippy --manifest-path rust/Cargo.toml -- -D warnings\n";

    const GREEN: &str = r#"{"state":"MERGED","headRefOid":"HEAD","statusCheckRollup":[{"conclusion":"SUCCESS"},{"conclusion":"SKIPPED"},{"state":"SUCCESS"}]}"#;

    fn gates() -> Vec<String> {
        vec![
            "cd rust && cargo test".into(),
            "cd rust && cargo clippy --workspace -- -D warnings".into(),
        ]
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
        std::fs::write(dir.path().join(".github/workflows/ci.yml"), CI).unwrap();
        for args in [
            &["init", "-q"][..],
            &["remote", "add", "origin", "https://github.com/o/r.git"][..],
        ] {
            kf_git::trimmed_stdout_in(dir.path(), args).unwrap();
        }
        dir
    }

    const URL: &str = "https://github.com/o/r/pull/7";

    #[test]
    fn partitioned_nextest_proves_the_suite_only_with_every_shard() {
        let workflow = |shards: &str| {
            vec![format!(
                "shard: [{shards}]\n- run: cargo nextest run --partition count:${{{{ matrix.shard }}}}/2\n- run: cargo test --doc\n"
            )]
        };
        let command = vec!["cargo test".to_string()];
        assert!(covers(&command, &workflow("1, 2")));
        assert!(!covers(&command, &workflow("1")));
    }

    #[test]
    fn merged_green_pr_covering_every_gate_is_proof() {
        let dir = repo();
        assert!(proven_by_ci(dir.path(), None, URL, &gates(), |_| Some(
            GREEN.into()
        )));
    }

    #[test]
    fn a_gate_missing_from_ci_is_not_proof() {
        let dir = repo();
        for extra in ["kf ds-lint", "cd rust && cargo test -p other"] {
            let mut commands = gates();
            commands.push(extra.into());
            assert!(!proven_by_ci(dir.path(), None, URL, &commands, |_| Some(
                GREEN.into()
            )));
        }
    }

    #[test]
    fn open_red_unchecked_or_foreign_pr_is_not_proof() {
        let dir = repo();
        for json in [
            GREEN.replace("MERGED", "OPEN"),
            GREEN.replace("SKIPPED", "FAILURE"),
            r#"{"state":"MERGED","headRefOid":"x","statusCheckRollup":[]}"#.to_string(),
        ] {
            assert!(!proven_by_ci(dir.path(), None, URL, &gates(), |_| Some(
                json.clone()
            )));
        }
        let foreign = "https://github.com/o/other/pull/7";
        assert!(!proven_by_ci(
            dir.path(),
            None,
            foreign,
            &gates(),
            |_| Some(GREEN.into())
        ));
    }

    #[test]
    fn worktree_with_commits_outside_the_pr_is_not_proof() {
        let dir = repo();
        let commit = |name: &str| {
            std::fs::write(dir.path().join(name), name).unwrap();
            kf_git::trimmed_stdout_in(dir.path(), &["add", name]).unwrap();
            kf_git::trimmed_stdout_in(
                dir.path(),
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "commit",
                    "-qm",
                    name,
                ],
            )
            .unwrap();
            kf_git::trimmed_stdout_in(dir.path(), &["rev-parse", "HEAD"]).unwrap()
        };
        let head = commit("a");
        let json = GREEN.replace("\"HEAD\"", &format!("\"{head}\""));
        let check = || {
            proven_by_ci(dir.path(), Some(dir.path()), URL, &gates(), |_| {
                Some(json.clone())
            })
        };
        assert!(check());
        commit("b");
        assert!(!check());
    }

    fn only_gate(ci: &str, gate: &str) -> bool {
        covers(&[gate.to_string()], &[ci.to_string()])
    }

    #[test]
    fn a_nextest_gate_is_proven_by_a_nextest_step_alone() {
        let alone = "- run: cargo nextest run --manifest-path rust/Cargo.toml\n";
        assert!(only_gate(
            alone,
            "cargo nextest run --manifest-path rust/Cargo.toml"
        ));
        assert!(!only_gate(alone, "cargo nextest run -p other"));
    }

    #[test]
    fn nextest_needs_doctests_to_prove_cargo_test() {
        let both = "- run: cargo nextest run --manifest-path rust/Cargo.toml\n- run: cargo test --doc --manifest-path rust/Cargo.toml\n";
        assert!(only_gate(
            both,
            "cargo test --manifest-path rust/Cargo.toml"
        ));
        let alone = "- run: cargo nextest run --manifest-path rust/Cargo.toml\n";
        assert!(!only_gate(alone, "cargo test"));
        assert!(!only_gate(both, "cargo test -p other"));
    }

    #[test]
    fn clippy_on_all_targets_proves_the_plain_one_only() {
        let all = "- run: cargo clippy --all-targets -- -D warnings\n";
        let plain = "- run: cargo clippy -- -D warnings\n";
        assert!(only_gate(all, "cargo clippy -- -D warnings"));
        assert!(!only_gate(
            plain,
            "cargo clippy --all-targets -- -D warnings"
        ));
    }

    #[test]
    fn reusable_workflow_counts_only_when_a_pull_request_one_uses_it() {
        let dir = repo();
        let flows = dir.path().join(".github/workflows");
        std::fs::write(
            flows.join("test.yml"),
            "on:\n  workflow_call:\njobs:\n  t:\n    steps:\n      - run: kf ds-lint\n",
        )
        .unwrap();
        let gate = vec!["kf ds-lint".to_string()];
        let proof = || proven_by_ci(dir.path(), None, URL, &gate, |_| Some(GREEN.into()));
        assert!(!proof());
        std::fs::write(
            flows.join("ci.yml"),
            format!("{CI}  t:\n    uses: ./.github/workflows/test.yml\n"),
        )
        .unwrap();
        assert!(proof());
    }
}
