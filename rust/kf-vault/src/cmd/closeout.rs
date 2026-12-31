use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::cmd::notes_hook::notes_git;
use crate::cmd::wt_curator::main_root;

const USAGE: &str = "usage: kf closeout [--repo DIR]...

Read-only end-of-session check: git state, open PRs and CI, SPs in Doing,
worktrees, agent branches, stashes and COMMIT_*.md files.
exit codes: 0 everything closed, 1 something open or not checked, 2 usage error
";

type Gh<'a> = dyn Fn(&Path, &str) -> Result<String, String> + 'a;

#[derive(Default)]
struct Report {
    done: Vec<String>,
    pending: Vec<(String, String)>,
    decisions: Vec<String>,
    unchecked: Vec<String>,
}

impl Report {
    fn pend(&mut self, what: String, command: String) {
        self.pending.push((what, command));
    }

    fn render(&self) -> String {
        let pending: Vec<String> = self
            .pending
            .iter()
            .map(|(what, command)| format!("{what}\n    $ {command}"))
            .collect();
        let mut out = String::new();
        for (title, items) in [
            ("Done", &self.done),
            ("Pending", &pending),
            ("Needs decision", &self.decisions),
            ("Not checked", &self.unchecked),
        ] {
            out.push_str(&format!("## {title} ({})\n", items.len()));
            for item in items {
                out.push_str(&format!("- {item}\n"));
            }
        }
        out
    }

    fn closed(&self) -> bool {
        self.pending.is_empty() && self.decisions.is_empty() && self.unchecked.is_empty()
    }
}

fn line(repo: &Path, args: &[&str]) -> Option<String> {
    notes_git(repo, args).ok().map(|s| s.trim().to_string())
}

fn lines(repo: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    Ok(notes_git(repo, args)?
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect())
}

fn trunk_of(repo: &Path) -> Option<String> {
    let remote_head = line(
        repo,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .and_then(|r| r.strip_prefix("origin/").map(String::from));
    remote_head.or_else(|| {
        ["main", "master"]
            .into_iter()
            .find(|b| {
                line(
                    repo,
                    &["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")],
                )
                .is_some()
            })
            .map(String::from)
    })
}

fn integrated(repo: &Path, trunk: &str, branch: &str) -> bool {
    let merged = line(repo, &["merge-tree", "--write-tree", trunk, branch]);
    merged.is_some() && merged == line(repo, &["rev-parse", &format!("{trunk}^{{tree}}")])
}

fn merged_heads(repo: &Path, trunk: &str, gh: &Gh<'_>) -> BTreeSet<(String, String)> {
    let prs = gh(repo, "merged")
        .ok()
        .and_then(|out| serde_json::from_str::<Vec<Value>>(&out).ok())
        .unwrap_or_default();
    prs.iter()
        .filter(|pr| pr.get("baseRefName").and_then(Value::as_str) == Some(trunk))
        .filter_map(|pr| {
            let field = |k: &str| pr.get(k).and_then(Value::as_str).map(String::from);
            Some((field("headRefName")?, field("headRefOid")?))
        })
        .collect()
}

fn dirty_count(tree: &Path) -> Result<usize, String> {
    Ok(lines(tree, &["status", "--porcelain"])?.len())
}

