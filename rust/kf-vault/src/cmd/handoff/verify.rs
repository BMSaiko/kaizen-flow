use super::file::{check, CLAIMED_SUFFIX};
use crate::cmd::handoff_pane::{err, HandoffError, Res};
use std::path::{Path, PathBuf};

pub(crate) fn has_verify_block(body: &str) -> bool {
    body.lines().any(|l| l.starts_with("## Verify"))
}

#[cfg(test)]
pub(crate) fn validate_v2(body: &str) -> Res<()> {
    report(v2_problems(body))
}

#[cfg(test)]
fn report(problems: Vec<String>) -> Res<()> {
    kf_orq::handoff_policy::report(problems).map_err(HandoffError)
}

pub(crate) fn v2_problems(body: &str) -> Vec<String> {
    let required: [(&str, &regex::Regex); 4] = [
        ("SP", kf_core::rx!(r"(?im)^\s*[-*]?\s*\**\s*SP\**\s*:\s*\S")),
        (
            "Fase",
            kf_core::rx!(r"(?im)^\s*[-*]?\s*\**\s*Fase\**\s*:\s*\S"),
        ),
        (
            "Próximo comando",
            kf_core::rx!(r"(?im)^\s*[-*]?\s*\**\s*Próximo (?:comando|passo)\**\s*:\s*\S"),
        ),
        (
            "Jobs em fundo",
            kf_core::rx!(r"(?im)^\s*[-*]?\s*\**\s*Jobs em fundo\**\s*:\s*\S"),
        ),
    ];
    let mut out = Vec::new();
    for (name, pattern) in required {
        if !pattern.is_match(body) {
            out.push(format!("handoff v2 sem o campo obrigatório {name}"));
        }
    }
    if verify_assertions(body).is_empty() {
        out.push("handoff v2 sem bloco ## Verify com asserções".into());
    }
    out
}

#[derive(Default)]
pub(crate) struct VerifyReport {
    pub checked: usize,
    pub failures: Vec<String>,
}

pub(crate) fn verify_assertions(text: &str) -> Vec<String> {
    let mut in_block = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with("## Verify") {
            in_block = true;
            continue;
        }
        if in_block && line.starts_with("## ") {
            break;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            if in_block {
                out.push(rest.trim().to_string());
            }
        }
    }
    out
}

pub(crate) fn proc_cmdline(pid: i64) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
        .unwrap_or_default()
        .replace('\0', " ")
        .trim()
        .to_string()
}

pub(crate) fn run_job_assertion(a: &str) -> Result<(), String> {
    let mut pid: Option<i64> = None;
    let mut cmd: Option<String> = None;
    let mut log: Option<String> = None;
    for tok in a.split_whitespace() {
        if let Some(v) = tok.strip_prefix("pid=") {
            pid = v.parse::<i64>().ok();
        } else if let Some(v) = tok.strip_prefix("cmd=") {
            cmd = Some(v.to_string());
        } else if let Some(v) = tok.strip_prefix("log=") {
            log = Some(v.to_string());
        }
    }
    let (Some(pid), Some(log)) = (pid, log) else {
        return Err(format!(
            "asserção job malformada (pid= e log= obrigatórios): job {a}"
        ));
    };
    if !Path::new(&format!("/proc/{pid}")).exists() {
        return Err(format!("job morto: pid {pid}"));
    }
    if let Some(c) = &cmd {
        let cl = proc_cmdline(pid);
        if !cl.contains(c.as_str()) {
            return Err(format!(
                "job pid {pid} não corresponde a '{c}' (cmdline: {cl})"
            ));
        }
    }
    let lp = Path::new(&log);
    if !lp.exists() {
        return Err(format!("log em falta: {log}"));
    }
    if std::fs::metadata(lp).map(|m| m.len()).unwrap_or(0) == 0 {
        return Err(format!("log vazio: {log}"));
    }
    Ok(())
}

pub(crate) fn run_assertion(a: &str) -> Result<(), String> {
    if let Some(p) = a.strip_prefix("file: ") {
        if Path::new(p.trim()).exists() {
            Ok(())
        } else {
            Err(format!("file em falta: {}", p.trim()))
        }
    } else if let Some(rest) = a.strip_prefix("job: ") {
        run_job_assertion(rest)
    } else {
        Err(format!("asserção desconhecida: {a}"))
    }
}

