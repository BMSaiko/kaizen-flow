use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

pub const USAGE_BENCH: &str = "usage: kf docs-bench run TRANSCRIPT --arm A|B --task ID [--repo R] [--gates-first yes|no] [--sp-warnings N] [--criteria N] [--drift N] [--cost USD] [--out FILE]\n       kf docs-bench compare DIR [--json] [--check]\n";
const READ_TOOLS: [&str; 3] = ["Read", "Grep", "Glob"];
const EDIT_TOOLS: [&str; 3] = ["Edit", "Write", "NotebookEdit"];
const REDUCTION_GOAL: f64 = 3.0;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Metrics {
    pub tool_calls: usize,
    pub reads_before_edit: Option<usize>,
    pub docs_reads: Option<usize>,
    pub tokens: Option<i64>,
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn fail(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("kf docs-bench: {msg}\n{USAGE_BENCH}"),
        2,
    )
}

fn is_doc(path: &str) -> bool {
    let p = path.trim_start_matches("./");
    p.contains("/docs/")
        || p.starts_with("docs/")
        || p.ends_with("AGENTS.md")
        || p.ends_with("CLAUDE.md")
}

fn relative(path: &str) -> String {
    match path.split_once("code-wt/") {
        Some((_, rest)) => rest.split_once('/').map_or(rest, |(_, r)| r).to_string(),
        None => path.trim_start_matches("./").to_string(),
    }
}

fn bash_reads(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    for seg in cmd.split([';', '|', '&', '\n']) {
        let mut words = seg.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        if !matches!(
            first,
            "cat" | "head" | "tail" | "sed" | "nl" | "bat" | "less" | "grep" | "rg"
        ) {
            continue;
        }
        let mut skip_pattern = matches!(first, "sed" | "grep" | "rg");
        for w in words {
            let w = w.trim_matches(['"', '\'']);
            if w.is_empty()
                || w.starts_with('-')
                || w.starts_with('>')
                || w.starts_with('2') && w.contains('>')
            {
                continue;
            }
            if skip_pattern {
                skip_pattern = false;
                continue;
            }
            if w.contains('.') || w.contains('/') {
                out.push(relative(w));
            }
        }
    }
    out
}

fn target(name: &str, input: &Value) -> String {
    let key = if name == "Read" { "file_path" } else { "path" };
    input
        .get(key)
        .or_else(|| input.get("file_path"))
        .or_else(|| input.get("pattern"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn measure(transcript: &str) -> Metrics {
    let mut calls = 0usize;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut docs: BTreeSet<String> = BTreeSet::new();
    let mut edited = false;
    let mut usage: HashMap<String, i64> = HashMap::new();
    let mut anonymous = 0i64;
    let mut any_usage = false;
    for line in transcript.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(msg) = v.get("message") else {
            continue;
        };
        if let Some(u) = msg.get("usage") {
            let sum: i64 = [
                "input_tokens",
                "output_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ]
            .iter()
            .map(|k| u.get(*k).and_then(Value::as_i64).unwrap_or(0).max(0))
            .sum();
            any_usage = true;
            match msg.get("id").and_then(Value::as_str) {
                Some(id) => {
                    usage.insert(id.to_string(), sum);
                }
                None => anonymous += sum,
            }
        }
        let Some(items) = msg.get("content").and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            if item.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
            calls += 1;
            let input = item.get("input").cloned().unwrap_or(Value::Null);
            if EDIT_TOOLS.contains(&name) {
                edited = true;
            } else if !edited && name == "Bash" {
                let cmd = input.get("command").and_then(Value::as_str).unwrap_or("");
                for t in bash_reads(cmd) {
                    if is_doc(&t) {
                        docs.insert(t.clone());
                    }
                    seen.insert(format!("Read:{t}"));
                }
            } else if !edited && READ_TOOLS.contains(&name) {
                let t = target(name, &input);
                if !t.is_empty() {
                    if is_doc(&t) {
                        docs.insert(t.clone());
                    }
                    seen.insert(format!("{name}:{t}"));
                }
            }
        }
    }
    Metrics {
        tool_calls: calls,
        reads_before_edit: edited.then_some(seen.len()),
        docs_reads: edited.then_some(docs.len()),
        tokens: any_usage.then(|| usage.values().sum::<i64>() + anonymous),
    }
}

fn opt_num(v: Option<&str>) -> Result<Value, String> {
    match v {
        None => Ok(Value::Null),
        Some(s) => s
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.0)
            .map(|x| json!(x))
            .ok_or_else(|| format!("invalid number {s:?}")),
    }
}

pub fn run_bench(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("run") => run_one(&args[1..]),
        Some("compare") => run_compare(&args[1..]),
        Some("exec") => crate::exec::run_exec(&args[1..]),
        _ => fail("expected the subcommand run or compare"),
    }
}

