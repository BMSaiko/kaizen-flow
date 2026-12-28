use serde_json::Value;
use std::path::Path;

pub struct Config {
    pub reports_dir: String,
    pub prices: Option<String>,
}

pub fn read_config(repo: &Path) -> Config {
    let data: Value = std::fs::read_to_string(repo.join("kaizen.config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let obj = data.as_object();

    let mut reports_dir = "reports/usage".to_string();
    let mut prices: Option<String> = None;

    if let Some(map) = obj {
        if let Some(v) = map.get("reportsDir") {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    reports_dir = s.to_string();
                }
            }
        }
        if let Some(v) = map.get("prices") {
            prices = v.as_str().map(|x| x.to_string());
        }
    }

    Config {
        reports_dir,
        prices,
    }
}
