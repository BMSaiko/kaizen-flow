//! `std::process` com timeout: o equivalente de `subprocess.run(..., timeout=)` do Python.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum RunError {
    Failed(String),
    Timeout(String),
}

impl RunError {
    fn into_text(self) -> String {
        match self {
            RunError::Failed(e) | RunError::Timeout(e) => e,
        }
    }
}

pub struct Saida {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Corre `argv` (com `cwd` opcional). `Err` = não arrancou ou excedeu `timeout` (o filho é morto).
pub fn run(argv: &[&str], cwd: Option<&str>, timeout: Duration) -> Result<Saida, String> {
    run_ex(argv, cwd, &[], None, timeout)
}

/// Como `run`, com variáveis de ambiente extra (`env`) e texto para o `stdin` (`input`).
pub(crate) fn run_ex(
    argv: &[&str],
    cwd: Option<&str>,
    env: &[(String, String)],
    input: Option<&str>,
    timeout: Duration,
) -> Result<Saida, String> {
    run_full(argv, cwd, env, &[], input, timeout)
}

/// Como `run_ex`, tirando também as variáveis de ambiente de `env_remove` ao filho.
pub(crate) fn run_full(
    argv: &[&str],
    cwd: Option<&str>,
    env: &[(String, String)],
    env_remove: &[&str],
    input: Option<&str>,
    timeout: Duration,
) -> Result<Saida, String> {
    execute(argv, cwd, env, env_remove, input, timeout).map_err(RunError::into_text)
}

pub fn run_with_input(
    argv: &[&str],
    cwd: Option<&str>,
    input: &str,
    timeout: Duration,
) -> Result<Saida, RunError> {
    execute(argv, cwd, &[], &[], Some(input), timeout)
}

fn execute(
    argv: &[&str],
    cwd: Option<&str>,
    env: &[(String, String)],
    env_remove: &[&str],
    input: Option<&str>,
    timeout: Duration,
) -> Result<Saida, RunError> {
    let failed = RunError::Failed;
    let (prog, resto) = argv
        .split_first()
        .ok_or_else(|| failed("argv vazio".into()))?;
    let mut cmd = Command::new(prog);
    cmd.args(resto)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    for k in env_remove {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let mut filho = cmd.spawn().map_err(|e| failed(format!("{prog}: {e}")))?;
    if let (Some(texto), Some(mut si)) = (input, filho.stdin.take()) {
        let texto = texto.to_string();
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = si.write_all(texto.as_bytes());
        });
    }
    let mut so = filho
        .stdout
        .take()
        .ok_or_else(|| failed("sem stdout".into()))?;
    let mut se = filho
        .stderr
        .take()
        .ok_or_else(|| failed("sem stderr".into()))?;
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
                    return Err(RunError::Timeout(format!(
                        "{prog}: timeout de {}s",
                        timeout.as_secs()
                    )));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(failed(format!("{prog}: {e}"))),
        }
    };
    let so = t_so.join().unwrap_or_default();
    let se = t_se.join().unwrap_or_default();
    Ok(Saida {
        rc,
        stdout: String::from_utf8_lossy(&so).into_owned(),
        stderr: String::from_utf8_lossy(&se).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rc_e_saida() {
        let s = run(
            &["sh", "-c", "echo ola; echo erro >&2; exit 3"],
            None,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            (s.rc, s.stdout.as_str(), s.stderr.as_str()),
            (3, "ola\n", "erro\n")
        );
    }

    #[test]
    fn timeout_mata() {
        let e = run(&["sleep", "5"], None, Duration::from_millis(100))
            .err()
            .unwrap();
        assert!(e.contains("timeout"));
    }

    #[test]
    fn env_e_stdin() {
        let env = vec![("KX".to_string(), "v1".to_string())];
        let s = run_ex(
            &["sh", "-c", "printf %s \"$KX\"; cat"],
            None,
            &env,
            Some("-dentro"),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(s.stdout, "v1-dentro");
    }

    #[test]
    fn timeout_is_told_apart_from_a_failed_start() {
        let slow = run_with_input(&["sleep", "5"], None, "", Duration::from_millis(100));
        assert!(matches!(slow, Err(RunError::Timeout(_))));
        let missing = run_with_input(&["kf-nao-existe-xyz"], None, "", Duration::from_secs(1));
        assert!(matches!(missing, Err(RunError::Failed(_))));
        let echo = run_with_input(&["cat"], None, "dentro", Duration::from_secs(5))
            .unwrap_or_else(|_| panic!());
        assert_eq!((echo.rc, echo.stdout.as_str()), (0, "dentro"));
    }

    #[test]
    fn inexistente() {
        assert!(run(&["kf-nao-existe-xyz"], None, Duration::from_secs(1)).is_err());
    }
}
