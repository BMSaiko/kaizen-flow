pub mod activation;

use std::path::PathBuf;
use std::time::Duration;

pub const USAGE: &str = "usage: kf eval --ativacao [skill] [--modelos m] [--jobs N] [--repeat N] [--repo DIR] [--dry-run]\n";

pub fn run(args: &[String]) -> (String, String, i32) {
    match execute(args) {
        Ok((out, rc)) => (out, String::new(), rc),
        Err(message) => (String::new(), format!("kf eval: {message}\n{USAGE}"), 2),
    }
}

fn execute(args: &[String]) -> Result<(String, i32), String> {
    let mut activation_mode = false;
    let mut dry_run = false;
    let mut only = None;
    let mut model = "sonnet".to_string();
    let mut jobs = 4;
    let mut repeat = None;
    let mut repo = PathBuf::from(".");
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--ativacao" => activation_mode = true,
            "--dry-run" => dry_run = true,
            "--modelos" => model = value()?.clone(),
            "--jobs" => jobs = value()?.parse().map_err(|_| "--jobs needs a number")?,
            "--repeat" => {
                repeat = Some(value()?.parse().map_err(|_| "--repeat needs a number")?)
            }
            "--repo" => repo = PathBuf::from(value()?),
            name if !name.starts_with('-') && only.is_none() => only = Some(name.to_string()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if !activation_mode {
        return Err("only --ativacao is available".into());
    }
    let file = repo.join("casos/ativacao.toml");
    let text = std::fs::read_to_string(&file)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let mut cases = activation::load_cases(&text)?;
    cases.repeat = repeat.filter(|n| *n > 0).unwrap_or(cases.repeat);
    if dry_run {
        let mut out = String::new();
        for skill in cases.skill.iter().filter(|s| only.as_ref().is_none_or(|o| *o == s.name)) {
            let phrases = skill.yes.len() + skill.no.len();
            out.push_str(&format!(
                "{} | {model} | {phrases} phrases x {}\n",
                skill.name, cases.repeat
            ));
        }
        return Ok((out, 0));
    }
    let runner = activation::Claude {
        binary: "claude".into(),
        model,
        timeout: Duration::from_secs(180),
    };
    let report = activation::evaluate(&cases, only.as_deref(), &repo, &runner, jobs)?;
    let rc = i32::from(!report.passed());
    Ok((activation::render(&report), rc))
}