fn check_tree(report: &mut Report, repo: &Path, name: &str, trunk: &str) -> Result<(), String> {
    let at = repo.display();
    let branch = line(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    if branch == trunk {
        report
            .done
            .push(format!("{name}: main checkout on {trunk}"));
    } else {
        report.pend(
            format!("{name}: main checkout on {branch}, expected {trunk}"),
            format!("git -C {at} checkout {trunk}"),
        );
    }
    match dirty_count(repo)? {
        0 => report.done.push(format!("{name}: working tree clean")),
        n => report.pend(
            format!("{name}: {n} uncommitted path(s)"),
            format!("git -C {at} status --short"),
        ),
    }
    let commit_files = lines(
        repo,
        &[
            "ls-files",
            "--others",
            "--cached",
            "--",
            ":(glob)**/COMMIT_*.md",
        ],
    )?;
    if commit_files.is_empty() {
        report.done.push(format!("{name}: no COMMIT_*.md files"));
    }
    for file in commit_files {
        report.pend(
            format!("{name}: leftover {file}"),
            format!("cat {}", repo.join(&file).display()),
        );
    }
    Ok(())
}

fn check_sync(report: &mut Report, repo: &Path, name: &str, trunk: &str) {
    let at = repo.display();
    let remote = notes_git(
        repo,
        &["ls-remote", "origin", &format!("refs/heads/{trunk}")],
    );
    let remote_sha = match remote {
        Ok(out) => out.split_whitespace().next().map(String::from),
        Err(e) => {
            report.unchecked.push(format!("{name}: remote sync ({e})"));
            return;
        }
    };
    let local_sha = line(repo, &["rev-parse", &format!("refs/heads/{trunk}")]);
    let (Some(remote_sha), Some(local_sha)) = (remote_sha, local_sha) else {
        report
            .unchecked
            .push(format!("{name}: remote sync ({trunk} missing on one side)"));
        return;
    };
    if remote_sha == local_sha {
        let short: String = local_sha.chars().take(9).collect();
        report
            .done
            .push(format!("{name}: {trunk} equals origin at {short}"));
    } else if line(
        repo,
        &["merge-base", "--is-ancestor", &remote_sha, &local_sha],
    )
    .is_some()
    {
        report.pend(
            format!("{name}: {trunk} has unpushed commits"),
            format!("git -C {at} push origin {trunk}"),
        );
    } else {
        report.pend(
            format!("{name}: {trunk} differs from origin"),
            format!("git -C {at} pull --ff-only"),
        );
    }
}

fn check_branches(
    report: &mut Report,
    repo: &Path,
    name: &str,
    trunk: &str,
    merged: &BTreeSet<(String, String)>,
) -> Result<(), String> {
    let at = repo.display();
    let landed = |branch: &str| {
        integrated(repo, trunk, branch)
            || line(repo, &["rev-parse", &format!("refs/heads/{branch}")])
                .is_some_and(|tip| merged.contains(&(branch.to_string(), tip)))
    };
    let mut in_worktree = BTreeSet::new();
    let mut open_worktrees = 0;
    let mut path = PathBuf::new();
    for entry in lines(repo, &["worktree", "list", "--porcelain"])? {
        if let Some(p) = entry.strip_prefix("worktree ") {
            path = PathBuf::from(p);
            continue;
        }
        let Some(branch) = entry.strip_prefix("branch refs/heads/") else {
            continue;
        };
        in_worktree.insert(branch.to_string());
        if path == repo {
            continue;
        }
        open_worktrees += 1;
        let wt = path.display();
        match dirty_count(&path) {
            Err(e) => report.unchecked.push(format!("{name}: worktree {wt} ({e})")),
            Ok(n) if n > 0 => report.pend(
                format!("{name}: worktree {wt} has {n} uncommitted path(s)"),
                format!("git -C {wt} status --short"),
            ),
            Ok(_) if landed(branch) => report.decisions.push(format!(
                "{name}: remove worktree {wt} ({branch})? Clean and nothing to merge, but a session may be using it."
            )),
            Ok(_) => report.pend(
                format!("{name}: worktree {wt} has commits not in {trunk}"),
                format!("git -C {wt} log --oneline {trunk}..HEAD"),
            ),
        }
    }
    if open_worktrees == 0 {
        report.done.push(format!("{name}: no extra worktrees"));
    }
    let branches = lines(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/agent",
            "refs/heads/docs",
        ],
    )?;
    for branch in branches.iter().filter(|b| !in_worktree.contains(*b)) {
        if landed(branch) {
            report.pend(
                format!("{name}: branch {branch} is already in {trunk}"),
                format!("git -C {at} branch -D {branch}"),
            );
        } else {
            report.decisions.push(format!(
                "{name}: keep or delete branch {branch}? It has changes not in {trunk} and no worktree."
            ));
        }
    }
    match lines(repo, &["stash", "list"])?.len() {
        0 => report.done.push(format!("{name}: no stashes")),
        n => report.decisions.push(format!(
            "{name}: drop any of the {n} stash(es)? See `git -C {at} stash list`."
        )),
    }
    Ok(())
}

