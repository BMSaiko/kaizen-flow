use chrono::DateTime;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: kf sp-tempos [--raiz RAIZ] [--json]\n";

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct PhaseStats {
    pub runs: usize,
    pub total_min: f64,
    pub median_min: f64,
    pub max_min: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Report {
    pub journals: usize,
    pub open_steps: usize,
    pub phases: BTreeMap<String, PhaseStats>,
}

fn minutes(start: &str, end: &str) -> Option<f64> {
    let a = DateTime::parse_from_rfc3339(start).ok()?;
    let b = DateTime::parse_from_rfc3339(end).ok()?;
    let m = (b - a).num_milliseconds() as f64 / 60_000.0;
    (m >= 0.0).then_some(m)
}

pub(crate) fn durations(text: &str) -> (BTreeMap<String, Vec<f64>>, usize) {
    let mut open: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut done: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let field = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        let key = (field("fase").to_lowercase(), field("passo").to_string());
        match field("evento") {
            "inicio" => {
                open.insert(key, field("ts").to_string());
            }
            "fim" => {
                if let Some(start) = open.remove(&key) {
                    if let Some(m) = minutes(&start, field("ts")) {
                        done.entry(key.0).or_default().push(m);
                    }
                }
            }
            "revertido" => {
                open.remove(&key);
            }
            _ => {}
        }
    }
    (done, open.len())
}

pub(crate) fn hours_by_phase(text: &str) -> BTreeMap<String, f64> {
    durations(text)
        .0
        .into_iter()
        .map(|(phase, v)| (phase, v.iter().sum::<f64>() / 60.0))
        .collect()
}

pub(crate) fn central_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![kf_disco::state_global()];
    let local = kf_disco::state_local(root);
    if !dirs.contains(&local) {
        dirs.push(local);
    }
    dirs
}

pub(crate) fn journal_text(root: &Path, slug: &str) -> Option<String> {
    central_dirs(root)
        .iter()
        .find_map(|d| std::fs::read_to_string(d.join(format!("{slug}.journal.jsonl"))).ok())
}

pub(crate) fn build(dirs: &[PathBuf]) -> Report {
    let mut report = Report::default();
    let mut all: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut files: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".journal.jsonl"))
        })
        .filter(|p| seen.insert(p.file_name().map(|n| n.to_os_string())))
        .collect();
    files.sort();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        report.journals += 1;
        let (done, open) = durations(&text);
        report.open_steps += open;
        for (phase, v) in done {
            all.entry(phase).or_default().extend(v);
        }
    }
    for (phase, mut v) in all {
        v.sort_by(|a, b| a.total_cmp(b));
        report.phases.insert(
            phase,
            PhaseStats {
                runs: v.len(),
                total_min: v.iter().sum(),
                median_min: v[v.len() / 2],
                max_min: v[v.len() - 1],
            },
        );
    }
    report
}

pub(crate) fn render(r: &Report) -> String {
    let mut rows: Vec<(&String, &PhaseStats)> = r.phases.iter().collect();
    rows.sort_by(|a, b| b.1.total_min.total_cmp(&a.1.total_min));
    let grand: f64 = rows.iter().map(|(_, s)| s.total_min).sum();
    let mut out = format!(
        "journals: {} · passos abertos: {} · total: {:.0} min\n",
        r.journals, r.open_steps, grand
    );
    out.push_str("fase       n   total   %   mediana  max\n");
    for (phase, s) in rows {
        let pct = if grand > 0.0 {
            s.total_min * 100.0 / grand
        } else {
            0.0
        };
        out.push_str(&format!(
            "{phase:<9} {:>3} {:>6.0} {:>3.0}% {:>7.1} {:>5.0}\n",
            s.runs, s.total_min, pct, s.median_min, s.max_min
        ));
    }
    out
}

