use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Deserialize, Debug)]
pub(crate) struct Invariant {
    pub name: String,
    pub package: String,
    pub proptest_file: Option<String>,
    pub proptest: Option<String>,
    pub kani: Option<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Proven,
    Refuted,
    PropertyTested,
    Unproven,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Proven => "proven",
            Verdict::Refuted => "refuted",
            Verdict::PropertyTested => "property-tested",
            Verdict::Unproven => "unproven",
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

pub fn parse_kani(output: &str) -> Option<bool> {
    if output.contains("VERIFICATION:- SUCCESSFUL") {
        Some(true)
    } else if output.contains("VERIFICATION:- FAILED") {
        Some(false)
    } else {
        None
    }
}

pub fn classify(has_property_test: bool, kani: Option<bool>) -> Verdict {
    match kani {
        Some(true) => Verdict::Proven,
        Some(false) => Verdict::Refuted,
        None if has_property_test => Verdict::PropertyTested,
        None => Verdict::Unproven,
    }
}

fn run_kani(cmd: &str, root: &str, package: &str, harness: &str) -> Option<bool> {
    let out = Command::new(cmd)
        .args(["kani", "-p", package, "--harness", harness])
        .current_dir(root)
        .output()
        .ok()?;
    parse_kani(&format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.first().map(String::as_str) != Some("check") {
        return (
            String::new(),
            "usage: kf 1000x prove check --registry FILE --root DIR [--run-kani] [--cargo CMD]\n"
                .to_string(),
            2,
        );
    }
    let Some(registry) = flag(args, "--registry") else {
        return (String::new(), "missing --registry\n".to_string(), 2);
    };
    let root = flag(args, "--root").unwrap_or_else(|| ".".to_string());
    let cargo = flag(args, "--cargo").unwrap_or_else(|| "cargo".to_string());
    let run_kani_flag = args.iter().any(|a| a == "--run-kani");
    let items: Vec<Invariant> = match fs::read_to_string(&registry)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(items) => items,
        Err(e) => return (String::new(), format!("{registry}: {e}\n"), 1),
    };
    let mut out = String::new();
    let mut counts = [0usize; 4];
    for item in &items {
        let has_prop = match (&item.proptest_file, &item.proptest) {
            (Some(file), Some(test)) => {
                let source = fs::read_to_string(Path::new(&root).join(file)).unwrap_or_default();
                crate::prop::is_property_test(&source, test)
            }
            _ => false,
        };
        let kani = match (&item.kani, run_kani_flag) {
            (Some(harness), true) => run_kani(&cargo, &root, &item.package, harness),
            _ => None,
        };
        let verdict = classify(has_prop, kani);
        counts[match verdict {
            Verdict::Proven => 0,
            Verdict::Refuted => 1,
            Verdict::PropertyTested => 2,
            Verdict::Unproven => 3,
        }] += 1;
        let note = if run_kani_flag && item.kani.is_some() && kani.is_none() {
            " (kani inconclusive)"
        } else {
            ""
        };
        out.push_str(&format!("{}: {}{note}\n", item.name, verdict.label()));
    }
    out.push_str(&format!(
        "{} proven, {} refuted, {} property-tested, {} unproven\n",
        counts[0], counts[1], counts[2], counts[3]
    ));
    (out, String::new(), if counts[1] == 0 { 0 } else { 1 })
}
