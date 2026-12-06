use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Saida {
    pub rc: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn run(argv: &[&str], cwd: Option<&str>, timeout: Duration) -> Result<Saida, String> {
    run_ex(argv, cwd, &[], None, timeout)
}

pub fn run_ex(
    argv: &[&str],
    cwd: Option<&str>,
    env: &[(String, String)],
    input: Option<&str>,
    timeout: Duration,
) -> Result<Saida, String> {
    let (prog, resto) = argv.split_first().ok_or("argv vazio")?;
    let mut cmd = Command::new(prog);
    cmd.args(resto)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let mut filho = cmd.spawn().map_err(|e| format!("{prog}: {e}"))?;
    if let (Some(texto), Some(mut si)) = (input, filho.stdin.take()) {
        let texto = texto.to_string();
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = si.write_all(texto.as_bytes());
        });
    }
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
        let _g = crate::spcore::cwd_lock();
        let casa = std::env::temp_dir();
        let s = run(
            &["sh", "-c", "echo ola; echo erro >&2; exit 3"],
            Some(casa.to_str().unwrap_or(".")),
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
        let _g = crate::spcore::cwd_lock();
        let casa = std::env::temp_dir();
        let e = run(
            &["sleep", "5"],
            Some(casa.to_str().unwrap_or(".")),
            Duration::from_millis(100),
        )
            .err()
            .unwrap();
        assert!(e.contains("timeout"));
    }

    #[test]
    fn env_e_stdin() {
        let _g = crate::spcore::cwd_lock();
        let casa = std::env::temp_dir();
        let env = vec![("KX".to_string(), "v1".to_string())];
        let s = run_ex(
            &["sh", "-c", "printf %s \"$KX\"; cat"],
            Some(casa.to_str().unwrap_or(".")),
            &env,
            Some("-dentro"),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(s.stdout, "v1-dentro");
    }

    #[test]
    fn inexistente() {
        assert!(run(&["kf-nao-existe-xyz"], None, Duration::from_secs(1)).is_err());
    }
}
