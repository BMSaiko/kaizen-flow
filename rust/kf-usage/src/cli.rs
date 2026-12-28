use crate::aggregate::aggregate;
use crate::config::read_config;
use crate::local::{midnight, parse_local, LOCAL_FORMATS};
use crate::pricing::Pricing;
use crate::render::{render_report, render_text, week_bounds, week_label};
use crate::sources::{read_claude, Record};
use jiff::{SignedDuration, Timestamp};
use std::path::{Component, Path, PathBuf};

struct Args {
    repo: String,
    prices: Option<String>,
    claude_root: Option<String>,
    days: Option<i64>,
    since: Option<String>,
    top: i64,
    week: Option<String>,
    out: Option<String>,
    print: bool,
}

fn join_clean(base: &str, p: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for c in Path::new(base).join(p).components() {
        if !matches!(c, Component::CurDir) {
            out.push(c.as_os_str());
        }
    }
    out
}

fn parse_args(cmd: &str, args: &[String]) -> Result<Args, (String, i32)> {
    let mut a = Args {
        repo: ".".to_string(),
        prices: None,
        claude_root: None,
        days: None,
        since: None,
        top: 5,
        week: None,
        out: None,
        print: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].clone();
        i += 1;
        let value = |name: &str, i: &mut usize| -> Result<String, (String, i32)> {
            if *i >= args.len() {
                return Err((format!("argument {name}: expected one argument"), 2));
            }
            let v = args[*i].clone();
            *i += 1;
            Ok(v)
        };
        match arg.as_str() {
            "--repo" => a.repo = value("--repo", &mut i)?,
            "--prices" => a.prices = Some(value("--prices", &mut i)?),
            "--claude-root" => a.claude_root = Some(value("--claude-root", &mut i)?),
            "--days" => {
                let v = value("--days", &mut i)?;
                a.days = Some(
                    v.parse()
                        .map_err(|_| (format!("invalid int value: '{v}'"), 2))?,
                );
            }
            "--since" => a.since = Some(value("--since", &mut i)?),
            "--top" => {
                let v = value("--top", &mut i)?;
                a.top = v
                    .parse()
                    .map_err(|_| (format!("invalid int value: '{v}'"), 2))?;
            }
            "--week" => a.week = Some(value("--week", &mut i)?),
            "--out" => a.out = Some(value("--out", &mut i)?),
            "--print" if cmd == "report" => a.print = true,
            _ => return Err((format!("unrecognized arguments: {arg}"), 2)),
        }
    }
    Ok(a)
}

fn parse_since(value: &str) -> Option<Timestamp> {
    parse_local(value, &LOCAL_FORMATS)
}

fn load_records(root: Option<&str>, since: Option<Timestamp>) -> (Vec<Record>, String) {
    let root = root.map_or_else(|| expand_home(".claude/projects"), str::to_string);
    let result = read_claude(&PathBuf::from(root));
    let mut warnings = String::new();
    if result.unknown > 0 {
        warnings = format!(
            "warning: {} entries have an unrecognised usage format and were skipped (the transcript format may have changed)\n",
            result.unknown
        );
    }
    let mut recs = result.records;
    if let Some(since) = since {
        recs.retain(|r| r.ts >= since);
    }
    recs.sort_by_key(|a| a.ts);
    (recs, warnings)
}

fn expand_home(rel: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        format!("{home}/{rel}")
    } else {
        rel.to_string()
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let cmd = match args.first() {
        Some(c) if c == "usage" || c == "report" => c.clone(),
        Some(other) => {
            return (
                String::new(),
                format!("invalid choice: '{other}' (choose from 'usage', 'report')\n"),
                2,
            )
        }
        None => {
            return (
                String::new(),
                "the following arguments are required: cmd\n".to_string(),
                2,
            )
        }
    };
    let a = match parse_args(&cmd, &args[1..]) {
        Ok(a) => a,
        Err((msg, rc)) => return (String::new(), format!("{msg}\n"), rc),
    };

    let repo = Path::new(&a.repo).to_path_buf();
    let cfg = read_config(&repo);
    let prices_arg = a.prices.clone().or_else(|| cfg.prices.clone());
    let prices_path: Option<PathBuf> = prices_arg.map(|p| {
        let path = Path::new(&p);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            join_clean(&a.repo, &p)
        }
    });
    let pricing = match Pricing::load(prices_path.as_deref()) {
        Ok(p) => p,
        Err(msg) => return (String::new(), format!("{msg}\n"), 1),
    };
    if cmd == "usage" {
        let since = if let Some(s) = &a.since {
            match parse_since(s) {
                Some(t) => Some(t),
                None => {
                    return (
                        String::new(),
                        format!("invalid --since '{s}' (expected YYYY-MM-DD)\n"),
                        2,
                    )
                }
            }
        } else if let Some(days) = a.days {
            if days <= 0 {
                return (
                    String::new(),
                    "--days must be a positive number\n".to_string(),
                    2,
                );
            }
            let back = SignedDuration::from_hours(days.saturating_mul(24));
            Some(Timestamp::now().checked_sub(back).unwrap_or(Timestamp::MIN))
        } else {
            None
        };
        let (recs, warnings) = load_records(a.claude_root.as_deref(), since);
        let out = if recs.is_empty() {
            "No data.\n".to_string()
        } else {
            format!(
                "{}\n",
                render_text(&aggregate(&recs, &pricing), a.top as usize)
            )
        };
        return (out, warnings, 0);
    }

    let (mon, nxt) = match week_bounds(a.week.as_deref()) {
        Ok(v) => v,
        Err(msg) => return (String::new(), format!("{msg}\n"), 2),
    };
    let label = week_label(mon);
    let (lo, hi) = match (midnight(mon), midnight(nxt)) {
        (Some(lo), Some(hi)) => (lo, hi),
        _ => return (String::new(), "invalid week bounds\n".to_string(), 2),
    };
    let (all, warnings) = load_records(a.claude_root.as_deref(), Some(lo));
    let recs: Vec<Record> = all.into_iter().filter(|r| r.ts < hi).collect();
    let text = render_report(&label, mon, nxt, &aggregate(&recs, &pricing));
    if a.print {
        return (format!("{text}\n"), warnings, 0);
    }
    let out_dir = join_clean(&a.repo, a.out.as_deref().unwrap_or(&cfg.reports_dir));
    let file = out_dir.join(format!("{label}.md"));
    if let Err(e) = std::fs::create_dir_all(file.parent().unwrap_or(Path::new("."))) {
        return (
            String::new(),
            format!("cannot write {}: {e}\n", file.display()),
            1,
        );
    }
    if let Err(e) = std::fs::write(&file, &text) {
        return (
            String::new(),
            format!("cannot write {}: {e}\n", file.display()),
            1,
        );
    }
    (format!("{}\n", file.display()), warnings, 0)
}
