use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULTS: [(&str, &str); 4] = [
    ("userFullName", "the user"),
    ("userName", "user"),
    ("agentName", "the agent"),
    ("agentSlug", "kaizen"),
];

fn code_root() -> PathBuf {
    match std::env::var("SB_CODE_ROOT") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join("Documents")
            .join("code"),
    }
}

pub fn package() -> PathBuf {
    match std::env::var("KAIZEN_FLOW_HOME") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => match std::env::var("KAIZEN_FLOW_REPO") {
            Ok(v) if !v.is_empty() => PathBuf::from(v),
            _ => code_root().join("kaizen-flow"),
        },
    }
}

#[cfg(test)]
pub(crate) fn core_dir(pkg: Option<&Path>) -> Option<PathBuf> {
    let base = pkg.map(Path::to_path_buf).unwrap_or_else(package);
    let core = base.join("core").join("scripts");
    core.is_dir().then_some(core)
}

pub fn linked(core: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(core)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file() || e.path().is_symlink())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".py"))
        .collect();
    names.sort();
    names
}

pub fn config(vault: &Path) -> Value {
    fs::read_to_string(vault.join("kaizen.config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or(Value::Object(Default::default()))
}

fn marker(b: &[u8], i: usize) -> Option<(usize, &'static str)> {
    if !b[i..].starts_with(b"{{") {
        return None;
    }
    DEFAULTS.iter().find_map(|(k, _)| {
        let m = format!("{{{{{k}}}}}");
        b[i..]
            .starts_with(m.as_bytes())
            .then_some((i + m.len(), *k))
    })
}

pub fn has_marker(b: &[u8]) -> bool {
    (0..b.len()).any(|i| marker(b, i).is_some())
}

fn value(cfg: &Value, k: &str, default: &str) -> String {
    match cfg.get(k) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => default.to_string(),
    }
}

pub fn render(data: &[u8], cfg: &Value) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        match marker(data, i) {
            Some((end, k)) => {
                let d = DEFAULTS
                    .iter()
                    .find(|(c, _)| *c == k)
                    .map(|(_, d)| *d)
                    .unwrap_or("");
                out.extend_from_slice(value(cfg, k, d).as_bytes());
                i = end;
            }
            None => {
                out.push(data[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    static ENV: Mutex<()> = Mutex::new(());

    #[test]
    fn linked_and_core_dir() {
        let t = tempfile::tempdir().unwrap();
        let core = t.path().join("pkg/core/scripts");
        fs::create_dir_all(&core).unwrap();
        fs::write(core.join("wt_redirect.py"), "x").unwrap();
        fs::write(core.join("notes.txt"), "x").unwrap();
        fs::write(core.join("a.py"), "x").unwrap();
        assert_eq!(core_dir(Some(&t.path().join("pkg"))), Some(core.clone()));
        assert_eq!(linked(&core), vec!["a.py", "wt_redirect.py"]);
        assert_eq!(core_dir(Some(&t.path().join("missing"))), None);
    }

    #[test]
    fn package_honours_env() {
        let _g = ENV.lock().unwrap();
        std::env::set_var("KAIZEN_FLOW_HOME", "/tmp/kf-home-x");
        assert_eq!(package(), PathBuf::from("/tmp/kf-home-x"));
        std::env::remove_var("KAIZEN_FLOW_HOME");
        std::env::remove_var("KAIZEN_FLOW_REPO");
        std::env::set_var("SB_CODE_ROOT", "/tmp/kf-code-x");
        assert_eq!(package(), PathBuf::from("/tmp/kf-code-x/kaizen-flow"));
        std::env::set_var("KAIZEN_FLOW_REPO", "/tmp/kf-repo-x");
        assert_eq!(package(), PathBuf::from("/tmp/kf-repo-x"));
        std::env::remove_var("KAIZEN_FLOW_REPO");
        std::env::remove_var("SB_CODE_ROOT");
    }

    #[test]
    fn config_missing_invalid_or_non_object_is_empty() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(config(t.path()), json!({}));
        fs::write(t.path().join("kaizen.config.json"), "{bad").unwrap();
        assert_eq!(config(t.path()), json!({}));
        fs::write(t.path().join("kaizen.config.json"), "[1]").unwrap();
        assert_eq!(config(t.path()), json!({}));
        fs::write(t.path().join("kaizen.config.json"), r#"{"userName":"Ana"}"#).unwrap();
        assert_eq!(config(t.path())["userName"], "Ana");
    }

    #[test]
    fn render_single_pass_with_defaults() {
        let cfg = json!({"userName": "Ana", "agentName": ""});
        let out = render(
            b"{{userName}} {{agentName}} {{userFullName}} {{other}}",
            &cfg,
        );
        assert_eq!(out, b"Ana the agent the user {{other}}");
        let cfg = json!({"userName": "{{agentSlug}}"});
        assert_eq!(render(b"{{userName}}", &cfg), b"{{agentSlug}}");
    }

    #[test]
    fn render_keeps_invalid_utf8_bytes() {
        let out = render(b"\xff{{agentSlug}}\xfe", &json!({}));
        assert_eq!(out, b"\xffkaizen\xfe");
        assert!(has_marker(b"a{{userName}}"));
        assert!(!has_marker(b"a{{nope}}"));
    }
}
