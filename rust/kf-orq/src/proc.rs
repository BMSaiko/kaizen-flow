//! `std::process` com timeout: o equivalente de `subprocess.run(..., timeout=)` do Python.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Saida {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Corre `argv` (com `cwd` opcional). `Err` = não arrancou ou excedeu `timeout` (o filho é morto).
pub fn run(argv: &[&str], cwd: Option<&str>, timeout: Duration) -> Result<Saida, String> {
    let (prog, resto) = argv.split_first().ok_or("argv vazio")?;
    let mut cmd = Command::new(prog);
    cmd.args(resto).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let mut filho = cmd.spawn().map_err(|e| format!("{prog}: {e}"))?;
    let mut so = filho.stdout.take().ok_or("sem stdout")?;
    let mut se = filho.stderr.take().ok_or("sem stderr")?;
    let t_so = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t_se = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let inicio = Instant::now();
    let rc = loop {
        match filho.try_wait() {
            Ok(Some(s)) => break s.code().unwrap_or(-1),
            Ok(None) => {
                if inicio.elapsed() >= timeout {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Err(format!("{prog}: timeout de {}s", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("{prog}: {e}")),
        }
    };
    let so = t_so.join().unwrap_or_default();
    let se = t_se.join().unwrap_or_default();
    Ok(Saida { rc, stdout: String::from_utf8_lossy(&so).into_owned(), stderr: String::from_utf8_lossy(&se).into_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rc_e_saida() {
        let s = run(&["sh", "-c", "echo ola; echo erro >&2; exit 3"], None, Duration::from_secs(5)).unwrap();
        assert_eq!((s.rc, s.stdout.as_str(), s.stderr.as_str()), (3, "ola\n", "erro\n"));
    }

    #[test]
    fn timeout_mata() {
        let e = run(&["sleep", "5"], None, Duration::from_millis(100)).err().unwrap();
        assert!(e.contains("timeout"));
    }

    #[test]
    fn inexistente() {
        assert!(run(&["kf-nao-existe-xyz"], None, Duration::from_secs(1)).is_err());
    }
}
