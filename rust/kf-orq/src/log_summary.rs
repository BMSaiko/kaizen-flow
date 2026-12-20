use crate::ci_watch::{summarize_failure, tail_lines};
use std::io::Read;
use std::path::Path;

pub fn summarize(log: &str, lines: usize) -> String {
    let failure = summarize_failure(log);
    let has_marker = log.lines().any(|l| {
        [
            "##[error]",
            "error:",
            "error[",
            "FAILED",
            "panicked",
            "assertion",
        ]
        .iter()
        .any(|m| l.contains(m))
    });
    let body = if has_marker {
        failure
    } else {
        tail_lines(log, lines)
    };
    let kept: Vec<&str> = body.lines().collect();
    let from = kept.len().saturating_sub(lines);
    kept[from..].join("\n")
}

pub fn run(args: &[String], repo: &Path) -> (String, String, i32) {
    let mut lines: Option<usize> = None;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--lines" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => lines = Some(n),
                    None => return (String::new(), "kf log-resumo: --lines needs a number\n".into(), 2),
                }
            }
            "--file" => {
                i += 1;
                match args.get(i) {
                    Some(v) => file = Some(v.clone()),
                    None => return (String::new(), "kf log-resumo: --file needs a path\n".into(), 2),
                }
            }
            o => {
                return (
                    String::new(),
                    format!("kf log-resumo: unknown argument {o}\nusage: kf log-resumo [--file PATH] [--lines N]\n"),
                    2,
                )
            }
        }
        i += 1;
    }
    let n = lines.unwrap_or_else(|| {
        kf_config::janela(&kf_config::ler(repo))
            .get("logLinhas")
            .and_then(|v| v.as_f64())
            .map(|v| v as usize)
            .unwrap_or(40)
    });
    let mut text = String::new();
    match file {
        Some(p) => match std::fs::read_to_string(&p) {
            Ok(t) => text = t,
            Err(e) => return (String::new(), format!("kf log-resumo: {p}: {e}\n"), 1),
        },
        None => {
            let mut buf = Vec::new();
            if let Err(e) = std::io::stdin().read_to_end(&mut buf) {
                return (String::new(), format!("kf log-resumo: stdin: {e}\n"), 1);
            }
            text.push_str(&String::from_utf8_lossy(&buf));
        }
    }
    (format!("{}\n", summarize(&text, n)), String::new(), 0)
}