fn ci_state(checks: &[Value]) -> &'static str {
    let mut running = false;
    for check in checks {
        let field = |k: &str| check.get(k).and_then(Value::as_str).unwrap_or("");
        let result = if field("conclusion").is_empty() {
            field("state")
        } else {
            field("conclusion")
        };
        match result {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {}
            "" | "PENDING" | "EXPECTED" => running = true,
            _ => return "failing",
        }
    }
    if checks.is_empty() {
        "none"
    } else if running {
        "running"
    } else {
        "green"
    }
}

fn check_prs(report: &mut Report, repo: &Path, name: &str, gh: &Gh<'_>) {
    let parsed = gh(repo, "open")
        .and_then(|out| serde_json::from_str::<Vec<Value>>(&out).map_err(|e| e.to_string()));
    let prs = match parsed {
        Ok(prs) => prs,
        Err(e) => {
            report.unchecked.push(format!("{name}: open PRs ({e})"));
            return;
        }
    };
    if prs.is_empty() {
        report.done.push(format!("{name}: no open PRs"));
    }
    for pr in prs {
        let number = pr.get("number").and_then(Value::as_u64).unwrap_or(0);
        let url = pr.get("url").and_then(Value::as_str).unwrap_or("");
        let checks = pr
            .get("statusCheckRollup")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        match ci_state(checks) {
            "failing" => report.pend(
                format!("{name}: PR #{number} CI failing ({url})"),
                format!("gh pr checks {url}"),
            ),
            "running" => report.pend(
                format!("{name}: PR #{number} CI still running ({url})"),
                format!("gh pr checks {url} --watch"),
            ),
            "green" => report
                .decisions
                .push(format!("{name}: merge PR #{number}? CI is green ({url})")),
            _ => report.decisions.push(format!(
                "{name}: merge or close PR #{number}? It has no CI checks ({url})"
            )),
        }
    }
}

fn check_sps(report: &mut Report) {
    let args = ["--json", "--status", "doing", "--root", "."].map(String::from);
    let (out, err, code) = kf_sp::sp_list::run(&args);
    let parsed = serde_json::from_str::<Vec<Value>>(&out);
    let (0, Ok(sps)) = (code, parsed) else {
        report.unchecked.push(format!("SPs: {}", err.trim()));
        return;
    };
    report
        .unchecked
        .extend(err.lines().map(|w| format!("SPs: {w}")));
    if sps.is_empty() {
        report.done.push("SPs: none in Doing".into());
    }
    for slug in sps.iter().filter_map(|s| s.get("slug")?.as_str()) {
        report.pend(
            format!("SP {slug} in Doing"),
            format!("kf sp-estado {slug}"),
        );
    }
}

fn collect(repos: &[PathBuf], gh: &Gh<'_>) -> Report {
    let mut report = Report::default();
    for given in repos {
        let repo = match main_root(given) {
            Ok(repo) => repo,
            Err(e) => {
                report.unchecked.push(format!("{}: {e}", given.display()));
                continue;
            }
        };
        let name = repo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(trunk) = trunk_of(&repo) else {
            report.unchecked.push(format!("{name}: no trunk branch"));
            continue;
        };
        if let Err(e) = check_tree(&mut report, &repo, &name, &trunk) {
            report.unchecked.push(format!("{name}: working tree ({e})"));
        }
        let has_origin = line(&repo, &["remote", "get-url", "origin"]).is_some();
        let merged = if has_origin {
            merged_heads(&repo, &trunk, gh)
        } else {
            BTreeSet::new()
        };
        if let Err(e) = check_branches(&mut report, &repo, &name, &trunk, &merged) {
            report.unchecked.push(format!("{name}: branches ({e})"));
        }
        if has_origin {
            check_sync(&mut report, &repo, &name, &trunk);
            check_prs(&mut report, &repo, &name, gh);
        } else {
            report
                .unchecked
                .push(format!("{name}: remote sync and PRs (no origin)"));
        }
    }
    check_sps(&mut report);
    report
}