fn run_one(args: &[String]) -> (String, String, i32) {
    let Some(path) = args.first().filter(|a| !a.starts_with("--")) else {
        return fail("run needs a transcript path");
    };
    let arm = match option(args, "--arm") {
        Some(a @ ("A" | "B")) => a,
        _ => return fail("--arm must be A or B"),
    };
    let Some(task) = option(args, "--task").filter(|t| !t.is_empty() && !t.starts_with("--"))
    else {
        return fail("--task needs an id");
    };
    let gates_first = match option(args, "--gates-first") {
        None => Value::Null,
        Some("yes") => json!(true),
        Some("no") => json!(false),
        Some(_) => return fail("--gates-first must be yes or no"),
    };
    let mut extra = BTreeMap::new();
    for (flag, key) in [
        ("--sp-warnings", "sp_warnings"),
        ("--criteria", "criteria"),
        ("--drift", "drift"),
        ("--cost", "cost_usd"),
    ] {
        match opt_num(option(args, flag)) {
            Ok(v) => {
                extra.insert(key, v);
            }
            Err(e) => return fail(&format!("{flag}: {e}")),
        }
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return fail(&format!("cannot read {path}"));
    };
    let m = measure(&text);
    let mut v = json!({
        "v": 1,
        "arm": arm,
        "task": task,
        "repo": option(args, "--repo"),
        "tool_calls": m.tool_calls,
        "reads_before_edit": m.reads_before_edit,
        "docs_reads": m.docs_reads,
        "tokens": m.tokens,
        "gates_first": gates_first,
    });
    for (k, val) in extra {
        v[k] = val;
    }
    let body = format!("{v}\n");
    if let Some(out) = option(args, "--out") {
        if let Err(e) = std::fs::write(out, &body) {
            return fail(&format!("cannot write {out}: {e}"));
        }
        return (String::new(), String::new(), 0);
    }
    (body, String::new(), 0)
}

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        None
    } else {
        Some(values.iter().sum::<f64>() / values.len() as f64)
    }
}

fn collect(runs: &[Value], arm: &str, key: &str) -> Vec<f64> {
    runs.iter()
        .filter(|r| r["arm"] == arm)
        .filter_map(|r| match &r[key] {
            Value::Number(n) => n.as_f64(),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        })
        .collect()
}

pub(crate) fn factor(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) if b > 0.0 => Some(a / b),
        _ => None,
    }
}

fn load(dir: &Path) -> Result<Vec<Value>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    let mut paths: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut runs = Vec::new();
    for p in paths {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| format!("{}: invalid json: {e}", p.display()))?;
        if v.get("arm").is_some() && v.get("task").is_some() {
            runs.push(v);
        }
    }
    Ok(runs)
}

const METRICS: [(&str, &str, bool); 8] = [
    ("reads_before_edit", "files read before first edit", true),
    ("tool_calls", "tool calls", true),
    ("tokens", "tokens", true),
    ("cost_usd", "cost USD", true),
    ("gates_first", "gates first try rate", false),
    ("sp_warnings", "sp-validate warnings", true),
    ("criteria", "verifiable criteria", false),
    ("drift", "docs-check drift", true),
];

fn fmt(v: Option<f64>) -> String {
    v.map_or("n/d".to_string(), |x| format!("{x:.2}"))
}

pub fn compare(runs: &[Value]) -> Value {
    let mut rows = Vec::new();
    for (key, label, lower_better) in METRICS {
        let a = collect(runs, "A", key);
        let b = collect(runs, "B", key);
        let (ma, mb) = (mean(&a), mean(&b));
        let f = if lower_better {
            factor(ma, mb)
        } else {
            factor(mb, ma)
        };
        rows.push(json!({
            "metric": key, "label": label, "n_a": a.len(), "n_b": b.len(),
            "mean_a": ma, "mean_b": mb, "factor": f, "lower_better": lower_better,
        }));
    }
    let reads = rows[0]["factor"].as_f64();
    let gates_a = rows[4]["mean_a"].as_f64();
    let gates_b = rows[4]["mean_b"].as_f64();
    let reads_ok = reads.is_some_and(|f| f >= REDUCTION_GOAL);
    let gates_ok = match (gates_a, gates_b) {
        (Some(a), Some(b)) => b >= a,
        _ => false,
    };
    let tasks: BTreeSet<&str> = runs.iter().filter_map(|r| r["task"].as_str()).collect();
    json!({
        "v": 1,
        "runs": runs.len(),
        "tasks": tasks.len(),
        "rows": rows,
        "goal": {"reads_factor_min": REDUCTION_GOAL, "reads_ok": reads_ok, "gates_ok": gates_ok, "met": reads_ok && gates_ok},
        "uncertainty": "small n, no statistical significance; factors are ratios of arm means",
    })
}

