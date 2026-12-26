//! Merge policy for `kf pr-watch`/`pr-fechar`: head-rollup assessment of `BLOCKED` merge state, automation-thread filter and previous-CI history (maps pstack `poteto-mode/scripts/watch-pr/policy.ts`).

use crate::proc;
use serde_json::Value;
use std::time::Duration;

pub const AUTOMATION_TOKENS: [&str; 4] = [
    "bugbot",
    "security review",
    "pr review automation",
    "review automation",
];

const PR_VIEW_FIELDS: &str =
    "state,mergeable,mergeStateStatus,reviewDecision,statusCheckRollup,headRefOid";

const COMMIT_STATUS_QUERY: &str = "query PrCommitStatuses($owner: String!, $repo: String!, $pr: Int!) { repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { commits(last: 50) { nodes { commit { oid statusCheckRollup { state } } } } } } }";

const REVIEW_THREADS_QUERY: &str = "query ReviewThreads($owner: String!, $repo: String!, $pr: Int!) { repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { reviewThreads(first: 100) { nodes { isResolved comments(first: 1) { nodes { body author { login } } } } } } } }";

#[derive(Debug)]
pub struct GhError(pub String);

#[derive(Clone, Debug, PartialEq)]
pub struct CommitRollup {
    pub oid: String,
    pub state: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewThread {
    pub author: String,
    pub title: String,
    pub resolved: bool,
}

pub trait GitHubReader {
    fn pull_request(&mut self, pr: &str, repo: Option<&str>) -> Result<Value, GhError>;
    fn commit_rollups(
        &mut self,
        pr: &str,
        repo: Option<&str>,
    ) -> Result<Vec<CommitRollup>, GhError>;
    fn review_threads(
        &mut self,
        pr: &str,
        repo: Option<&str>,
    ) -> Result<Vec<ReviewThread>, GhError>;
}

#[derive(Debug, PartialEq)]
pub enum Decision {
    Refused(String),
    Allowed,
}

#[derive(Debug)]
pub struct Assessment {
    pub decision: Decision,
    pub had_previous_passing_ci: bool,
    pub head_rollup_state: Option<String>,
}

pub fn assess_github_merge(merge_state_status: &str, head_rollup: Option<&str>) -> Decision {
    if merge_state_status != "BLOCKED" {
        return Decision::Allowed;
    }
    match head_rollup {
        Some(s) if s == "ERROR" || s == "FAILURE" => {
            Decision::Refused(format!("merge state BLOCKED with head rollup {s}"))
        }
        _ => Decision::Allowed,
    }
}

pub fn head_rollup_state(rollups: &[CommitRollup], head_oid: Option<&str>) -> Option<String> {
    let oid = head_oid?;
    rollups
        .iter()
        .find(|c| c.oid == oid)
        .and_then(|c| c.state.clone())
}

pub fn had_previous_passing_ci(rollups: &[CommitRollup], head_oid: Option<&str>) -> bool {
    rollups
        .iter()
        .any(|c| Some(c.oid.as_str()) != head_oid && c.state.as_deref() == Some("SUCCESS"))
}

pub fn is_automation_thread(thread: &ReviewThread) -> bool {
    let author = thread.author.to_lowercase();
    let title = thread.title.to_lowercase();
    AUTOMATION_TOKENS
        .iter()
        .any(|t| author.contains(t) || title.contains(t))
}

pub fn human_threads(threads: &[ReviewThread]) -> Vec<&ReviewThread> {
    threads
        .iter()
        .filter(|t| !t.resolved && !is_automation_thread(t))
        .collect()
}

pub fn assess(pr: &Value, rollups: &[CommitRollup], threads: &[ReviewThread]) -> Assessment {
    let head_oid = pr.get("headRefOid").and_then(Value::as_str);
    let head = head_rollup_state(rollups, head_oid);
    let had_previous = had_previous_passing_ci(rollups, head_oid);
    let humans = human_threads(threads);
    let decision = if !humans.is_empty() {
        let n = humans.len();
        Decision::Refused(format!("{n} unresolved human review thread(s)"))
    } else {
        let mss = pr
            .get("mergeStateStatus")
            .and_then(Value::as_str)
            .unwrap_or("");
        assess_github_merge(mss, head.as_deref())
    };
    Assessment {
        decision,
        had_previous_passing_ci: had_previous,
        head_rollup_state: head,
    }
}

pub fn pr_number(pr: &str) -> Option<i64> {
    let v = pr.trim();
    if let Ok(n) = v.parse::<i64>() {
        return Some(n);
    }
    let (_, after) = v.rsplit_once("/pull/")?;
    after.trim_end_matches('/').parse::<i64>().ok()
}

pub fn parse_owner_repo(url: &str) -> Option<(String, String)> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let (skip_host, path) = if let Some(r) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    {
        (true, r)
    } else if let Some(r) = url.strip_prefix("ssh://") {
        (true, r)
    } else {
        let r = url.strip_prefix("git@")?;
        (false, r.split_once(':')?.1)
    };
    let mut parts = path.split('/');
    if skip_host {
        parts.next()?;
    }
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.to_string();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner, repo))
}

