use kf_projdocs::route::{select, Query};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Instant;

fn repo() -> Option<PathBuf> {
    let root = std::env::var("SHRIKE_FLEET_DIR")
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("HOME").map(|h| PathBuf::from(h).join("Documents/code/shrike-fleet"))
        })
        .ok()?;
    root.join("docs").is_dir().then_some(root)
}

#[test]
fn expected_doc_is_in_top3_and_p95_is_fast() {
    let Some(root) = repo() else {
        eprintln!("skipped: shrike-fleet not found (set SHRIKE_FLEET_DIR)");
        return;
    };
    let raw = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shrike-fleet/tasks.json"),
    )
    .unwrap();
    let tasks: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert!(tasks.len() >= 10);
    let mut hits = 0;
    let mut times = Vec::new();
    for t in &tasks {
        let q = Query {
            task: t["task"].as_str().unwrap().to_string(),
            paths: Vec::new(),
        };
        let start = Instant::now();
        let picks = select(&root, &q, 200_000);
        times.push(start.elapsed().as_millis());
        let want = t["expected"].as_str().unwrap();
        let mut top: Vec<&str> = Vec::new();
        for p in picks.iter().filter(|p| p.why != "always") {
            if !top.contains(&p.path.as_str()) {
                top.push(p.path.as_str());
            }
        }
        top.truncate(3);
        if top.contains(&want) {
            hits += 1;
        } else {
            eprintln!("miss: {} -> {:?}", t["task"], top);
        }
    }
    times.sort();
    let p95 = times[((times.len() * 95).div_ceil(100)).saturating_sub(1)];
    assert!(
        hits * 100 >= tasks.len() * 90,
        "top3 {hits}/{}",
        tasks.len()
    );
    assert!(p95 <= 100, "p95 {p95} ms");
}

#[test]
fn p95_is_fast_on_kaizen_flow() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tasks = [
        "docs-check findings and severity",
        "route project docs by task",
        "detect project kind and code roots",
        "feature map columns",
        "worktree guard hook",
        "sp loop retry and claim",
        "pull request body from the SP",
        "context budget of startup files",
        "ci watch classify flaky",
        "secret scan before push",
    ];
    let mut times = Vec::new();
    for t in tasks {
        let q = Query {
            task: t.to_string(),
            paths: Vec::new(),
        };
        let start = Instant::now();
        let _ = select(&root, &q, 200_000);
        times.push(start.elapsed().as_millis());
    }
    times.sort();
    let p95 = times[((times.len() * 95).div_ceil(100)).saturating_sub(1)];
    assert!(p95 <= 100, "p95 {p95} ms");
}