pub fn table(report: &Value) -> String {
    let mut out = String::from(
        "| metric | n A | n B | mean A | mean B | factor |\n|---|---|---|---|---|---|\n",
    );
    for r in report["rows"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            r["label"].as_str().unwrap_or(""),
            r["n_a"],
            r["n_b"],
            fmt(r["mean_a"].as_f64()),
            fmt(r["mean_b"].as_f64()),
            fmt(r["factor"].as_f64()),
        ));
    }
    let g = &report["goal"];
    out.push_str(&format!(
        "\nruns {} · tasks {} · goal reads >= {}x: {} · gates B >= A: {} · {}\n",
        report["runs"],
        report["tasks"],
        REDUCTION_GOAL,
        g["reads_ok"],
        g["gates_ok"],
        report["uncertainty"].as_str().unwrap_or(""),
    ));
    out
}

fn run_compare(args: &[String]) -> (String, String, i32) {
    let Some(dir) = args.first().filter(|a| !a.starts_with("--")) else {
        return fail("compare needs a directory");
    };
    for a in &args[1..] {
        if a != "--json" && a != "--check" {
            return fail(&format!("unknown flag {a}"));
        }
    }
    let runs = match load(Path::new(dir)) {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    let report = compare(&runs);
    let out = if args.iter().any(|a| a == "--json") {
        format!("{report}\n")
    } else {
        table(&report)
    };
    let rc = if args.iter().any(|a| a == "--check") && report["goal"]["met"] != true {
        1
    } else {
        0
    };
    (out, String::new(), rc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn tool(id: &str, name: &str, input: Value, tokens: i64) -> String {
        json!({"message": {"id": id, "usage": {"input_tokens": tokens, "output_tokens": 0},
            "content": [{"type": "tool_use", "name": name, "input": input}]}})
        .to_string()
    }

    fn sample() -> String {
        [
            tool("m1", "Read", json!({"file_path": "/r/AGENTS.md"}), 10),
            tool("m2", "Read", json!({"file_path": "/r/src/a.rs"}), 20),
            tool("m3", "Read", json!({"file_path": "/r/src/a.rs"}), 30),
            tool("m4", "Grep", json!({"pattern": "foo"}), 40),
            tool("m5", "Edit", json!({"file_path": "/r/src/a.rs"}), 50),
            tool("m6", "Read", json!({"file_path": "/r/src/b.rs"}), 60),
        ]
        .join("\n")
    }

    #[test]
    fn counts_distinct_reads_before_first_edit() {
        let m = measure(&sample());
        assert_eq!(m.tool_calls, 6);
        assert_eq!(m.reads_before_edit, Some(3));
        assert_eq!(m.docs_reads, Some(1));
        assert_eq!(m.tokens, Some(210));
    }

    #[test]
    fn bash_reads_count_as_reads_and_docs_without_double_counting() {
        let mut t = tool(
            "m1",
            "Bash",
            json!({"command": "cd /h/code-wt/bench-F1-B && cat AGENTS.md docs/scope.md; sed -n '1,5p' src/a.rs"}),
            5,
        );
        t.push('\n');
        t.push_str(&tool(
            "m2",
            "Bash",
            json!({"command": "cat /h/code-wt/bench-F1-B/docs/scope.md | head -5"}),
            5,
        ));
        t.push('\n');
        t.push_str(&tool("m3", "Edit", json!({"file_path": "/r/x"}), 5));
        let m = measure(&t);
        assert_eq!(m.reads_before_edit, Some(3));
        assert_eq!(m.docs_reads, Some(2));
    }

    #[test]
    fn no_edit_means_unknown_not_zero() {
        let t = tool("m1", "Read", json!({"file_path": "/r/x"}), 5);
        let m = measure(&t);
        assert_eq!(m.reads_before_edit, None);
        assert_eq!(m.docs_reads, None);
    }

    #[test]
    fn empty_and_garbage_transcripts_are_safe() {
        let m = measure("");
        assert_eq!(m, Metrics::default());
        let m = measure("not json\n{}\n{\"message\":1}");
        assert_eq!(m.tool_calls, 0);
        assert_eq!(m.tokens, None);
    }

    #[test]
    fn streamed_duplicates_of_one_message_count_once() {
        let t = [
            tool("m1", "Read", json!({"file_path": "/r/x"}), 10),
            tool("m1", "Read", json!({"file_path": "/r/x"}), 15),
        ]
        .join("\n");
        assert_eq!(measure(&t).tokens, Some(15));
    }

    #[test]
    fn factor_with_zero_divisor_is_unknown() {
        assert_eq!(factor(Some(6.0), Some(0.0)), None);
        assert_eq!(factor(None, Some(1.0)), None);
        assert_eq!(factor(Some(6.0), Some(2.0)), Some(3.0));
    }

    fn run(arm: &str, task: &str, reads: i64, gates: bool) -> Value {
        json!({"arm": arm, "task": task, "reads_before_edit": reads, "gates_first": gates})
    }

    #[test]
    fn compare_computes_factors_and_goal() {
        let runs = vec![
            run("A", "t1", 12, true),
            run("A", "t2", 9, false),
            run("B", "t1", 3, true),
            run("B", "t2", 3, true),
        ];
        let r = compare(&runs);
        assert_eq!(r["rows"][0]["factor"], 3.5);
        assert_eq!(r["rows"][0]["mean_a"], 10.5);
        assert_eq!(r["goal"]["met"], true);
        assert_eq!(r["rows"][2]["factor"], Value::Null);
        assert!(table(&r).contains("n/d"));
    }

    #[test]
    fn goal_fails_when_gates_regress_or_reduction_is_small() {
        let r = compare(&[run("A", "t", 6, true), run("B", "t", 3, false)]);
        assert_eq!(r["goal"]["reads_ok"], false);
        assert_eq!(r["goal"]["gates_ok"], false);
        assert_eq!(r["goal"]["met"], false);
        let r = compare(&[]);
        assert_eq!(r["goal"]["met"], false);
    }

    #[test]
    fn run_subcommand_writes_metrics_json() {
        let dir = tempfile::tempdir().unwrap();
        let tr = dir.path().join("t.jsonl");
        std::fs::write(&tr, sample()).unwrap();
        let (out, _, rc) = run_bench(&a(&[
            "run",
            tr.to_str().unwrap(),
            "--arm",
            "B",
            "--task",
            "x1",
            "--gates-first",
            "yes",
            "--criteria",
            "4",
        ]));
        assert_eq!(rc, 0);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["arm"], "B");
        assert_eq!(v["reads_before_edit"], 3);
        assert_eq!(v["gates_first"], true);
        assert_eq!(v["criteria"], 4.0);
        assert_eq!(v["drift"], Value::Null);
    }

    #[test]
    fn bad_arguments_are_usage_errors() {
        assert_eq!(run_bench(&a(&[])).2, 2);
        assert_eq!(run_bench(&a(&["run"])).2, 2);
        assert_eq!(
            run_bench(&a(&["run", "/nonexistent", "--arm", "C", "--task", "t"])).2,
            2
        );
        assert_eq!(
            run_bench(&a(&["run", "/nonexistent", "--arm", "A", "--task", "t"])).2,
            2
        );
        assert_eq!(run_bench(&a(&["compare"])).2, 2);
        assert_eq!(run_bench(&a(&["compare", "/nonexistent-kf-bench"])).2, 2);
    }

    #[test]
    fn compare_check_exit_code_follows_the_goal() {
        let dir = tempfile::tempdir().unwrap();
        for (i, r) in [run("A", "t", 9, true), run("B", "t", 3, true)]
            .iter()
            .enumerate()
        {
            std::fs::write(dir.path().join(format!("{i}.json")), r.to_string()).unwrap();
        }
        let d = dir.path().to_str().unwrap();
        assert_eq!(run_bench(&a(&["compare", d, "--check"])).2, 0);
        std::fs::write(
            dir.path().join("2.json"),
            run("B", "u", 9, true).to_string(),
        )
        .unwrap();
        assert_eq!(run_bench(&a(&["compare", d, "--check"])).2, 1);
        assert_eq!(run_bench(&a(&["compare", d, "--bogus"])).2, 2);
    }
}
