use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};

const PYTEST_BASE: [&str; 5] = ["-m", "pytest", "-q", "-o", "tmp_path_retention_count=0"];

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn thresholds(root: &Path) -> (Option<f64>, Option<f64>) {
    let raw = fs::read_to_string(root.join("package.json")).unwrap_or_default();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let get = |lang: &str| value["coverageThreshold"][lang]["lines"].as_f64();
    (get("js"), get("python"))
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

fn varre(dir: &Path, out: &mut bool) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            varre(&p, out);
        } else if p.extension().is_some_and(|x| x == "py") {
            *out = true;
        }
        if *out {
            return;
        }
    }
}

fn tem_python_scripts(root: &Path) -> bool {
    let mut out = false;
    varre(&root.join("core").join("scripts"), &mut out);
    out
}

/// True se há algum `.py` em `tests/` ou `core/scripts/` (recursivo): sem eles não há pytest a correr.
fn tem_python(root: &Path) -> bool {
    let mut out = false;
    for dir in [root.join("tests"), root.join("core").join("scripts")] {
        varre(&dir, &mut out);
        if out {
            break;
        }
    }
    out
}

fn has_xdist() -> bool {
    Command::new("python")
        .args(["-c", "import xdist"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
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

fn omit_legados(root: &Path) -> Vec<String> {
    let mut omit = Vec::new();
    for lista in ["python_legado.txt", "python_portado.txt"] {
        let Ok(texto) = fs::read_to_string(root.join("core").join("scripts").join(lista)) else {
            continue;
        };
        for linha in texto.lines() {
            let nome = linha.trim();
            if nome.is_empty() || nome.starts_with('#') {
                continue;
            }
            omit.push(format!("core/scripts/{nome}"));
        }
    }
    omit
}

fn config_omit(omit: &[String]) -> String {
    let mut texto = String::from("[report]\nomit =\n");
    for padrao in omit {
        texto.push_str(&format!("    {padrao}\n"));
    }
    texto
}

fn pytest_pool_args() -> Vec<String> {
    let mut args: Vec<String> = PYTEST_BASE.iter().map(|s| s.to_string()).collect();
    args.extend(["-o", "tmp_path_retention_policy=none"].map(String::from));
    args
}

fn run() -> i32 {
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let cov = std::env::var("KAIZEN_COVERAGE").is_ok_and(|v| v == "1");
    let (js_min, py_min) = thresholds(&root);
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

    let py = tem_python(&root);
    let xdist: Vec<&str> = if py && has_xdist() {
        vec!["-n", "auto"]
    } else {
        vec![]
    };
    let mut background: Option<(Child, PathBuf)> = None;
    if !cov && py {
        let out = tmp.join(format!("kaizen-pytest-{}.txt", std::process::id()));
        if let Ok(file) = File::create(&out) {
            let mut c = Command::new("python");
            c.args(pytest_pool_args())
                .args(&xdist)
                .args(["tests", "core/scripts"])
                .stdin(Stdio::null())
                .stdout(
                    file.try_clone()
                        .map(Stdio::from)
                        .unwrap_or_else(|_| Stdio::null()),
                )
                .stderr(Stdio::from(file));
            with_tmp(&mut c);
            if let Ok(child) = c.spawn() {
                background = Some((child, out));
            }
        }
    }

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
        if let Some((mut child, _)) = background {
            let _ = child.kill();
            let _ = child.wait();
        }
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

    let py_code: Option<i32> = if !py {
        Some(0)
    } else if let Some((mut child, out)) = background {
        let status = child.wait().ok().and_then(|s| s.code());
        if let Ok(text) = fs::read(&out) {
            use std::io::Write;
            let _ = std::io::stdout().write_all(&text);
        }
        status
    } else {
        let mut c = Command::new("python");
        c.args(pytest_pool_args());
        if tem_python_scripts(&root) {
            c.args([
                "--cov=core/scripts",
                "--cov-report=term",
                "--cov-report=xml:coverage/python.xml",
            ]);
            if let Some(min) = py_min {
                c.arg(format!("--cov-fail-under={min}"));
            }
            let omit = omit_legados(&root);
            if !omit.is_empty() {
                let cfg = run_tmp.path().join("coverage-omit.ini");
                if fs::write(&cfg, config_omit(&omit)).is_ok() {
                    c.arg(format!("--cov-config={}", cfg.display()));
                }
            }
        }
        c.args(["tests", "core/scripts"]);
        with_tmp(&mut c);
        c.status().ok().and_then(|s| s.code())
    };
    match py_code {
        Some(code) => code,
        None => {
            eprintln!(
                "pytest missing or did not start: pip install pytest{}",
                if cov { " pytest-cov" } else { "" }
            );
            1
        }
    }
}

fn main() -> ExitCode {
    let code = run();
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::{config_omit, coverage_lines, omit_legados};
    use std::fs;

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

    #[test]
    fn tem_python_detecta_py_em_tests_e_core_scripts() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!super::tem_python(dir.path()));
        fs::create_dir_all(dir.path().join("core/scripts")).unwrap();
        fs::write(dir.path().join("core/scripts/a.py"), "").unwrap();
        assert!(super::tem_python(dir.path()));
    }

    #[test]
    fn tem_python_scripts_so_olha_core_scripts() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tests")).unwrap();
        fs::write(dir.path().join("tests/a.py"), "").unwrap();
        assert!(!super::tem_python_scripts(dir.path()));
        fs::create_dir_all(dir.path().join("core/scripts")).unwrap();
        fs::write(dir.path().join("core/scripts/a.py"), "").unwrap();
        assert!(super::tem_python_scripts(dir.path()));
    }

    #[test]
    fn tem_python_sem_py_e_falso() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tests")).unwrap();
        fs::write(dir.path().join("tests/a.test.js"), "").unwrap();
        assert!(!super::tem_python(dir.path()));
    }

    #[test]
    fn omit_legados_le_as_listas() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("core/scripts");
        fs::create_dir_all(&scripts).unwrap();
        fs::write(
            scripts.join("python_legado.txt"),
            "# comentario\n\nparity.py\nkf_bin.py\n",
        )
        .unwrap();
        fs::write(scripts.join("python_portado.txt"), "ds_core.py\n").unwrap();
        assert_eq!(
            omit_legados(dir.path()),
            vec![
                "core/scripts/parity.py",
                "core/scripts/kf_bin.py",
                "core/scripts/ds_core.py"
            ]
        );
    }

    #[test]
    fn omit_legados_sem_listas_e_vazio() {
        let dir = tempfile::tempdir().unwrap();
        assert!(omit_legados(dir.path()).is_empty());
    }

    #[test]
    fn config_omit_tem_seccao_report_e_padroes() {
        let omit = vec!["core/scripts/parity.py".to_string()];
        assert_eq!(
            config_omit(&omit),
            "[report]\nomit =\n    core/scripts/parity.py\n"
        );
    }
}
