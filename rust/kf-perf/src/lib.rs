pub mod cases;
pub mod scan;
pub mod schedule;
pub mod stats;
pub mod usage;

use scan::Report;
use stats::Verdict;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const USAGE: &str = "kf perf (scan [--out FILE] | compare BASE NEW | verify --base BIN --new BIN | rank FILE | guard [--save] | schedule [--apply] [--calendar SPEC]) [--repo DIR] [--vault DIR] [--cases FILE] [--bin PATH] [--sp SLUG] [--only NAME]... [--runs N] [--warmup N] [--max-load X]";

const DEFAULT_RUNS: usize = 20;
const DEFAULT_WARMUP: usize = 3;
const DEFAULT_CALENDAR: &str = "daily";

#[derive(Default)]
struct Args {
    positional: Vec<String>,
    only: Vec<String>,
    values: std::collections::HashMap<String, String>,
    save: bool,
    apply: bool,
}

impl Args {
    fn parse(raw: &[String]) -> Result<Args, String> {
        let mut args = Args::default();
        let mut items = raw.iter();
        while let Some(item) = items.next() {
            match item.as_str() {
                "--save" => args.save = true,
                "--apply" => args.apply = true,
                "--repo" | "--vault" | "--cases" | "--bin" | "--sp" | "--only" | "--runs"
                | "--warmup" | "--out" | "--base" | "--new" | "--calendar" | "--max-load" => {
                    let value = items.next().ok_or(format!("{item} needs a value"))?;
                    if item == "--only" {
                        args.only.push(value.clone());
                    } else {
                        args.values.insert(item[2..].to_string(), value.clone());
                    }
                }
                flag if flag.starts_with('-') => return Err(format!("unknown flag: {flag}")),
                _ => args.positional.push(item.clone()),
            }
        }
        Ok(args)
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    fn number<T: std::str::FromStr>(&self, key: &str, default: T) -> Result<T, String> {
        self.get(key).map_or(Ok(default), |v| {
            v.parse().map_err(|_| format!("--{key}: not a number: {v}"))
        })
    }
}

struct Lab {
    args: Args,
    bin: PathBuf,
    context: cases::Context,
}

fn absolute(path: &str) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path))
}

fn git_toplevel() -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(PathBuf::from(
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    ))
}

fn first_doing_sp(bin: &Path, vault: &Path) -> Option<(String, String)> {
    let out = Command::new(bin)
        .args(["sp-list", "--json", "--status", "doing"])
        .current_dir(vault)
        .output()
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let first = value.as_array()?.first()?;
    Some((
        first["slug"].as_str()?.to_string(),
        first["path"].as_str().unwrap_or_default().to_string(),
    ))
}

fn find_sp(bin: &Path, vault: &Path, wanted: Option<&str>) -> (String, String) {
    let listed = Command::new(bin)
        .args(["sp-list", "--json", "--all"])
        .current_dir(vault)
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
    let found = wanted.and_then(|slug| {
        let entry = listed
            .as_ref()?
            .as_array()?
            .iter()
            .find(|e| e["slug"] == slug)?;
        Some((
            slug.to_string(),
            entry["path"].as_str().unwrap_or_default().to_string(),
        ))
    });
    found
        .or_else(|| first_doing_sp(bin, vault))
        .unwrap_or_default()
}

impl Lab {
    fn open(args: Args, default_vault: &Path) -> Result<Lab, String> {
        let repo = args
            .get("repo")
            .map(absolute)
            .or_else(git_toplevel)
            .ok_or("run inside the repository or pass --repo")?;
        let vault = args
            .get("vault")
            .map_or_else(|| default_vault.to_path_buf(), absolute);
        let bin = match args.get("bin") {
            Some(path) => absolute(path),
            None => std::env::current_exe().map_err(|e| e.to_string())?,
        };
        let (sp, sp_file) = find_sp(&bin, &vault, args.get("sp"));
        Ok(Lab {
            args,
            bin,
            context: cases::Context {
                repo,
                vault,
                sp,
                sp_file,
            },
        })
    }

    fn cases(&self) -> Result<Vec<cases::Case>, String> {
        let path = self
            .args
            .get("cases")
            .map_or_else(|| self.context.repo.join("perf/cases.json"), absolute);
        Ok(cases::load(&path, &self.args.only)?
            .iter()
            .map(|c| self.context.resolve(c))
            .collect())
    }

    fn scan(&self, cases: &[cases::Case]) -> Result<Report, String> {
        let (report, failures) = self.measure(cases)?;
        all_measured(&failures)?;
        Ok(report)
    }

    fn measure(&self, cases: &[cases::Case]) -> Result<(Report, Vec<String>), String> {
        let options = scan::Options {
            bin: self.bin.clone(),
            runs: self.args.number("runs", DEFAULT_RUNS)?,
            warmup: self.args.number("warmup", DEFAULT_WARMUP)?,
        };
        if options.runs < 10 {
            return Err("--runs must be at least 10".to_string());
        }
        scan::run(cases, &options, &self.context.repo, &self.context.sp)
    }
}

