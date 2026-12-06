use std::time::Instant;

#[test]
fn bench_p95_under_ten_ms() {
    std::env::set_var("KF_GUARD", "shadow");
    let log = std::env::temp_dir().join(format!("kf-guard-bench-{}.log", std::process::id()));
    std::env::set_var("KF_GUARD_LOG", &log);
    let commands = [
        "ls -la",
        "cargo test -p kf-guard && git status",
        "cat ~/.ssh/id_ed25519",
        "printenv",
        "git commit -m \"fix: update guard\" && git log --oneline",
    ];
    let mut samples: Vec<f64> = Vec::new();
    for i in 0..2000 {
        let payload = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": commands[i % commands.len()]}})
            .to_string()
            .into_bytes();
        let start = Instant::now();
        let _ = kf_guard::run(&[], &payload);
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95 = samples[samples.len() * 95 / 100];
    assert!(p95 <= 10.0, "p95 {p95} ms");
}
