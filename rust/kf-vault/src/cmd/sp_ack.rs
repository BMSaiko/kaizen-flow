use std::path::{Path, PathBuf};

pub const ACK_TIMEOUT: f64 = 60.0;

pub fn slug_of(sp: &str) -> String {
    Path::new(sp)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| sp.to_string())
}

pub fn pending_path(dir: &Path, sp: &str) -> PathBuf {
    dir.join(format!("ack-{}.pending", slug_of(sp)))
}

pub fn stats_path(dir: &Path) -> PathBuf {
    dir.join("ack-stats.log")
}

pub fn mark_pending(dir: &Path, sp: &str, now: f64) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(pending_path(dir, sp), format!("{now}\n")).map_err(|e| e.to_string())
}

pub fn is_pending(dir: &Path, sp: &str) -> bool {
    pending_path(dir, sp).exists()
}

pub fn ack(dir: &Path, sp: &str, now: f64) -> Result<Option<f64>, String> {
    let p = pending_path(dir, sp);
    let Ok(raw) = std::fs::read_to_string(&p) else {
        return Ok(None);
    };
    let start: f64 = raw
        .trim()
        .parse()
        .map_err(|_| "marcador de ack ilegível".to_string())?;
    std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    let latency = (now - start).max(0.0);
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(stats_path(dir))
        .map_err(|e| e.to_string())?;
    writeln!(f, "{} {:.1} {}", now as u64, latency, slug_of(sp)).map_err(|e| e.to_string())?;
    Ok(Some(latency))
}

pub fn stats(dir: &Path) -> String {
    let raw = std::fs::read_to_string(stats_path(dir)).unwrap_or_default();
    let mut v: Vec<f64> = raw
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1)?.parse().ok())
        .collect();
    if v.is_empty() {
        return "sem handoffs confirmados".into();
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    let median = v[v.len() / 2];
    format!(
        "{} handoffs confirmados; latência média {:.1}s, mediana {:.1}s, máx {:.1}s",
        v.len(),
        mean,
        median,
        v[v.len() - 1]
    )
}

pub fn wait_ack(
    dir: &Path,
    sp: &str,
    timeout: f64,
    sleep: &mut dyn FnMut(f64),
    now: &dyn Fn() -> f64,
) -> Result<(), String> {
    let start = now();
    loop {
        if !is_pending(dir, sp) {
            return Ok(());
        }
        if now() - start >= timeout {
            return Err(format!(
                "sessão nova não confirmou (--ack) em {:.0}s: {}",
                timeout,
                slug_of(sp)
            ));
        }
        sleep(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kfack-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ack_clears_pending_and_records_latency() {
        let d = tmp("a");
        mark_pending(&d, "/x/sp-a.md", 100.0).unwrap();
        assert!(is_pending(&d, "/x/sp-a.md"));
        assert_eq!(ack(&d, "sp-a", 112.5).unwrap(), Some(12.5));
        assert!(!is_pending(&d, "sp-a"));
        assert!(std::fs::read_to_string(stats_path(&d))
            .unwrap()
            .contains("12.5 sp-a"));
        assert_eq!(ack(&d, "sp-a", 120.0).unwrap(), None);
    }

    #[test]
    fn stats_summarises_latencies() {
        let d = tmp("s");
        assert_eq!(stats(&d), "sem handoffs confirmados");
        for (i, t) in [10.0, 20.0, 60.0].iter().enumerate() {
            mark_pending(&d, &format!("s{i}"), 0.0).unwrap();
            ack(&d, &format!("s{i}"), *t).unwrap();
        }
        let r = stats(&d);
        assert!(
            r.contains("3 handoffs") && r.contains("média 30.0s") && r.contains("mediana 20.0s")
        );
    }

    #[test]
    fn lost_send_is_not_silent() {
        let d = tmp("b");
        mark_pending(&d, "sp-b", 0.0).unwrap();
        let t = Cell::new(0.0);
        let r = wait_ack(&d, "sp-b", 60.0, &mut |s| t.set(t.get() + s), &|| t.get());
        assert!(r.unwrap_err().contains("não confirmou"));
    }

    #[test]
    fn acked_wait_returns_ok() {
        let d = tmp("c");
        mark_pending(&d, "sp-c", 0.0).unwrap();
        let t = Cell::new(0.0);
        let dd = d.clone();
        let r = wait_ack(
            &d,
            "sp-c",
            60.0,
            &mut |s| {
                t.set(t.get() + s);
                if t.get() >= 5.0 {
                    ack(&dd, "sp-c", t.get()).unwrap();
                }
            },
            &|| t.get(),
        );
        assert!(r.is_ok());
    }
}
