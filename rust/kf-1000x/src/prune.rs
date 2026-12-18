use std::process::Command;

pub struct Step {
    pub name: String,
    pub command: String,
}

pub struct Outcome {
    pub name: String,
    pub rc: i32,
}

pub fn parse_step(text: &str) -> Option<Step> {
    let (name, command) = text.split_once('=')?;
    if name.is_empty() || command.is_empty() {
        return None;
    }
    Some(Step {
        name: name.to_string(),
        command: command.to_string(),
    })
}

pub(crate) fn removed_percent(before: u64, after: u64) -> f64 {
    if before == 0 || after >= before {
        return 0.0;
    }
    (before - after) as f64 * 100.0 / before as f64
}

pub fn verdict(outcomes: &[Outcome]) -> bool {
    !outcomes.is_empty() && outcomes.iter().all(|o| o.rc == 0)
}

pub(crate) fn standard_steps(
    crate_name: &str,
    bin: &str,
    spec: &str,
    baseline: &str,
) -> Vec<String> {
    vec![
        format!("coverage=cargo llvm-cov -p {crate_name} --no-fail-fast -- --skip engine_latency"),
        format!("mutants=cargo mutants -p {crate_name} --no-shuffle"),
        format!("corpus={bin} 1000x corpus diff --bin {bin} --spec {spec} --baseline {baseline}"),
    ]
}

fn flags(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].clone())
        .collect()
}

fn flag(args: &[String], name: &str) -> Option<String> {
    flags(args, name).into_iter().next()
}

fn lines(args: &[String], name: &str) -> Result<u64, String> {
    flag(args, name)
        .ok_or_else(|| format!("missing {name}"))?
        .parse::<u64>()
        .map_err(|e| format!("{name}: {e}"))
}

fn plan(args: &[String]) -> (String, String, i32) {
    let (Some(crate_name), Some(bin), Some(spec), Some(baseline)) = (
        flag(args, "--crate"),
        flag(args, "--bin"),
        flag(args, "--spec"),
        flag(args, "--baseline"),
    ) else {
        return (
            String::new(),
            "usage: kf 1000x prune plan --crate C --bin B --spec S --baseline F\n".to_string(),
            2,
        );
    };
    let mut out = String::new();
    for step in standard_steps(&crate_name, &bin, &spec, &baseline) {
        out.push_str(&step);
        out.push('\n');
    }
    (out, String::new(), 0)
}

fn gate(args: &[String]) -> (String, String, i32) {
    let steps: Vec<Step> = match flags(args, "--step")
        .iter()
        .map(|s| parse_step(s).ok_or(s))
        .collect()
    {
        Ok(steps) => steps,
        Err(bad) => return (String::new(), format!("bad --step: {bad}\n"), 2),
    };
    if steps.is_empty() {
        return (
            String::new(),
            "missing --step NAME=COMMAND\n".to_string(),
            2,
        );
    }
    let (before, after) = match (lines(args, "--before-lines"), lines(args, "--after-lines")) {
        (Ok(b), Ok(a)) => (b, a),
        (Err(e), _) | (_, Err(e)) => return (String::new(), format!("{e}\n"), 2),
    };
    let dir = flag(args, "--dir").unwrap_or_else(|| ".".to_string());
    let mut out = String::new();
    let mut outcomes = Vec::new();
    for step in &steps {
        let rc = Command::new("sh")
            .arg("-c")
            .arg(&step.command)
            .current_dir(&dir)
            .status()
            .map(|s| s.code().unwrap_or(-1))
            .unwrap_or(-1);
        out.push_str(&format!("{}: rc {rc}\n", step.name));
        outcomes.push(Outcome {
            name: step.name.clone(),
            rc,
        });
    }
    let approved = verdict(&outcomes);
    let percent = removed_percent(before, after);
    if approved {
        out.push_str(&format!(
            "approved: {before} -> {after} lines, {percent:.1}% removed\n"
        ));
        (out, String::new(), 0)
    } else {
        let failed: Vec<&str> = outcomes
            .iter()
            .filter(|o| o.rc != 0)
            .map(|o| o.name.as_str())
            .collect();
        out.push_str(&format!("refused: failed {}\n", failed.join(", ")));
        (out, String::new(), 1)
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("plan") => plan(&args[1..]),
        Some("gate") => gate(&args[1..]),
        _ => (
            String::new(),
            "usage: kf 1000x prune <plan|gate>\n".to_string(),
            2,
        ),
    }
}