pub fn parse_commit_rollups(v: &Value) -> Vec<CommitRollup> {
    v.pointer("/data/repository/pullRequest/commits/nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|n| {
                    let oid = n
                        .pointer("/commit/oid")
                        .and_then(Value::as_str)?
                        .to_string();
                    let state = n
                        .pointer("/commit/statusCheckRollup/state")
                        .and_then(Value::as_str)
                        .map(String::from);
                    Some(CommitRollup { oid, state })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_review_threads(v: &Value) -> Vec<ReviewThread> {
    v.pointer("/data/repository/pullRequest/reviewThreads/nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .map(|n| {
                    let resolved = n
                        .get("isResolved")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let comment = n.pointer("/comments/nodes/0");
                    let author = comment
                        .and_then(|c| c.pointer("/author/login"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let title = comment
                        .and_then(|c| c.get("body"))
                        .and_then(Value::as_str)
                        .map(|b| b.lines().next().unwrap_or("").to_string())
                        .unwrap_or_default();
                    ReviewThread {
                        author,
                        title,
                        resolved,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub struct GhReader;

impl GhReader {
    fn gh(&self, argv: &[&str], repo: Option<&str>) -> Result<String, GhError> {
        let s = proc::run(argv, repo, Duration::from_secs(60)).map_err(GhError)?;
        if s.rc != 0 {
            let m = s.stderr.trim();
            return Err(GhError(if m.is_empty() {
                "gh failed".into()
            } else {
                m.to_string()
            }));
        }
        Ok(s.stdout)
    }

    fn graphql(&self, query: &str, pr: &str, repo: Option<&str>) -> Result<Value, GhError> {
        let g = proc::run(
            &["git", "remote", "get-url", "origin"],
            repo,
            Duration::from_secs(30),
        )
        .map_err(GhError)?;
        if g.rc != 0 {
            return Err(GhError("git remote get-url origin failed".into()));
        }
        let url = g.stdout.trim().to_string();
        let Some((owner, name)) = parse_owner_repo(&url) else {
            return Ok(Value::Null);
        };
        let number =
            pr_number(pr).ok_or_else(|| GhError(format!("cannot parse PR number from '{pr}'")))?;
        let q = format!("query={query}");
        let o = format!("owner={owner}");
        let r = format!("repo={name}");
        let p = format!("pr={number}");
        let out = self.gh(
            &[
                "gh", "api", "graphql", "-f", &q, "-f", &o, "-f", &r, "-F", &p,
            ],
            repo,
        )?;
        serde_json::from_str(&out).map_err(|e| GhError(format!("invalid JSON: {e}")))
    }
}

impl GitHubReader for GhReader {
    fn pull_request(&mut self, pr: &str, repo: Option<&str>) -> Result<Value, GhError> {
        let out = self.gh(&["gh", "pr", "view", pr, "--json", PR_VIEW_FIELDS], repo)?;
        serde_json::from_str(&out).map_err(|e| GhError(format!("invalid JSON: {e}")))
    }

    fn commit_rollups(
        &mut self,
        pr: &str,
        repo: Option<&str>,
    ) -> Result<Vec<CommitRollup>, GhError> {
        let v = self.graphql(COMMIT_STATUS_QUERY, pr, repo)?;
        Ok(parse_commit_rollups(&v))
    }

    fn review_threads(
        &mut self,
        pr: &str,
        repo: Option<&str>,
    ) -> Result<Vec<ReviewThread>, GhError> {
        let v = self.graphql(REVIEW_THREADS_QUERY, pr, repo)?;
        Ok(parse_review_threads(&v))
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::collections::VecDeque;

    pub struct MockReader {
        pub responses: VecDeque<Result<Value, GhError>>,
        pub always: Option<Value>,
        pub rollups: Vec<CommitRollup>,
        pub threads: Vec<ReviewThread>,
    }

    impl MockReader {
        pub fn constant(v: Value) -> Self {
            MockReader {
                responses: VecDeque::new(),
                always: Some(v),
                rollups: vec![],
                threads: vec![],
            }
        }

        pub fn queue(responses: Vec<Result<Value, GhError>>) -> Self {
            MockReader {
                responses: responses.into(),
                always: None,
                rollups: vec![],
                threads: vec![],
            }
        }

        pub fn with_policy(
            mut self,
            rollups: Vec<CommitRollup>,
            threads: Vec<ReviewThread>,
        ) -> Self {
            self.rollups = rollups;
            self.threads = threads;
            self
        }
    }

    impl GitHubReader for MockReader {
        fn pull_request(&mut self, _: &str, _: Option<&str>) -> Result<Value, GhError> {
            if let Some(v) = &self.always {
                return Ok(v.clone());
            }
            self.responses
                .pop_front()
                .unwrap_or(Err(GhError("exhausted".into())))
        }

        fn commit_rollups(
            &mut self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<CommitRollup>, GhError> {
            Ok(self.rollups.clone())
        }

        fn review_threads(
            &mut self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<ReviewThread>, GhError> {
            Ok(self.threads.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::MockReader;
    use super::*;
    use serde_json::json;

    fn thread(author: &str, title: &str, resolved: bool) -> ReviewThread {
        ReviewThread {
            author: author.into(),
            title: title.into(),
            resolved,
        }
    }

    #[test]
    fn assess_github_merge_branches() {
        assert_eq!(assess_github_merge("CLEAN", None), Decision::Allowed);
        assert_eq!(
            assess_github_merge("BLOCKED", Some("SUCCESS")),
            Decision::Allowed
        );
        assert_eq!(
            assess_github_merge("BLOCKED", Some("PENDING")),
            Decision::Allowed
        );
        assert_eq!(assess_github_merge("BLOCKED", None), Decision::Allowed);
        assert!(matches!(
            assess_github_merge("BLOCKED", Some("FAILURE")),
            Decision::Refused(_)
        ));
        assert!(matches!(
            assess_github_merge("BLOCKED", Some("ERROR")),
            Decision::Refused(_)
        ));
    }

    #[test]
    fn head_rollup_and_previous_passing() {
        let rollups = vec![
            CommitRollup {
                oid: "head".into(),
                state: Some("FAILURE".into()),
            },
            CommitRollup {
                oid: "prev".into(),
                state: Some("SUCCESS".into()),
            },
            CommitRollup {
                oid: "older".into(),
                state: None,
            },
        ];
        assert_eq!(
            head_rollup_state(&rollups, Some("head")).as_deref(),
            Some("FAILURE")
        );
        assert_eq!(head_rollup_state(&rollups, Some("missing")), None);
        assert_eq!(head_rollup_state(&rollups, None), None);
        assert!(had_previous_passing_ci(&rollups, Some("head")));
        assert!(!had_previous_passing_ci(
            &[CommitRollup {
                oid: "head".into(),
                state: Some("SUCCESS".into()),
            }],
            Some("head")
        ));
    }

    #[test]
    fn automation_thread_filter() {
        assert!(is_automation_thread(&thread("bugbot[bot]", "", false)));
        assert!(is_automation_thread(&thread(
            "alice",
            "Security Review findings",
            false
        )));
        assert!(is_automation_thread(&thread(
            "alice",
            "PR Review Automation run",
            false
        )));
        assert!(is_automation_thread(&thread(
            "alice",
            "review automation note",
            false
        )));
        assert!(!is_automation_thread(&thread("alice", "please fix", false)));
        assert_eq!(
            human_threads(&[
                thread("bugbot[bot]", "", false),
                thread("alice", "fix", false),
                thread("bob", "done", true),
            ])
            .len(),
            1
        );
    }

    #[test]
    fn assess_combines_facts() {
        let rollups = vec![CommitRollup {
            oid: "head".into(),
            state: Some("FAILURE".into()),
        }];
        let pr = json!({"mergeStateStatus": "BLOCKED", "headRefOid": "head"});
        let a = assess(&pr, &rollups, &[]);
        assert!(matches!(a.decision, Decision::Refused(_)));
        assert!(!a.had_previous_passing_ci);
        assert_eq!(a.head_rollup_state.as_deref(), Some("FAILURE"));

        let pr_clean = json!({"mergeStateStatus": "CLEAN"});
        let a_automation = assess(&pr_clean, &[], &[thread("bugbot[bot]", "", false)]);
        assert_eq!(a_automation.decision, Decision::Allowed);

        let a_human = assess(&pr_clean, &[], &[thread("alice", "fix", false)]);
        assert!(matches!(a_human.decision, Decision::Refused(_)));

        let a_resolved = assess(&pr_clean, &[], &[thread("alice", "fix", true)]);
        assert_eq!(a_resolved.decision, Decision::Allowed);
    }

    #[test]
    fn parse_helpers() {
        assert_eq!(pr_number("42"), Some(42));
        assert_eq!(pr_number("https://github.com/a/b/pull/7/"), Some(7));
        assert_eq!(pr_number("--admin"), None);
        assert_eq!(
            parse_owner_repo("https://github.com/owner/repo"),
            Some(("owner".into(), "repo".into()))
        );
        assert_eq!(
            parse_owner_repo("git@github.com:owner/repo.git"),
            Some(("owner".into(), "repo".into()))
        );
        assert_eq!(parse_owner_repo("nonsense"), None);
        let v = json!({"data":{"repository":{"pullRequest":{"commits":{"nodes":[{"commit":{"oid":"abc","statusCheckRollup":{"state":"SUCCESS"}}}]}}}}});
        let r = parse_commit_rollups(&v);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].oid, "abc");
        assert_eq!(r[0].state.as_deref(), Some("SUCCESS"));
        let t = json!({"data":{"repository":{"pullRequest":{"reviewThreads":{"nodes":[{"isResolved":false,"comments":{"nodes":[{"body":"line1\nline2","author":{"login":"alice"}}]}}]}}}}});
        let th = parse_review_threads(&t);
        assert_eq!(th.len(), 1);
        assert_eq!(th[0].author, "alice");
        assert_eq!(th[0].title, "line1");
        assert!(!th[0].resolved);
    }

    #[test]
    fn gh_reader_local_remote_yields_no_facts() {
        let dir = std::env::temp_dir().join(format!("kf-merge-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
        };
        assert!(git(&["init", "-q"]).status.success());
        let origin = dir.join("origin.git");
        assert!(git(&["remote", "add", "origin", origin.to_str().unwrap()])
            .status
            .success());
        let path = dir.to_str().unwrap();
        let mut r = GhReader;
        assert!(r.commit_rollups("7", Some(path)).unwrap().is_empty());
        assert!(r.review_threads("7", Some(path)).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mock_reader_serves_facts() {
        let mut r = MockReader::constant(json!({"state": "OPEN"})).with_policy(
            vec![CommitRollup {
                oid: "h".into(),
                state: Some("SUCCESS".into()),
            }],
            vec![thread("alice", "x", false)],
        );
        assert_eq!(r.pull_request("1", None).unwrap()["state"], "OPEN");
        assert_eq!(r.commit_rollups("1", None).unwrap().len(), 1);
        assert_eq!(r.review_threads("1", None).unwrap().len(), 1);
        let mut q = MockReader::queue(vec![Ok(json!({}))]);
        assert!(q.pull_request("1", None).is_ok());
        assert!(q.pull_request("1", None).is_err());
    }
}