fn all_measured(failures: &[String]) -> Result<(), String> {
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn table(base: &Report, new: &Report) -> (String, Vec<String>) {
    let mut text =
        String::from("case | before ms | after ms | change | verdict\n---|---|---|---|---\n");
    let mut slower = Vec::new();
    for b in &base.cases {
        let Some(n) = new.cases.iter().find(|n| n.name == b.name) else {
            continue;
        };
        let verdict = stats::verdict(b, n);
        if verdict == Verdict::Slower {
            slower.push(b.name.clone());
        }
        text.push_str(&format!(
            "{} | {:.1} | {:.1} | {:+.0}% | {:?}\n",
            b.name,
            b.median_ms,
            n.median_ms,
            (n.median_ms - b.median_ms) / b.median_ms * 100.0,
            verdict
        ));
    }
    (text, slower)
}

fn compare(args: &Args) -> Result<(String, i32), String> {
    let [_, base, new] = args.positional.as_slice() else {
        return Err(format!("usage: {USAGE}"));
    };
    let base = Report::read(Path::new(base))?;
    let new = Report::read(Path::new(new))?;
    if !base.same_machine(&new) {
        return Err("reports come from different machines".to_string());
    }
    let (text, slower) = table(&base, &new);
    Ok((text, i32::from(!slower.is_empty())))
}

fn verify(lab: &Lab) -> Result<(String, i32), String> {
    let base = absolute(lab.args.get("base").ok_or("--base is required")?);
    let new = absolute(lab.args.get("new").ok_or("--new is required")?);
    let mut text = String::new();
    let mut failed = false;
    for case in lab.cases()? {
        let before = cases::execute(&base, &case)?;
        let after = cases::execute(&new, &case)?;
        let again = cases::execute(&base, &case)?;
        let verdict = if before != again {
            "unstable"
        } else if before != after {
            "differs"
        } else {
            "identical"
        };
        failed |= verdict != "identical";
        text.push_str(&format!("{:<22} {verdict}\n", case.name));
    }
    Ok((text, i32::from(failed)))
}

fn rank(args: &Args) -> Result<(String, i32), String> {
    let [_, file] = args.positional.as_slice() else {
        return Err(format!("usage: {USAGE}"));
    };
    let report = Report::read(Path::new(file))?;
    let counts = usage::count(&kf_bottlenecks::default_dir());
    let mut rows: Vec<(f64, u64, &stats::Sample)> = report
        .cases
        .iter()
        .map(|s| {
            let calls = counts.get(&s.usage).copied().unwrap_or(0);
            (s.median_ms * calls as f64 / 1000.0, calls, s)
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut text = String::from("case | median ms | calls | total s\n---|---|---|---\n");
    for (total, calls, s) in rows {
        text.push_str(&format!(
            "{} | {:.1} | {calls} | {total:.0}\n",
            s.name, s.median_ms
        ));
    }
    Ok((text, 0))
}

fn baseline_path(host: &str) -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(Path::new(&home).join(format!(".local/state/kf/perf/baseline-{host}.json")))
}

fn guard(lab: &Lab) -> Result<(String, i32), String> {
    let limit: f64 = lab.args.number("max-load", scan::cpus() as f64 / 4.0)?;
    let load = scan::load_average();
    if load > limit {
        return Ok((format!("skipped: load {load:.2} above {limit:.2}\n"), 0));
    }
    let path = baseline_path(&scan::host())?;
    let mut cases = lab.cases()?;
    cases.retain(|c| c.guard);
    if lab.args.save || !path.exists() {
        lab.scan(&cases)?.write(&path)?;
        return Ok((format!("baseline saved: {}\n", path.display()), 0));
    }
    let base = Report::read(&path)?;
    let now = lab.scan(&cases)?;
    let (text, slower) = table(&base, &now);
    if slower.is_empty() {
        return Ok((text, 0));
    }
    let suspects: Vec<cases::Case> = cases
        .into_iter()
        .filter(|c| slower.contains(&c.name))
        .collect();
    let (confirmed_text, confirmed) = table(&base, &lab.scan(&suspects)?);
    if confirmed.is_empty() {
        return Ok((text + "regression not confirmed on rerun\n", 0));
    }
    Ok((format!("REGRESSION\n{confirmed_text}"), 1))
}

fn schedule_units(lab: &Lab) -> Result<(String, i32), String> {
    let calendar = lab.args.get("calendar").unwrap_or(DEFAULT_CALENDAR);
    let search = std::env::var_os("PATH").unwrap_or_default();
    let tools = schedule::tool_dir("hyperfine", &search)?;
    schedule::check_vault(&lab.bin, &lab.context.vault)?;
    let unit = schedule::Unit {
        bin: &lab.bin,
        repo: &lab.context.repo,
        vault: &lab.context.vault,
        tools: &tools,
    };
    if lab.args.apply {
        return Ok((schedule::install(&unit, calendar)?, 0));
    }
    Ok((
        format!(
            "{}\n{}\nrerun with --apply to install and enable\n",
            schedule::service(&unit),
            schedule::timer(calendar)
        ),
        0,
    ))
}

fn dispatch(raw: &[String], default_vault: &Path) -> Result<(String, i32), String> {
    let args = Args::parse(raw)?;
    let action = args.positional.first().cloned().unwrap_or_default();
    match action.as_str() {
        "compare" => compare(&args),
        "rank" => rank(&args),
        "scan" => {
            let lab = Lab::open(args, default_vault)?;
            let (report, failures) = lab.measure(&lab.cases()?)?;
            let out = lab.args.get("out").map_or_else(
                || lab.context.repo.join("rust/target/perf/scan.json"),
                absolute,
            );
            report.write(&out)?;
            all_measured(&failures)?;
            Ok((format!("{}\n", out.display()), 0))
        }
        "verify" => verify(&Lab::open(args, default_vault)?),
        "guard" => guard(&Lab::open(args, default_vault)?),
        "schedule" => schedule_units(&Lab::open(args, default_vault)?),
        _ => Err(format!("usage: {USAGE}")),
    }
}

pub fn run(raw: &[String], default_vault: &Path) -> (String, String, i32) {
    match dispatch(raw, default_vault) {
        Ok((out, rc)) => (out, String::new(), rc),
        Err(message) => (String::new(), format!("kf perf: {message}\n"), 2),
    }
}
