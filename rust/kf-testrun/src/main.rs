use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn threshold(root: &Path) -> Option<f64> {
    let raw = fs::read_to_string(root.join("package.json")).unwrap_or_default();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    value["coverageThreshold"]["js"]["lines"].as_f64()
}

fn js_files(root: &Path) -> Vec<String> {
    let mut files: Vec<String> = fs::read_dir(root.join("tests"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".test.js"))
                .map(|n| format!("tests/{n}"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn coverage_lines(output: &str) -> f64 {
    let Some(at) = output.find("all files") else {
        return f64::NAN;
    };
    let rest = output[at + "all files".len()..].trim_start();
    let Some(rest) = rest.strip_prefix('|') else {
        return f64::NAN;
    };
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse().unwrap_or(f64::NAN)
}

fn run() -> i32 {
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let cov = std::env::var("KAIZEN_COVERAGE").is_ok_and(|v| v == "1");
    let js_min = threshold(&root);
    let files = js_files(&root);
    if cov {
        let _ = fs::create_dir_all(root.join("coverage"));
    }

    let base = std::env::var_os("KF_TEST_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".cache").join("kf-tmp"));
    if fs::create_dir_all(&base).is_err() {
        eprintln!("cannot create {}", base.display());
        return 1;
    }
    let run_tmp = match tempfile::Builder::new()
        .prefix("kaizen-run-")
        .tempdir_in(&base)
    {
        Ok(d) => d,
        Err(e) => {
            eprintln!("cannot create run dir: {e}");
            return 1;
        }
    };
    let tmp = run_tmp.path().to_path_buf();
    let with_tmp = |c: &mut Command| {
        for k in ["TMPDIR", "TEMP", "TMP"] {
            c.env(k, &tmp);
        }
    };

    let mut node = Command::new("node");
    node.arg("--test");
    if cov {
        let excl = std::env::temp_dir().to_string_lossy().replace('\\', "/");
        node.arg("--experimental-test-coverage")
            .arg(format!("--test-coverage-exclude={}/**", excl));
    }
    node.args(&files);
    with_tmp(&mut node);
    let js_status;
    let mut js_stdout = String::new();
    if cov {
        node.stdout(Stdio::piped()).stderr(Stdio::inherit());
        match node.output() {
            Ok(o) => {
                js_stdout = String::from_utf8_lossy(&o.stdout).into_owned();
                print!("{js_stdout}");
                let _ = fs::write(root.join("coverage").join("js.txt"), &o.stdout);
                js_status = o.status.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("node did not start: {e}");
                js_status = 1;
            }
        }
    } else {
        js_status = node.status().ok().and_then(|s| s.code()).unwrap_or(1);
    }
    if js_status != 0 {
        return js_status;
    }
    if cov {
        if let Some(min) = js_min {
            let got = coverage_lines(&js_stdout);
            if got.is_nan() || got < min {
                eprintln!("JS line coverage {got}% below threshold {min}% (package.json: coverageThreshold)");
                return 1;
            }
        }
    }

    0
}

fn main() -> ExitCode {
    let code = run();
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::coverage_lines;

    #[test]
    fn parses_all_files_line() {
        assert_eq!(
            coverage_lines("ℹ all files          |  70.38 | 80 | 90 |"),
            70.38
        );
    }

    #[test]
    fn missing_line_is_nan() {
        assert!(coverage_lines("nothing here").is_nan());
    }
}