pub(crate) fn verify(path: &Path) -> Res<VerifyReport> {
    let path = check(path)?;
    let bytes = std::fs::read(&path).map_err(|e| HandoffError(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    let assertions = verify_assertions(&text);
    if assertions.is_empty() {
        eprintln!(
            "aviso: handoff sem bloco Verify (formato v1): {}",
            path.display()
        );
        return Ok(VerifyReport::default());
    }
    let mut report = VerifyReport {
        checked: assertions.len(),
        failures: Vec::new(),
    };
    for a in &assertions {
        if let Err(e) = run_assertion(a) {
            report.failures.push(e);
        }
    }
    Ok(report)
}

pub(crate) fn wait_claim(
    path: &Path,
    timeout: f64,
    sleep: &mut dyn FnMut(f64),
    now: &dyn Fn() -> f64,
) -> Res<()> {
    check(path)?;
    let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", path.display()));
    let start = now();
    loop {
        if claimed.exists() || !path.exists() {
            return Ok(());
        }
        if now() - start >= timeout {
            return err(format!(
                "handoff não reclamado em {:.0}s: {}",
                timeout,
                path.display()
            ));
        }
        sleep(1.0);
    }
}

pub(crate) fn alert(text: &str, log: &Path) {
    eprintln!("handoff: {text}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        use std::io::Write;
        let _ = writeln!(f, "handoff: {text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff::now_epoch;
    use crate::cmd::handoff::testutil::*;
    use crate::cmd::handoff::write;

    #[test]
    fn verify_passes_on_existing_file() {
        let d = dir("verify1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 1);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn verify_fails_on_missing_file() {
        let d = dir("verify2").join("handoffs");
        let body = format!(
            "{BODY}\n## Verify\n- file: {}\n",
            d.join("nao.md").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert!(report.failures.len() == 1);
    }

    #[test]
    fn verify_body_without_block_gets_a_v2_block_that_passes() {
        let d = dir("verify3").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 1);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn validate_v2_accepts_complete_body() {
        validate_v2(BODY_V2).unwrap();
    }

    #[test]
    fn validate_v2_accepts_proximo_passo_alias() {
        let body = BODY_V2.replace("**Próximo comando**", "**Próximo passo**");
        validate_v2(&body).unwrap();
    }

    #[test]
    fn validate_v2_rejects_missing_fields() {
        for (label, drop) in [
            ("SP", "**SP**: kaizenflow-x\n"),
            ("Fase", "**Fase**: da\n"),
            ("Próximo", "**Próximo comando**: cargo test\n"),
            ("Jobs", "**Jobs em fundo**: nenhum\n"),
        ] {
            let body = BODY_V2.replace(drop, "");
            let e = validate_v2(&body).unwrap_err();
            assert!(e.0.contains(label), "esperado {label}: {}", e.0);
        }
    }

    #[test]
    fn validate_v2_rejects_missing_verify_block() {
        let body = BODY_V2.replace("- file: /tmp/x\n", "");
        let e = validate_v2(&body).unwrap_err();
        assert!(e.0.contains("Verify"));
    }

    #[test]
    fn validate_v2_accepts_jobs_with_pid_and_log() {
        let body = BODY_V2.replace(
            "**Jobs em fundo**: nenhum",
            "**Jobs em fundo**: pid=4242 log=/tmp/job.log",
        );
        validate_v2(&body).unwrap();
    }

    #[test]
    fn wait_claim_times_out_without_claim() {
        let d = dir("wait1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let t = std::cell::Cell::new(0.0);
        let e = wait_claim(&p, 60.0, &mut |_| t.set(t.get() + 1.0), &|| t.get()).unwrap_err();
        assert!(e.0.contains("não reclamado") && e.0.contains("60s"));
        assert!(p.exists());
    }

    #[test]
    fn wait_claim_ok_when_claimed_in_time() {
        let d = dir("wait2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", p.display()));
        let t = std::cell::Cell::new(0.0);
        wait_claim(
            &p,
            60.0,
            &mut |_| {
                t.set(t.get() + 5.0);
                std::fs::rename(&p, &claimed).unwrap();
            },
            &|| t.get(),
        )
        .unwrap();
    }

    #[test]
    fn wait_claim_ok_when_consumed() {
        let d = dir("wait3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.md");
        std::fs::write(&p, "x").unwrap();
        let t = std::cell::Cell::new(0.0);
        wait_claim(
            &p,
            60.0,
            &mut |_| {
                t.set(t.get() + 5.0);
                std::fs::remove_file(&p).unwrap();
            },
            &|| t.get(),
        )
        .unwrap();
    }

    #[test]
    fn wait_claim_missing_file_fails() {
        let d = dir("wait4");
        std::fs::create_dir_all(&d).unwrap();
        let e = wait_claim(
            &d.join("handoffs").join("nao.md"),
            60.0,
            &mut |_| {},
            &|| 0.0,
        )
        .unwrap_err();
        assert!(e.0.contains("não existe"));
    }

    #[test]
    fn alert_writes_log_line() {
        let d = dir("alert");
        let log = d.join("handoff-wait.log");
        alert("boom", &log);
        assert!(std::fs::read_to_string(&log).unwrap().contains("boom"));
    }

    #[test]
    fn verify_job_dead_pid_fails() {
        let d = dir("job1").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!(
            "{}## Verify\n- job: pid=1073741824 log=/tmp/x.log\n",
            base_v2()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("morto"));
    }

    #[test]
    fn verify_job_empty_log_fails() {
        let d = dir("job2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "").unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} log={}\n",
            base_v2(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("vazio"));
    }

    #[test]
    fn verify_job_missing_log_fails() {
        let d = dir("job3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} log={}\n",
            base_v2(),
            std::process::id(),
            d.join("nao-existe.log").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("log em falta"));
    }

    #[test]
    fn verify_job_live_with_content_passes() {
        let d = dir("job4").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "a fazer coisas\n").unwrap();
        let body = format!(
            "{}## Verify\n- file: {}\n- job: pid={} log={}\n",
            base_v2(),
            log.display(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.checked, 2);
        assert!(report.failures.is_empty());
    }

    #[test]
    fn verify_job_cmd_mismatch_fails() {
        let d = dir("job5").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let log = d.join("job.log");
        std::fs::write(&log, "x\n").unwrap();
        let body = format!(
            "{}## Verify\n- job: pid={} cmd=kf-comando-xyz-inexistente log={}\n",
            base_v2(),
            std::process::id(),
            log.display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("não corresponde"));
    }

    #[test]
    fn verify_job_malformed_fails() {
        let d = dir("job6").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let body = format!("{}## Verify\n- job: sem campos\n", base_v2());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let report = verify(&p).unwrap();
        assert_eq!(report.failures.len(), 1);
        assert!(report.failures[0].contains("malformada"));
    }
}
