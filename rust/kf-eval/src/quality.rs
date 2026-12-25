use crate::activation::prepare_trial;
use crate::model::Model;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MAX_SCORE: u64 = 10;

#[derive(Debug)]
pub struct Case {
    pub name: String,
    pub input: String,
}

#[derive(Debug)]
pub struct Score {
    pub case: String,
    pub model: String,
    pub score: f64,
}

pub fn load_cases(repo: &Path, skill: &str) -> Result<Vec<Case>, String> {
    let dir = repo.join("casos").join(skill);
    let entries =
        std::fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .filter(|p| p.file_name().is_some_and(|n| n != "rubrica.md"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no cases in {}", dir.display()));
    }
    paths
        .iter()
        .map(|path| {
            Ok(Case {
                name: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                input: std::fs::read_to_string(path).map_err(|e| e.to_string())?,
            })
        })
        .collect()
}

fn rubric(
    repo: &Path,
    skill: &str,
    cases: &[Case],
    judge: &str,
    model: &dyn Model,
) -> Result<String, String> {
    let path = repo.join("casos").join(skill).join("rubrica.md");
    if let Ok(text) = std::fs::read_to_string(&path) {
        return Ok(text);
    }
    let instructions =
        std::fs::read_to_string(repo.join("core/skills").join(skill).join("SKILL.md"))
            .map_err(|e| format!("cannot read the skill: {e}"))?;
    let inputs: Vec<&str> = cases.iter().map(|c| c.input.as_str()).collect();
    let prompt = format!(
        "Write a short grading rubric, in Markdown, worth {MAX_SCORE} points in total, for answers that follow these instructions.\n\n{instructions}\n\nExample requests:\n{}\n\nReply with the rubric only.",
        inputs.join("\n")
    );
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let text = model.ask(dir.path(), judge, &prompt, false)?.text;
    if text.trim().is_empty() {
        return Err("the rubric came back empty".into());
    }
    std::fs::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(text)
}

pub fn judge_prompt(rubric: &str, output: &str) -> String {
    format!(
        "Grade the answer below with the rubric. Reply with JSON only: {{\"score\": <number 0 to {MAX_SCORE}>, \"reason\": \"<one line>\"}}.\n\nRUBRIC\n{rubric}\n\nANSWER\n{output}"
    )
}

pub fn parse_score(text: &str) -> Result<f64, String> {
    let start = text.find('{');
    let end = text.rfind('}');
    let body = match (start, end) {
        (Some(a), Some(b)) if a < b => &text[a..=b],
        _ => return Err("the judge returned no JSON".into()),
    };
    let value: Value =
        serde_json::from_str(body).map_err(|e| format!("invalid judge JSON: {e}"))?;
    value["score"]
        .as_f64()
        .filter(|s| (0.0..=MAX_SCORE as f64).contains(s))
        .ok_or_else(|| format!("the judge score is out of range: {body}"))
}

pub fn evaluate(
    repo: &Path,
    skill: &str,
    models: &[String],
    judge: &str,
    model: &dyn Model,
) -> Result<Vec<Score>, String> {
    let cases = load_cases(repo, skill)?;
    let rubric = rubric(repo, skill, &cases, judge, model)?;
    let mut scores = Vec::new();
    for case in &cases {
        for name in models {
            let dir = prepare_trial(repo)?;
            let prompt = format!("/{skill} {}", case.input.trim());
            let answer = model.ask(dir.path(), name, &prompt, false)?;
            let blind = tempfile::tempdir().map_err(|e| e.to_string())?;
            let verdict = model.ask(
                blind.path(),
                judge,
                &judge_prompt(&rubric, &answer.text),
                false,
            )?;
            scores.push(Score {
                case: case.name.clone(),
                model: name.clone(),
                score: parse_score(&verdict.text)?,
            });
        }
    }
    Ok(scores)
}

pub fn render(scores: &[Score], as_json: bool) -> String {
    let total: f64 = scores.iter().map(|s| s.score).sum();
    let max = MAX_SCORE * scores.len() as u64;
    if as_json {
        let rows: Vec<Value> = scores
            .iter()
            .map(|s| json!({"case": s.case, "model": s.model, "score": s.score, "max": MAX_SCORE}))
            .collect();
        return format!("{}\n", json!({"rows": rows, "total": total, "max": max}));
    }
    let mut out = String::from("caso | modelo | pontuação | máx\n");
    for s in scores {
        out.push_str(&format!(
            "{} | {} | {} | {MAX_SCORE}\n",
            s.case, s.model, s.score
        ));
    }
    out.push_str(&format!("total: {total}/{max}\n"));
    out
}
