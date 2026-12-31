use crate::local::zoned;
use crate::pricing::Pricing;
use crate::sources::Record;
use jiff::{SignedDuration, Timestamp};
use std::collections::BTreeSet;

pub(crate) const WINDOW_HOURS: i64 = 5;

#[derive(Clone, Copy, Default)]
pub(crate) struct Bucket {
    pub req: i64,
    pub out: i64,
    pub cache_read: i64,
    pub cost: f64,
    pub priced: i64,
}

pub(crate) struct Window {
    pub start: Timestamp,
    pub req: i64,
    pub cost: f64,
}

pub(crate) struct Agg {
    pub day: Vec<(String, Bucket, usize)>,
    pub session: Vec<(String, Bucket, usize)>,
    pub model: Vec<(String, Bucket, usize)>,
    pub windows: Vec<Window>,
    pub unpriced: BTreeSet<String>,
    pub total: Bucket,
}

fn bump(bucket: &mut Bucket, rec: &Record, cost: Option<f64>) {
    bucket.req += 1;
    bucket.out += rec.output;
    bucket.cache_read += rec.cache_read;
    if let Some(c) = cost {
        bucket.cost += c;
        bucket.priced += 1;
    }
}

pub(crate) fn aggregate(recs: &[Record], pricing: &Pricing) -> Agg {
    let mut agg = Agg {
        day: Vec::new(),
        session: Vec::new(),
        model: Vec::new(),
        windows: Vec::new(),
        unpriced: BTreeSet::new(),
        total: Bucket::default(),
    };
    let mut day_pos = std::collections::HashMap::new();
    let mut session_pos = std::collections::HashMap::new();
    let mut model_pos = std::collections::HashMap::new();
    let mut win: Option<Window> = None;

    for (idx, rec) in recs.iter().enumerate() {
        let cost = pricing.cost(
            rec.input,
            rec.output,
            rec.cache_read,
            rec.cache_write,
            &rec.model,
        );
        if cost.is_none() {
            agg.unpriced.insert(rec.model.clone());
        }
        let day_key = zoned(rec.ts).strftime("%Y-%m-%d").to_string();
        let dp = *day_pos.entry(day_key.clone()).or_insert_with(|| {
            agg.day.push((day_key.clone(), Bucket::default(), idx));
            agg.day.len() - 1
        });
        bump(&mut agg.day[dp].1, rec, cost);
        let sp = *session_pos.entry(rec.session.clone()).or_insert_with(|| {
            agg.session
                .push((rec.session.clone(), Bucket::default(), idx));
            agg.session.len() - 1
        });
        bump(&mut agg.session[sp].1, rec, cost);
        let mp = *model_pos.entry(rec.model.clone()).or_insert_with(|| {
            agg.model.push((rec.model.clone(), Bucket::default(), idx));
            agg.model.len() - 1
        });
        bump(&mut agg.model[mp].1, rec, cost);
        bump(&mut agg.total, rec, cost);

        let new_win = match &win {
            None => true,
            Some(w) => rec.ts >= w.start + SignedDuration::from_hours(WINDOW_HOURS),
        };
        if new_win {
            win = Some(Window {
                start: rec.ts,
                req: 0,
                cost: 0.0,
            });
            agg.windows.push(Window {
                start: rec.ts,
                req: 0,
                cost: 0.0,
            });
        }
        let last = agg.windows.len() - 1;
        agg.windows[last].req += 1;
        agg.windows[last].cost += cost.unwrap_or(0.0);
    }
    agg
}
