pub mod activation;
pub mod flow;
pub mod model;
pub mod quality;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const USAGE: &str = "usage: kf eval <skill> [--modelos a,b] [--juiz m] [--dry-run] [--json] [--repo DIR]\n       kf eval --ativacao [skill] [--modelos m] [--jobs N] [--repeat N] [--dry-run] [--repo DIR]\n       kf eval run --ref A --ref B [--ruido 0.2] [--repeat N] [--orcamento USD] [--modelos m] [--tarefa a,b] [--dry-run] [--json]\n       kf eval guard --base REF [--repo DIR]\n";

struct Options {
    words: Vec<String>,
    activation: bool,
    dry_run: bool,
    json: bool,
    models: Vec<String>,
    judge: String,
    jobs: usize,
    repeat: Option<usize>,
    refs: Vec<String>,
    noise: f64,
    budget: f64,
    base: Option<String>,
    repo: PathBuf,
    tasks: Vec<String>,
}

fn number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("{flag} needs a number"))
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        words: Vec::new(),
        activation: false,
        dry_run: false,
        json: false,
        models: Vec::new(),
        judge: "sonnet".into(),
        jobs: 4,
        repeat: None,
        refs: Vec::new(),
        noise: 0.2,
        budget: 5.0,
        base: None,
        repo: PathBuf::from("."),
        tasks: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--ativacao" => o.activation = true,
            "--dry-run" => o.dry_run = true,
            "--json" => o.json = true,
            "--modelos" => o.models = value()?.split(',').map(str::to_string).collect(),
            "--juiz" => o.judge = value()?.clone(),
            "--jobs" => o.jobs = number(arg, value()?)?,
            "--repeat" => o.repeat = Some(number::<usize>(arg, value()?)?.max(1)),
            "--ref" => o.refs.push(value()?.clone()),
            "--ruido" => o.noise = number(arg, value()?)?,
            "--orcamento" => o.budget = number(arg, value()?)?,
            "--tarefa" => o.tasks = value()?.split(',').map(str::to_string).collect(),
            "--base" => o.base = Some(value()?.clone()),
            "--repo" => o.repo = PathBuf::from(value()?),
            word if !word.starts_with('-') => o.words.push(word.to_string()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if o.models.is_empty() {
        o.models.push("sonnet".into());
    }
    Ok(o)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let outcome =
        parse(args).and_then(
            |o| match (o.activation, o.words.first().map(String::as_str)) {
                (true, only) => activate(&o, only),
                (false, Some("run")) => compare(&o),
                (false, Some("guard")) => guard(&o),
                (false, Some(skill)) => score(&o, skill),
                (false, None) => Err("name a skill, --ativacao, run or guard".into()),
            },
        );
    match outcome {
        Ok((out, rc)) => (out, String::new(), rc),
        Err(message) => (String::new(), format!("kf eval: {message}\n{USAGE}"), 2),
    }
}

fn activate(o: &Options, only: Option<&str>) -> Result<(String, i32), String> {
    let file = o.repo.join("casos/ativacao.toml");
    let text = std::fs::read_to_string(&file)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let mut cases = activation::load_cases(&text)?;
    cases.repeat = o.repeat.unwrap_or(cases.repeat);
    let model = o.models[0].clone();
    if o.dry_run {
        let out = cases
            .skill
            .iter()
            .filter(|s| only.is_none_or(|name| name == s.name))
            .map(|s| {
                format!(
                    "{} | {model} | {} phrases x {}\n",
                    s.name,
                    s.yes.len() + s.no.len(),
                    cases.repeat
                )
            })
            .collect();
        return Ok((out, 0));
    }
    let runner = activation::Claude {
        binary: "claude".into(),
        model,
        timeout: Duration::from_secs(180),
    };
    let report = activation::evaluate(&cases, only, &o.repo, &runner, o.jobs)?;
    let rc = i32::from(!report.passed());
    Ok((activation::render(&report), rc))
}

