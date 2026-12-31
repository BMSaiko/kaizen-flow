#![cfg(test)]
use std::process::Command;
use std::time::Instant;

const CALLS: usize = 20;
/// Tolerância declarada: orçamento máximo (ms) de cada chamada de engine sobre
/// o floor de arranque, medido no mínimo de CALLS amostras. Justificado pela
/// medição do passo 6 do SP: floor ~1,1 ms e margem medida 0,10-0,29 ms; 5 ms
/// dá folga a máquinas ocupadas sem esconder regressões grandes.
const BUDGET_MS: f64 = 5.0;

fn min_ms(args: &[&str]) -> f64 {
    let mut samples: Vec<f64> = (0..CALLS)
        .map(|_| {
            let start = Instant::now();
            let out = Command::new(env!("CARGO_BIN_EXE_kf"))
                .env_remove("KF_ROOT")
                .env_remove("KF_WT_REDIRECT")
                .env_remove("KF_BIN")
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[0]
}

#[test]
fn engine_calls_stay_within_budget() {
    let dir = kf_test::scratch(&format!("kf-latency-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sp = dir.join("sp.md");
    std::fs::write(
        &sp,
        "---\ncommit: auto\nmerge: auto\npermitir: ls\n---\nbody\n",
    )
    .unwrap();
    let f = sp.to_str().unwrap();
    let cases: Vec<Vec<&str>> = vec![
        vec!["engine", "frontmatter", "--file", f, "--json"],
        vec!["engine", "list", "--valor", "[a, b]", "--json"],
        vec!["engine", "autorizacoes", "--file", f, "--json"],
        vec![
            "engine", "precisa", "--file", f, "--acao", "commit", "--json",
        ],
    ];
    for args in cases {
        let floor = min_ms(&["version"]);
        let m = (min_ms(&args) - floor).max(0.0);
        eprintln!("{} min over floor {m:.2} ms", args[1]);
        assert!(
            m <= BUDGET_MS,
            "{} min over floor {m:.2} ms > {BUDGET_MS} ms",
            args[1]
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
