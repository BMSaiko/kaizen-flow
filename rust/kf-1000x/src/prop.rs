use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Deserialize, Debug)]
pub struct Entry {
    pub bug: String,
    pub file: String,
    pub test: String,
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

pub fn is_property_test(source: &str, name: &str) -> bool {
    source.contains("proptest!") && source.contains(&format!("fn {name}("))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.first().map(String::as_str) != Some("check") {
        return (String::new(), "usage: kf 1000x prop check --registry FILE --root DIR\n".to_string(), 2);
    }
    let Some(registry) = flag(args, "--registry") else {
        return (String::new(), "missing --registry\n".to_string(), 2);
    };
    let root = flag(args, "--root").unwrap_or_else(|| ".".to_string());
    let entries: Vec<Entry> = match fs::read_to_string(&registry)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(entries) => entries,
        Err(e) => return (String::new(), format!("{registry}: {e}\n"), 1),
    };
    let mut out = String::new();
    let mut covered = 0;
    let mut missing = 0;
    for entry in &entries {
        let source = fs::read_to_string(Path::new(&root).join(&entry.file)).unwrap_or_default();
        if is_property_test(&source, &entry.test) {
            covered += 1;
        } else {
            missing += 1;
            out.push_str(&format!("missing: {} ({}::{})\n", entry.bug, entry.file, entry.test));
        }
    }
    out.push_str(&format!("{covered} covered, {missing} missing\n"));
    (out, String::new(), if missing == 0 { 0 } else { 1 })
}
