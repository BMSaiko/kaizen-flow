use serde_json::Value;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const VALUE_FLAGS: [&str; 6] = [
    "--author-email",
    "--body",
    "--body-file",
    "--match-head-commit",
    "--subject",
    "--repo",
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CiTarget {
    pub dir: Option<String>,
    pub selector: Option<String>,
    pub repo: Option<String>,
}

impl CiTarget {
    pub(crate) fn describe(&self) -> String {
        let pr = self.selector.as_deref().unwrap_or("do ramo atual");
        let place = self
            .repo
            .as_deref()
            .or(self.dir.as_deref())
            .unwrap_or("diretório por resolver");
        format!("PR {pr}, {place}")
    }

    fn working_dir(&self) -> Option<&str> {
        let portable = self.repo.is_some()
            || self
                .selector
                .as_deref()
                .is_some_and(|s| s.starts_with("https://"));
        self.dir.as_deref().or(portable.then_some("/"))
    }
}

pub(crate) fn merge_target(
    seg: &[String],
    dir: Option<&str>,
    expand: &dyn Fn(&str) -> String,
) -> Option<CiTarget> {
    let mut positionals: Vec<&str> = Vec::new();
    let mut repo = None;
    let mut i = 1;
    while i < seg.len() {
        let tok = seg[i].as_str();
        i += 1;
        if tok.contains(['<', '>']) {
            if tok.ends_with(['<', '>']) {
                i += 1;
            }
            continue;
        }
        if let Some(value) = tok.strip_prefix("--repo=") {
            repo = Some(value.to_string());
        } else if VALUE_FLAGS.contains(&tok) {
            if tok == "--repo" {
                repo = seg.get(i).cloned();
            }
            i += 1;
        } else if tok.starts_with("--") {
            continue;
        } else if let Some(cluster) = tok.strip_prefix('-') {
            if let Some(at) = cluster.find(['A', 'b', 'F', 't', 'R']) {
                let attached = &cluster[at + 1..];
                let is_repo = cluster[at..].starts_with('R');
                if attached.is_empty() {
                    if is_repo {
                        repo = seg.get(i).cloned();
                    }
                    i += 1;
                } else if is_repo {
                    repo = Some(attached.trim_start_matches('=').to_string());
                }
            }
        } else {
            positionals.push(tok);
        }
    }
    if positionals.len() < 2 || positionals[0] != "pr" || positionals[1] != "merge" {
        return None;
    }
    Some(CiTarget {
        dir: dir.map(String::from),
        selector: positionals.get(2).map(|s| expand(s)),
        repo: repo.map(|r| expand(&r)),
    })
}

pub fn checks_green(target: &CiTarget) -> bool {
    let Some(dir) = target.working_dir() else {
        return false;
    };
    let mut cmd = Command::new("gh");
    cmd.args(["pr", "checks"]);
    if let Some(selector) = &target.selector {
        cmd.arg(selector);
    }
    if let Some(repo) = &target.repo {
        cmd.args(["--repo", repo]);
    }
    let Ok(mut child) = cmd
        .args(["--json", "state"])
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let mut stdout = child.stdout.take();
    let deadline = Instant::now() + Duration::from_secs(60);
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stdout.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let rc = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    };
    let bytes = reader.join().unwrap_or_default();
    rc == Some(0) && states_green(&bytes)
}

fn states_green(json: &[u8]) -> bool {
    let Ok(Value::Array(checks)) = serde_json::from_slice::<Value>(json) else {
        return false;
    };
    !checks.is_empty()
        && checks.iter().all(|c| {
            matches!(
                c.get("state").and_then(Value::as_str),
                Some("SUCCESS" | "SKIPPED" | "NEUTRAL")
            )
        })
}

#[cfg(test)]
mod tests {
    use super::states_green;

    #[test]
    fn neutral_and_skipped_are_green_but_pending_failed_or_empty_are_not() {
        assert!(states_green(
            br#"[{"state":"SUCCESS"},{"state":"NEUTRAL"},{"state":"SKIPPED"}]"#
        ));
        for bad in [
            &br#"[{"state":"SUCCESS"},{"state":"IN_PROGRESS"}]"#[..],
            br#"[{"state":"SUCCESS"},{"state":"FAILURE"}]"#,
            br#"[{"state":"CANCELLED"}]"#,
            br#"[{}]"#,
            b"[]",
            b"",
        ] {
            assert!(!states_green(bad), "{}", String::from_utf8_lossy(bad));
        }
    }
}
