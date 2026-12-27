use serde_json::Value;
use std::process::Command;

pub type Gh<'a> = dyn Fn(&[&str]) -> Result<String, String> + 'a;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Risk {
    pub number: u64,
    pub head: String,
    pub files: Vec<String>,
}

impl Risk {
    fn short_head(&self) -> &str {
        self.head.get(..7).unwrap_or(&self.head)
    }

    pub fn message(&self) -> String {
        format!(
            "PR #{n} touches risk paths ({files}); ask the user with AskUserQuestion, naming #{n} and commit {head} in the question; only after an answer starting with Sim or Yes run `gh pr merge {n}`",
            n = self.number,
            files = self.files.join(", "),
            head = self.short_head()
        )
    }
}

pub fn gh_in(dir: &str) -> impl Fn(&[&str]) -> Result<String, String> + '_ {
    move |args: &[&str]| {
        let out = Command::new("gh")
            .args(args)
            .current_dir(dir)
            .output()
            .map_err(|e| format!("gh not runnable: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

fn patterns(gh: &Gh, slug: &str, base: &str) -> Result<Vec<glob::Pattern>, String> {
    let path = format!("repos/{slug}/contents/kaizen.config.json?ref={base}");
    let raw = match gh(&[
        "api",
        &path,
        "-H",
        "Accept: application/vnd.github.raw+json",
    ]) {
        Ok(raw) => raw,
        Err(e) if e.contains("HTTP 404") => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let config: Value = serde_json::from_str(&raw).map_err(|e| format!("base config: {e}"))?;
    let Some(listed) = config.get("riskPaths") else {
        return Ok(Vec::new());
    };
    listed
        .as_array()
        .ok_or("riskPaths must be a list")?
        .iter()
        .map(|p| {
            let text = p.as_str().ok_or("riskPaths entries must be text")?;
            glob::Pattern::new(text).map_err(|e| format!("riskPaths {text}: {e}"))
        })
        .collect()
}

pub fn assess(gh: &Gh, selector: Option<&str>, repo: Option<&str>) -> Result<Option<Risk>, String> {
    let mut args = vec!["pr", "view"];
    args.extend(selector);
    if let Some(repo) = repo {
        args.extend(["--repo", repo]);
    }
    args.extend(["--json", "number,headRefOid,baseRefName,changedFiles,url"]);
    let pr: Value = serde_json::from_str(&gh(&args)?).map_err(|e| format!("pr view: {e}"))?;
    let text = |key: &str| pr[key].as_str().filter(|v| !v.is_empty());
    let (Some(url), Some(base), Some(head), Some(number), Some(changed)) = (
        text("url"),
        text("baseRefName"),
        text("headRefOid"),
        pr["number"].as_u64(),
        pr["changedFiles"].as_u64(),
    ) else {
        return Err("pr view: missing fields".into());
    };
    let slug = url.split('/').skip(3).take(2).collect::<Vec<_>>().join("/");
    let patterns = patterns(gh, &slug, base)?;
    if patterns.is_empty() {
        return Ok(None);
    }
    let path = format!("repos/{slug}/pulls/{number}/files");
    let listed = gh(&[
        "api",
        &path,
        "--paginate",
        "--jq",
        r#".[] | [.filename, .previous_filename // ""] | @tsv"#,
    ])?;
    let rows: Vec<&str> = listed.lines().filter(|l| !l.trim().is_empty()).collect();
    if rows.len() as u64 != changed {
        return Err(format!("file list incomplete: {} of {changed}", rows.len()));
    }
    let files: Vec<String> = rows
        .iter()
        .flat_map(|row| row.split('\t'))
        .filter(|f| !f.is_empty() && patterns.iter().any(|p| p.matches(f)))
        .map(String::from)
        .collect();
    Ok((!files.is_empty()).then(|| Risk {
        number,
        head: head.to_string(),
        files,
    }))
}

fn names_pr(question: &str, number: u64) -> bool {
    let tag = format!("#{number}");
    question
        .match_indices(&tag)
        .any(|(at, _)| !question[at + tag.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

pub fn approved(transcript: &str, risk: &Risk) -> bool {
    transcript
        .lines()
        .filter(|l| l.contains("\"answers\""))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|row| row["type"] == "user")
        .any(|row| {
            row["toolUseResult"]["answers"]
                .as_object()
                .into_iter()
                .flatten()
                .any(|(question, answer)| {
                    let answer = answer.as_str().unwrap_or("").trim().to_lowercase();
                    let word: String = answer.chars().take_while(|c| c.is_alphabetic()).collect();
                    (word == "sim" || word == "yes")
                        && names_pr(question, risk.number)
                        && question.contains(risk.short_head())
                })
        })
}
