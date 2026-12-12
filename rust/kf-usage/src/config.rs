use serde_json::Value;
use std::path::Path;

pub struct Config {
    pub reports_dir: String,
    pub sources: Vec<String>,
    pub prices: Option<String>,
}

fn default_sources() -> Vec<String> {
    vec!["claude".to_string(), "codex".to_string()]
}

pub fn read_config(repo: &Path) -> Config {
    let data: Value = std::fs::read_to_string(repo.join("kaizen.config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let obj = data.as_object();

    let mut reports_dir = "reports/usage".to_string();
    let mut sources = default_sources();
    let mut prices: Option<String> = None;

    if let Some(map) = obj {
        if let Some(v) = map.get("reportsDir") {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    reports_dir = s.to_string();
                }
            }
        }
        if let Some(v) = map.get("sources") {
            sources = match v {
                Value::String(s) => s.split(',').map(|x| x.trim().to_string()).collect(),
                Value::Array(items) => items
                    .iter()
                    .filter_map(|x| x.as_str())
                    .map(|x| x.to_string())
                    .collect(),
                _ => default_sources(),
            };
        }
        if let Some(v) = map.get("prices") {
            prices = v.as_str().map(|x| x.to_string());
        }
    }

    Config {
        reports_dir,
        sources,
        prices,
    }
}