fn gh_prs(repo: &Path, state: &str) -> Result<String, String> {
    let fields = if state == "merged" {
        "headRefName,headRefOid,baseRefName"
    } else {
        "number,url,statusCheckRollup"
    };
    let out = Command::new("gh")
        .args([
            "pr", "list", "--state", state, "--limit", "200", "--json", fields,
        ])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "gh: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_repos(args: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut repos = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg != "--repo" {
            return Err(format!("unknown argument: {arg}"));
        }
        repos.push(PathBuf::from(rest.next().ok_or("--repo needs a DIR")?));
    }
    if repos.is_empty() {
        repos.push(PathBuf::from("."));
    }
    Ok(repos)
}

pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return 0;
    }
    let repos = match parse_repos(args) {
        Ok(repos) => repos,
        Err(e) => {
            eprint!("kf closeout: {e}\n{USAGE}");
            return 2;
        }
    };
    let report = collect(&repos, &gh_prs);
    print!("{}", report.render());
    u8::from(!report.closed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kf_test::env_guard::CentralRoot;
    use std::fs;

    fn sh(dir: &Path, args: &[&str]) {
        let base = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ];
        let all: Vec<&str> = base.iter().chain(args).copied().collect();
        notes_git(dir, &all).unwrap();
    }

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let origin = base.join("origin.git");
        let work = base.join("work");
        fs::create_dir_all(&work).unwrap();
        sh(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        sh(&work, &["init", "-q", "-b", "main"]);
        fs::write(work.join("a"), "1\n").unwrap();
        sh(&work, &["add", "a"]);
        sh(&work, &["commit", "-qm", "a"]);
        sh(
            &work,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        sh(&work, &["push", "-q", "origin", "main"]);
        (tmp, work)
    }

    fn no_prs(_: &Path, _: &str) -> Result<String, String> {
        Ok("[]".into())
    }

    fn has(items: &[String], needle: &str) -> bool {
        items.iter().any(|i| i.contains(needle))
    }

    fn pending(report: &Report, needle: &str) -> bool {
        report.pending.iter().any(|(w, _)| w.contains(needle))
    }

    #[test]
    fn clean_repo_reports_done() {
        let _central = CentralRoot::new("closeout");
        let (_tmp, work) = repo();
        let report = collect(&[work], &no_prs);
        assert!(has(&report.done, "working tree clean"));
        assert!(has(&report.done, "equals origin"));
        assert!(has(&report.done, "no open PRs"));
        assert!(report.decisions.is_empty());
    }

    #[test]
    fn leftovers_are_pending_or_decisions() {
        let _central = CentralRoot::new("closeout");
        let (tmp, work) = repo();
        let empty = tmp.path().join("wt-empty");
        sh(
            &work,
            &[
                "worktree",
                "add",
                "-qb",
                "agent/empty",
                empty.to_str().unwrap(),
            ],
        );
        sh(&work, &["checkout", "-qb", "agent/squashed"]);
        fs::write(work.join("b"), "2\n").unwrap();
        sh(&work, &["add", "b"]);
        sh(&work, &["commit", "-qm", "b"]);
        sh(&work, &["checkout", "-qb", "agent/open"]);
        fs::write(work.join("c"), "3\n").unwrap();
        sh(&work, &["add", "c"]);
        sh(&work, &["commit", "-qm", "c"]);
        sh(&work, &["checkout", "-q", "main"]);
        fs::write(work.join("b"), "2\n").unwrap();
        sh(&work, &["add", "b"]);
        sh(&work, &["commit", "-qm", "squash b"]);
        fs::write(work.join("COMMIT_x.md"), "x").unwrap();
        let report = collect(std::slice::from_ref(&work), &no_prs);
        assert!(pending(&report, "branch agent/squashed is already in main"));
        assert!(pending(&report, "leftover COMMIT_x.md"));
        assert!(pending(&report, "uncommitted"));
        assert!(pending(&report, "unpushed"));
        assert!(has(&report.decisions, "agent/open"));
        assert!(has(&report.decisions, "(agent/empty)"));
        assert!(!report.closed());
    }

    #[test]
    fn pr_ci_state_drives_the_list() {
        let _central = CentralRoot::new("closeout");
        let (_tmp, work) = repo();
        let prs = r#"[
            {"number":1,"url":"u1","statusCheckRollup":[{"conclusion":"FAILURE"}]},
            {"number":2,"url":"u2","statusCheckRollup":[{"conclusion":"","status":"IN_PROGRESS"}]},
            {"number":3,"url":"u3","statusCheckRollup":[{"state":"SUCCESS"}]},
            {"number":4,"url":"u4","statusCheckRollup":[]}
        ]"#;
        let report = collect(&[work], &|_, _| Ok(prs.to_string()));
        assert!(pending(&report, "PR #1 CI failing"));
        assert!(pending(&report, "PR #2 CI still running"));
        assert!(has(&report.decisions, "merge PR #3"));
        assert!(has(&report.decisions, "PR #4? It has no CI checks"));
    }

    #[test]
    fn failed_check_is_never_done() {
        let _central = CentralRoot::new("closeout");
        let (_tmp, work) = repo();
        let report = collect(&[work], &|_, _| Err("offline".into()));
        assert!(has(&report.unchecked, "open PRs (offline)"));
        assert!(!has(&report.done, "PRs"));
        assert!(!report.closed());
    }

    #[test]
    fn central_doing_sps_are_pending() {
        let central = CentralRoot::new("closeout-sps");
        let doing = central.join("p").join("Doing");
        fs::create_dir_all(&doing).unwrap();
        fs::write(
            doing.join("s1.md"),
            "---\nstatus: Doing\nslug: s1\nproject: p\npriority: P2\n---\n# s\n",
        )
        .unwrap();
        let (_tmp, work) = repo();
        let report = collect(&[work], &no_prs);
        assert!(pending(&report, "SP s1 in Doing"));
        assert!(!has(&report.done, "none in Doing"));
    }

    #[test]
    fn bad_arguments_are_rejected() {
        assert!(parse_repos(&["--nope".into()]).is_err());
        assert!(parse_repos(&["--repo".into()]).is_err());
        assert_eq!(parse_repos(&[]).unwrap(), vec![PathBuf::from(".")]);
    }

    #[test]
    fn squash_merged_pr_counts_as_integrated_after_trunk_moves() {
        let _central = CentralRoot::new("closeout");
        let (_tmp, work) = repo();
        sh(&work, &["checkout", "-qb", "agent/done"]);
        fs::write(work.join("a"), "2\n").unwrap();
        sh(&work, &["commit", "-qam", "change"]);
        let tip = line(&work, &["rev-parse", "HEAD"]).unwrap();
        sh(&work, &["checkout", "-q", "main"]);
        fs::write(work.join("a"), "3\n").unwrap();
        sh(&work, &["commit", "-qam", "squash and follow up"]);
        let merged = format!(
            r#"[{{"headRefName":"agent/done","headRefOid":"{tip}","baseRefName":"main"}}]"#
        );
        let elsewhere = merged.replace(r#""baseRefName":"main""#, r#""baseRefName":"agent/other""#);
        let gh = |_: &Path, state: &str| -> Result<String, String> {
            Ok(if state == "merged" {
                merged.clone()
            } else {
                "[]".into()
            })
        };
        let report = collect(std::slice::from_ref(&work), &gh);
        assert!(pending(&report, "branch agent/done is already in main"));
        let stacked = |_: &Path, state: &str| -> Result<String, String> {
            Ok(if state == "merged" {
                elsewhere.clone()
            } else {
                "[]".into()
            })
        };
        let report = collect(std::slice::from_ref(&work), &stacked);
        assert!(!pending(&report, "branch agent/done is already in main"));

        sh(&work, &["checkout", "-q", "agent/done"]);
        fs::write(work.join("b"), "new\n").unwrap();
        sh(&work, &["add", "b"]);
        sh(&work, &["commit", "-qm", "after the merge"]);
        sh(&work, &["checkout", "-q", "main"]);
        let report = collect(&[work], &gh);
        assert!(has(&report.decisions, "keep or delete branch agent/done"));
    }
}