pub(crate) fn to_json(r: &Report) -> Value {
    let phases: serde_json::Map<String, Value> = r
        .phases
        .iter()
        .map(|(k, s)| {
            (
                k.clone(),
                serde_json::json!({
                    "n": s.runs,
                    "total_min": s.total_min,
                    "median_min": s.median_min,
                    "max_min": s.max_min,
                }),
            )
        })
        .collect();
    serde_json::json!({
        "journals": r.journals,
        "open_steps": r.open_steps,
        "phases": phases,
    })
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut raiz = None;
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return (USAGE.to_string(), String::new(), 0),
            "--json" => json = true,
            "--raiz" => match it.next() {
                Some(v) => raiz = Some(PathBuf::from(v)),
                None => {
                    return (
                        String::new(),
                        format!("{USAGE}--raiz precisa de valor\n"),
                        2,
                    )
                }
            },
            other => {
                return (
                    String::new(),
                    format!("{USAGE}argumento desconhecido: {other}\n"),
                    2,
                )
            }
        }
    }
    let dirs = match raiz {
        Some(r) => vec![kf_disco::state_dir(&r)],
        None => central_dirs(Path::new(".")),
    };
    let report = build(&dirs);
    if json {
        return (format!("{}\n", to_json(&report)), String::new(), 0);
    }
    (render(&report), String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const J: &str = r#"{"ts":"2026-11-18T14:00:00.000+00:00","fase":"dp","passo":"dp","evento":"inicio"}
{"ts":"2026-11-18T14:02:00.000+00:00","fase":"dp","passo":"dp","evento":"fim"}
{"ts":"2026-11-18T14:03:00.000+00:00","fase":"DA","passo":"x","evento":"inicio"}
{"ts":"2026-11-18T14:13:00.000+00:00","fase":"da","passo":"x","evento":"fim"}
{"ts":"2026-11-18T14:14:00.000+00:00","fase":"da","passo":"y","evento":"inicio"}
{"ts":"2026-11-18T14:15:00.000+00:00","fase":"da","passo":"z","evento":"inicio"}
{"ts":"2026-11-18T14:16:00.000+00:00","fase":"da","passo":"z","evento":"revertido"}
lixo
"#;

    #[test]
    fn pairs_start_and_end_per_phase_and_counts_open_steps() {
        let (done, open) = durations(J);
        assert_eq!(done["dp"], vec![2.0]);
        assert_eq!(done["da"], vec![10.0]);
        assert_eq!(open, 1);
    }

    #[test]
    fn hours_by_phase_sums_closed_steps_in_hours() {
        let text = "{\"ts\":\"2026-11-18T10:00:00.000+00:00\",\"fase\":\"da\",\"passo\":\"a\",\"evento\":\"inicio\"}\n{\"ts\":\"2026-11-18T11:30:00.000+00:00\",\"fase\":\"da\",\"passo\":\"a\",\"evento\":\"fim\"}\n";
        let hours = hours_by_phase(text);
        assert_eq!(hours["da"], 1.5);
        assert!(hours_by_phase("lixo").is_empty());
    }

    #[test]
    fn build_aggregates_files_and_ignores_others() {
        let d = kf_test::scratch(&format!("kf-tempos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".kaizen/estado")).unwrap();
        std::fs::write(d.join(".kaizen/estado/a.journal.jsonl"), J).unwrap();
        std::fs::write(d.join(".kaizen/estado/a.json"), "{}").unwrap();
        let (out, _, rc) = run(&["--raiz".into(), d.to_string_lossy().into_owned()]);
        assert_eq!(rc, 0);
        assert!(out.starts_with("journals: 1 · passos abertos: 1 · total: 12 min"));
        assert!(out.contains("da "));
        let (j, _, _) = run(&[
            "--raiz".into(),
            d.to_string_lossy().into_owned(),
            "--json".into(),
        ]);
        assert!(j.contains("\"median_min\":10.0"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_unknown_arguments() {
        assert_eq!(run(&["--x".into()]).2, 2);
    }
}
