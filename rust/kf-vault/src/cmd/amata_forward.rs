use std::path::PathBuf;
use std::process::Command;

fn root_dir() -> PathBuf {
    match std::env::var("AMATA_ROOT") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => crate::root::vault_root(),
    }
}

fn interpreters() -> Vec<String> {
    match std::env::var("AMATA_PYTHON") {
        Ok(v) if !v.is_empty() => vec![v],
        _ => vec!["python".to_string(), "python3".to_string()],
    }
}

fn run_capture(script: &str, args: &[String]) -> (String, String, i32) {
    let path = root_dir().join("scripts").join(script);
    if !path.is_file() {
        return (
            String::new(),
            format!("{script}: not found at {}\n", path.display()),
            2,
        );
    }
    for python in interpreters() {
        let spawned = Command::new(&python).arg(&path).args(args).status();
        match spawned {
            Ok(status) => return (String::new(), String::new(), status.code().unwrap_or(1)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return (String::new(), format!("{python}: {e}\n"), 1),
        }
    }
    (
        String::new(),
        "python interpreter not found\n".to_string(),
        2,
    )
}

fn finish(result: (String, String, i32)) -> u8 {
    let (out, err, rc) = result;
    print!("{out}");
    eprint!("{err}");
    rc as u8
}

const PY: &str = "py";

pub fn ai(args: &[String]) -> u8 {
    finish(run_capture(&format!("amata-ai.{PY}"), args))
}

pub fn pi(args: &[String]) -> u8 {
    finish(run_capture(&format!("amata-pi.{PY}"), args))
}

pub fn et(args: &[String]) -> u8 {
    finish(run_capture(&format!("amata-et.{PY}"), args))
}
