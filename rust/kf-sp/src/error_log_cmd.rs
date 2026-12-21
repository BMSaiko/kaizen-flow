use crate::kf_errlog::log_path;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub fn run(args: &[String]) -> (String, String, i32) {
    run_at(&log_path(), args)
}

pub fn run_at(path: &Path, args: &[String]) -> (String, String, i32) {
    let mut tail = 10usize;
    let mut summary = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                return (
                    "usage: kf error-log [--tail N] [--summary]\n".into(),
                    String::new(),
                    0,
                )
            }
            "--summary" => summary = true,
            "--tail" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse().ok()) {
                    Some(n) => tail = n,
                    None => {
                        return (
                            String::new(),
                            "kf error-log: --tail needs a number\n".into(),
                            2,
                        )
                    }
                }
            }
            other => {
                return (
                    String::new(),
                    format!("kf error-log: unknown argument {other}\n"),
                    2,
                )
            }
        }
        i += 1;
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let rows: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    if rows.is_empty() {
        return ("no errors logged\n".into(), String::new(), 0);
    }
    let field = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).unwrap_or("-").to_string();
    if summary {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for r in &rows {
            *counts
                .entry(format!("{} {}", field(r, "script"), field(r, "tipo")))
                .or_default() += 1;
        }
        let mut sorted: Vec<_> = counts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let out: String = sorted
            .iter()
            .map(|(k, n)| format!("{n:>4}  {k}\n"))
            .collect();
        return (out, String::new(), 0);
    }
    let start = rows.len().saturating_sub(tail);
    let out: String = rows[start..]
        .iter()
        .map(|r| {
            format!(
                "{} {} {} {}\n",
                field(r, "ts"),
                field(r, "script"),
                field(r, "tipo"),
                field(r, "mensagem")
            )
        })
        .collect();
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(name: &str) -> std::path::PathBuf {
        let dir = kf_test::scratch(&format!("kf-errlog-cmd-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("errors.jsonl");
        std::fs::write(
            &p,
            "{\"ts\":\"t1\",\"script\":\"a\",\"tipo\":\"E\",\"mensagem\":\"m1\"}\n\
             {\"ts\":\"t2\",\"script\":\"a\",\"tipo\":\"E\",\"mensagem\":\"m2\"}\n\
             not json\n\
             {\"ts\":\"t3\",\"script\":\"b\",\"tipo\":\"F\",\"mensagem\":\"m3\"}\n",
        )
        .unwrap();
        p
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn empty_log_reports_none() {
        let p = std::env::temp_dir().join("kf-errlog-cmd-missing.jsonl");
        let (out, _, rc) = run_at(&p, &[]);
        assert_eq!((out.as_str(), rc), ("no errors logged\n", 0));
    }

    #[test]
    fn tail_limits_and_skips_bad_lines() {
        let (out, _, rc) = run_at(&log("tail"), &s(&["--tail", "2"]));
        assert_eq!(rc, 0);
        assert_eq!(out.lines().count(), 2);
        assert!(out.contains("m3") && out.contains("m2") && !out.contains("m1"));
    }

    #[test]
    fn summary_counts_per_script_and_type() {
        let (out, _, _) = run_at(&log("sum"), &s(&["--summary"]));
        assert!(out.lines().next().unwrap().contains("2  a E"));
        assert!(out.contains("1  b F"));
    }

    #[test]
    fn bad_arguments_fail_with_rc_2() {
        assert_eq!(run_at(&log("bad"), &s(&["--tail", "x"])).2, 2);
        assert_eq!(run_at(&log("bad2"), &s(&["--nope"])).2, 2);
    }

    #[test]
    fn help_exits_zero() {
        assert_eq!(run_at(&log("help"), &s(&["--help"])).2, 0);
    }
}