fn score(o: &Options, skill: &str) -> Result<(String, i32), String> {
    if o.dry_run {
        let cases = quality::load_cases(&o.repo, skill)?;
        let out = cases
            .iter()
            .flat_map(|c| o.models.iter().map(move |m| format!("{} | {m}\n", c.name)))
            .collect();
        return Ok((out, 0));
    }
    let cli = model::Cli {
        timeout: Duration::from_secs(600),
    };
    let scores = quality::evaluate(&o.repo, skill, &o.models, &o.judge, &cli)?;
    Ok((quality::render(&scores, o.json), 0))
}

fn code_root() -> PathBuf {
    std::env::var("SB_CODE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            Path::new(&std::env::var("HOME").unwrap_or_default()).join("Documents/code")
        })
}

fn compare(o: &Options) -> Result<(String, i32), String> {
    let [a, b] = o.refs.as_slice() else {
        return Err("run needs --ref twice".into());
    };
    let mut tasks = flow::load_tasks(&o.repo)?;
    tasks.retain(|t| o.tasks.is_empty() || o.tasks.contains(&t.id));
    if tasks.is_empty() {
        return Err("no task matches --tarefa".into());
    }
    let repeat = o.repeat.unwrap_or(3);
    if o.dry_run {
        let out = tasks
            .iter()
            .map(|t| format!("{} | {a} vs {b} | x {repeat}\n", t.id))
            .collect();
        return Ok((out, 0));
    }
    let flow_root = std::fs::canonicalize(&o.repo).map_err(|e| e.to_string())?;
    let root = code_root();
    let plan = flow::Plan {
        flow: &flow_root,
        code_root: &root,
        refs: [a.clone(), b.clone()],
        repeat,
        budget: o.budget,
        model: o.models[0].clone(),
    };
    let cli = model::Cli {
        timeout: Duration::from_secs(900),
    };
    let (trials, complete) = flow::run(&plan, &tasks, &cli)?;
    let arms = [flow::summarize(&trials, 0), flow::summarize(&trials, 1)];
    let accepted = complete && flow::accept(&arms[0], &arms[1], o.noise);
    let out = if o.json {
        let rows: Vec<_> = trials
            .iter()
            .map(|t| serde_json::json!({"task": t.task, "ref": plan.refs[t.arm], "passed": t.passed, "cost": t.cost, "seconds": t.seconds, "denials": t.denials, "note": t.note}))
            .collect();
        format!(
            "{}\n",
            serde_json::json!({"trials": rows, "complete": complete, "accepted": accepted})
        )
    } else {
        let mut out = String::from("ref | success | cost USD | seconds | denials\n");
        for (name, arm) in plan.refs.iter().zip(&arms) {
            out.push_str(&format!(
                "{name} | {}/{} | {:.2} | {:.0} | {}\n",
                arm.passed, arm.runs, arm.cost, arm.seconds, arm.denials
            ));
        }
        if !complete {
            out.push_str("budget reached before all trials\n");
        }
        out.push_str(if accepted { "accepted\n" } else { "rejected\n" });
        out
    };
    Ok((out, i32::from(!accepted)))
}

fn guard(o: &Options) -> Result<(String, i32), String> {
    let base = o.base.as_deref().ok_or("guard needs --base")?;
    let output = Command::new("git")
        .args([
            "diff",
            "--name-only",
            "--no-renames",
            &format!("{base}...HEAD"),
            "--",
        ])
        .current_dir(&o.repo)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("cannot diff against {base}"));
    }
    let touched = flow::violations(&String::from_utf8_lossy(&output.stdout));
    if touched.is_empty() {
        return Ok(("evaluation untouched\n".into(), 0));
    }
    Ok((
        format!(
            "a candidate must not change the evaluation:\n{}\n",
            touched.join("\n")
        ),
        1,
    ))
}
