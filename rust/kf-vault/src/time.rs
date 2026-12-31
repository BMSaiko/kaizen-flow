//! Tempo: epoch, `strftime("%Y-%m-%dT%H:%M:%SZ")` e idade em dias (sem dependências).

use std::time::{SystemTime, UNIX_EPOCH};

/// Segundos desde a época (`KF_NOW` fixa o relógio para testes determinísticos).
pub(crate) fn agora() -> i64 {
    if let Ok(v) = std::env::var("KF_NOW") {
        if let Ok(n) = v.trim().parse::<i64>() {
            return n;
        }
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// `(ano, mês, dia)` a partir de dias desde 1970-01-01 (algoritmo de H. Hinnant).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")`.
pub(crate) fn iso_z(epoch: i64) -> String {
    let dias = epoch.div_euclid(86_400);
    let (ano, mes, dia) = civil_from_days(dias);
    let s = epoch.rem_euclid(86_400);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

/// `(ano, mês, dia)` locais a partir do epoch (UTC).
pub(crate) fn data(epoch: i64) -> (i64, i64, i64) {
    civil_from_days(epoch.div_euclid(86_400))
}

/// Dias desde 1970-01-01 para `(ano, mês, dia)` (algoritmo de H. Hinnant, inverso).
pub(crate) fn data_for_days(ano: i64, mes: i64, dia: i64) -> i64 {
    let y = if mes <= 2 { ano - 1 } else { ano };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = if mes > 2 { mes - 3 } else { mes + 9 };
    let doy = (153 * m + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `(ano, mês, dia)` a partir de dias desde 1970-01-01.
pub(crate) fn data_de_dias(dias: i64) -> (i64, i64, i64) {
    civil_from_days(dias)
}

/// `int((time.time() - mtime) // 86400)`.
pub(crate) fn dias_desde(mtime: i64) -> i64 {
    (agora() - mtime).div_euclid(86_400)
}
