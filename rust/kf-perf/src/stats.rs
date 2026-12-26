use serde::{Deserialize, Serialize};

pub const MIN_GAIN: f64 = 0.20;
pub const REGRESSION_RATIO: f64 = 0.25;
pub const REGRESSION_FLOOR_MS: f64 = 2.0;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Sample {
    pub name: String,
    pub usage: String,
    pub rc: i32,
    pub median_ms: f64,
    pub p25_ms: f64,
    pub p95_ms: f64,
    pub iqr_ms: f64,
    pub runs: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Faster,
    Same,
    Slower,
}

pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return 0.0;
    };
    let pos = q * last as f64;
    let low = pos.floor() as usize;
    let high = pos.ceil() as usize;
    sorted[low] + (sorted[high] - sorted[low]) * (pos - low as f64)
}

pub fn summarize(name: &str, usage: &str, rc: i32, seconds: &[f64]) -> Sample {
    let mut ms: Vec<f64> = seconds.iter().map(|s| s * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    let p25 = percentile(&ms, 0.25);
    Sample {
        name: name.to_string(),
        usage: usage.to_string(),
        rc,
        median_ms: percentile(&ms, 0.5),
        p25_ms: p25,
        p95_ms: percentile(&ms, 0.95),
        iqr_ms: percentile(&ms, 0.75) - p25,
        runs: ms.len(),
    }
}

pub fn gain_beyond_noise(base: &Sample, new: &Sample) -> f64 {
    let noise = base.iqr_ms.max(new.iqr_ms);
    (base.median_ms - new.median_ms - noise) / base.median_ms
}

pub fn verdict(base: &Sample, new: &Sample) -> Verdict {
    let noise = base.iqr_ms.max(new.iqr_ms);
    let slack = (base.median_ms * REGRESSION_RATIO)
        .max(noise * 2.0)
        .max(REGRESSION_FLOOR_MS);
    if new.median_ms - base.median_ms > slack {
        Verdict::Slower
    } else if gain_beyond_noise(base, new) >= MIN_GAIN {
        Verdict::Faster
    } else {
        Verdict::Same
    }
}
