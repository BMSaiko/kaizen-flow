use crate::aggregate::{Agg, Bucket};
use crate::local::zoned;
use jiff::civil::{Date, ISOWeekDate, Weekday};
use jiff::{ToSpan, Zoned};

pub fn fmt(n: i64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.0}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

pub fn usd(v: Option<f64>) -> String {
    match v {
        None => "n/a".to_string(),
        Some(x) => format!("{:.2}", x),
    }
}

fn cell(b: &Bucket) -> String {
    usd(if b.priced > 0 { Some(b.cost) } else { None })
}

fn table(title: &str, rows: Vec<(String, Bucket)>, label: &str) -> Vec<String> {
    let mut lines = vec![
        format!("## {title}"),
        format!("| {label} | requests | output | cache read | $ |"),
        "|---|---|---|---|---|".to_string(),
    ];
    for (k, b) in rows {
        lines.push(format!(
            "| {k} | {} | {} | {} | {} |",
            b.req,
            fmt(b.out),
            fmt(b.cache_read),
            cell(&b)
        ));
    }
    lines
}

pub(crate) fn render_text(agg: &Agg, top: usize) -> String {
    let mut day_rows: Vec<(String, Bucket)> =
        agg.day.iter().map(|(k, b, _)| (k.clone(), *b)).collect();
    day_rows.sort_by(|a, b| a.0.cmp(&b.0));

    let mut model_rows: Vec<(String, Bucket, usize)> = agg
        .model
        .iter()
        .map(|(k, b, i)| (k.clone(), *b, *i))
        .collect();
    model_rows.sort_by(|a, b| {
        b.1.cost
            .partial_cmp(&a.1.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.2.cmp(&b.2))
    });
    let model_rows: Vec<(String, Bucket)> =
        model_rows.into_iter().map(|(k, b, _)| (k, b)).collect();

    let mut session_rows: Vec<(String, Bucket, usize)> = agg
        .session
        .iter()
        .map(|(k, b, i)| (k.clone(), *b, *i))
        .collect();
    session_rows.sort_by(|a, b| {
        b.1.cost
            .partial_cmp(&a.1.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.2.cmp(&b.2))
    });
    session_rows.truncate(top);
    let session_rows: Vec<(String, Bucket)> =
        session_rows.into_iter().map(|(k, b, _)| (k, b)).collect();

    let mut lines = table("By day (cost = API-equivalent)", day_rows, "day");
    lines.push(String::new());
    lines.push(format!(
        "TOTAL: {} requests · {} sessions · ${}",
        agg.total.req,
        agg.session.len(),
        cell(&agg.total)
    ));
    lines.push(String::new());
    lines.extend(table("By model", model_rows, "model"));
    lines.push(String::new());
    lines.extend(table(
        &format!("Top {top} sessions"),
        session_rows,
        "session",
    ));
    lines.push(String::new());
    lines.push("## 5 h windows (start = first request)".to_string());
    for w in agg.windows.iter().rev().take(12).rev() {
        lines.push(format!(
            "- {} · {} requests · ${:.2}",
            zoned(w.start).strftime("%Y-%m-%d %H:%M"),
            w.req,
            w.cost
        ));
    }
    if !agg.unpriced.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "Warning: no price for {} (cost n/a; add them to the prices file).",
            agg.unpriced.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    lines.join("\n")
}

pub(crate) fn week_bounds(label: Option<&str>) -> Result<(Date, Date), String> {
    let mon = match label {
        Some(l) => {
            let parts: Vec<&str> = l.split("-W").collect();
            if parts.len() != 2 {
                return Err(format!(
                    "invalid --week '{l}' (expected YYYY-WNN, e.g. 2026-W42)"
                ));
            }
            let y: i16 = parts[0]
                .trim()
                .parse()
                .map_err(|_| format!("invalid --week '{l}' (expected YYYY-WNN, e.g. 2026-W42)"))?;
            let w: i8 = parts[1]
                .trim()
                .parse()
                .map_err(|_| format!("invalid --week '{l}' (expected YYYY-WNN, e.g. 2026-W42)"))?;
            ISOWeekDate::new(y, w, Weekday::Monday)
                .map(ISOWeekDate::date)
                .ok()
                .ok_or_else(|| format!("invalid --week '{l}' (expected YYYY-WNN, e.g. 2026-W42)"))?
        }
        None => {
            let today = Zoned::now().date();
            today.saturating_sub((i64::from(today.weekday().to_monday_zero_offset()) + 7).days())
        }
    };
    Ok((mon, mon.saturating_add(7.days())))
}

pub(crate) fn week_label(mon: Date) -> String {
    let iso = mon.iso_week_date();
    format!("{}-W{:02}", iso.year(), iso.week())
}

pub(crate) fn render_report(label: &str, mon: Date, nxt: Date, agg: &Agg) -> String {
    let sun = nxt.saturating_sub(1.days());
    let mut lines = vec![
        "---".to_string(),
        "type: usage-report".to_string(),
        format!("week: {label}"),
        format!("from: {mon}"),
        format!("to: {sun}"),
        "---".to_string(),
        format!("# Usage {label} ({mon} to {sun})"),
        String::new(),
    ];
    if agg.total.req == 0 {
        lines.push("No usage this week.".to_string());
        lines.push(String::new());
    } else {
        lines.push(render_text(agg, 5));
        lines.push(String::new());
    }
    lines.join("\n")
}
