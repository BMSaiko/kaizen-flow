use serde_json::Value;
use std::path::Path;

pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

pub struct Pricing {
    models: Vec<(String, ModelPrice)>,
}

const BUNDLED: &str = include_str!("../prices.json"); // auditar: ok include_str! resolve em compilação, sem input de utilizador

fn numeric(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

fn valid_price(p: &Value) -> bool {
    let obj = match p.as_object() {
        Some(o) => o,
        None => return false,
    };
    for key in ["in", "out"] {
        match obj.get(key) {
            Some(Value::Number(n)) => match n.as_f64() {
                Some(x) if x >= 0.0 => {}
                _ => return false,
            },
            _ => return false,
        }
    }
    true
}

fn parse_models(text: &str, shown: &str) -> Result<Vec<(String, ModelPrice)>, String> {
    let data: Value = serde_json::from_str(text)
        .map_err(|_| format!("prices file {shown}: expected an object with a 'models' object"))?;
    let models = data
        .get("models")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("prices file {shown}: expected an object with a 'models' object"))?;
    let mut out = Vec::new();
    for (k, p) in models {
        let obj = p.as_object().filter(|_| valid_price(p));
        let price = |key: &str| obj.and_then(|o| numeric(o.get(key)));
        let (Some(obj), Some(input), Some(output)) = (obj, price("in"), price("out")) else {
            return Err(format!(
                "prices file {shown}: model '{k}' needs numeric 'in' and 'out' (USD per million tokens)"
            ));
        };
        out.push((
            k.clone(),
            ModelPrice {
                input,
                output,
                cache_read: numeric(obj.get("cache_read")),
                cache_write: numeric(obj.get("cache_write")),
            },
        ));
    }
    Ok(out)
}

impl Pricing {
    pub fn load(path: Option<&Path>) -> Result<Pricing, String> {
        match path {
            Some(p) => {
                let shown = p.display().to_string();
                let text = std::fs::read_to_string(p)
                    .map_err(|e| format!("cannot read prices file {shown}: {e}"))?;
                Ok(Pricing {
                    models: parse_models(&text, &shown)?,
                })
            }
            None => Ok(Pricing {
                models: parse_models(BUNDLED, "usage/prices.json")?,
            }),
        }
    }

    pub fn from_models(models: Vec<(String, ModelPrice)>) -> Pricing {
        Pricing { models }
    }

    pub fn lookup(&self, model: &str) -> Option<&ModelPrice> {
        let mut best: Option<(&str, &ModelPrice)> = None;
        for (k, p) in &self.models {
            if model.starts_with(k.as_str()) {
                match best {
                    None => best = Some((k, p)),
                    Some((bk, _)) if k.len() > bk.len() => best = Some((k, p)),
                    _ => {}
                }
            }
        }
        best.map(|(_, p)| p)
    }

    pub fn cost(
        &self,
        input: i64,
        output: i64,
        cache_read: i64,
        cache_write: i64,
        model: &str,
    ) -> Option<f64> {
        let p = self.lookup(model)?;
        let write = p.cache_write.unwrap_or(p.input * 1.25);
        let read = p.cache_read.unwrap_or(p.input);
        Some(
            (input as f64 * p.input
                + output as f64 * p.output
                + cache_write as f64 * write
                + cache_read as f64 * read)
                / 1e6,
        )
    }
}
