use crate::model::split_ref;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

const PY: &str = "py";

fn tool(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| default.to_string())
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn tail<T>(v: &[T], k: usize) -> &[T] {
    if k == 0 || k >= v.len() {
        v
    } else {
        &v[v.len() - k..]
    }
}

type CaseKey = (Vec<String>, String);

fn parse_junit(xml: &str) -> HashMap<CaseKey, bool> {
    let open = Regex::new(r#"<testcase\b((?:[^>"]|"[^"]*")*?)(/?)>"#).unwrap();
    let attr = Regex::new(r#"(\w+)="([^"]*)""#).unwrap();
    let mut cases: HashMap<CaseKey, bool> = HashMap::new();
    for m in open.captures_iter(xml) {
        let mut classname = String::new();
        let mut name = String::new();
        for a in attr.captures_iter(&m[1]) {
            match &a[1] {
                "classname" => classname = unescape(&a[2]),
                "name" => name = unescape(&a[2]),
                _ => {}
            }
        }
        let clean = if &m[2] == "/" {
            true
        } else {
            let end = m.get(0).unwrap().end();
            let rest = &xml[end..];
            let close = rest.find("</testcase>").unwrap_or(rest.len());
            !rest[..close].contains('<')
        };
        let key = (
            classname.split('.').map(str::to_string).collect::<Vec<_>>(),
            name.split('[').next().unwrap_or("").to_string(),
        );
        let previous = cases.get(&key).copied().unwrap_or(true);
        cases.insert(key, previous && clean);
    }
    cases
}

pub fn evaluate_junit(xml: &str, refs: &[String]) -> HashMap<String, bool> {
    let cases = parse_junit(xml);
    let mut out = HashMap::new();
    for r in refs {
        let id = r.replace('\\', "/");
        let pieces: Vec<&str> = id.split("::").collect();
        let path = pieces[0];
        let middle = &pieces[1..];
        let last = middle.last().copied().unwrap_or("");
        let suf = format!(".{PY}");
        let stem = path
            .strip_suffix(suf.as_str())
            .unwrap_or(&path[..path.len().saturating_sub(suf.len())]);
        let mut target: Vec<String> = stem.split('/').map(str::to_string).collect();
        if middle.len() > 1 {
            target.extend(middle[..middle.len() - 1].iter().map(|s| s.to_string()));
        }
        let found: Vec<bool> = cases
            .iter()
            .filter(|((p, n), _)| {
                n == last
                    && (tail(p, target.len()) == target.as_slice()
                        || tail(&target, p.len()) == p.as_slice())
            })
            .map(|(_, ok)| *ok)
            .collect();
        out.insert(r.clone(), !found.is_empty() && found.iter().all(|b| *b));
    }
    out
}

fn run_py(refs: &[String], root: &Path) -> HashMap<String, bool> {
    if refs.is_empty() {
        return HashMap::new();
    }
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(_) => return refs.iter().map(|r| (r.clone(), false)).collect(),
    };
    let xml_path = dir.path().join("r.xml");
    let ids: Vec<String> = refs.iter().map(|r| r.replace('\\', "/")).collect();
    let _ = Command::new(tool("KF_CATALOG_PYTHON", "python3"))
        .args([
            "-m",
            "pytest",
            "-q",
            "-p",
            "no:cacheprovider",
            "-o",
            "junit_family=xunit2",
        ])
        .arg(format!("--junitxml={}", xml_path.display()))
        .args(&ids)
        .current_dir(root)
        .output();
    let xml = std::fs::read(&xml_path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    evaluate_junit(&xml, refs)
}

fn count(stdout: &str, label: &str) -> Option<u64> {
    Regex::new(&format!(r"(?m)^# {label} (\d+)"))
        .ok()?
        .captures(stdout)
        .and_then(|c| c[1].parse().ok())
}

fn run_js(reference: &str, root: &Path) -> bool {
    let Some((path, name)) = split_ref(&Value::String(reference.to_string())) else {
        return false;
    };
    let pattern = format!("^{}$", regex::escape(&name));
    let Ok(out) = Command::new(tool("KF_CATALOG_NODE", "node"))
        .arg("--test-reporter=tap")
        .arg(format!("--test-name-pattern={pattern}"))
        .arg(&path)
        .current_dir(root)
        .output()
    else {
        return false;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    out.status.success()
        && count(&stdout, "pass").map(|n| n >= 1).unwrap_or(false)
        && count(&stdout, "fail") == Some(0)
}

fn run_rs(reference: &str, root: &Path) -> bool {
    let Some((path, name)) = split_ref(&Value::String(reference.to_string())) else {
        return false;
    };
    let parts: Vec<&str> = Path::new(&path)
        .components()
        .map(|c| c.as_os_str().to_str().unwrap_or(""))
        .collect();
    let mut cmd = Command::new(tool("KF_CATALOG_CARGO", "cargo"));
    cmd.args(["test", "--manifest-path", "rust/Cargo.toml", "-p"]);
    if parts.len() == 4 && parts[0] == "rust" && parts[2] == "tests" {
        let stem = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        cmd.arg(parts[1])
            .args(["--test", stem])
            .arg(&name)
            .args(["--", "--exact"]);
    } else if parts.len() >= 4 && parts[0] == "rust" && parts[2] == "src" {
        cmd.arg(parts[1]).arg("--lib").arg(&name);
    } else {
        return false;
    }
    let Ok(out) = cmd.current_dir(root).output() else {
        return false;
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    out.status.success()
        && Regex::new(r"test result: ok\. 1 passed")
            .unwrap()
            .is_match(&stdout)
}

pub fn run_tests(refs: &[String], root: &Path) -> HashMap<String, bool> {
    let ext = |r: &String| split_ref(&Value::String(r.clone())).map(|(p, _)| p);
    let py: Vec<String> = refs
        .iter()
        .filter(|r| {
            ext(r)
                .map(|p| p.ends_with(format!(".{PY}").as_str()))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    let mut results = run_py(&py, root);
    for r in refs {
        if results.contains_key(r) {
            continue;
        }
        let ok = match ext(r) {
            Some(p) if p.ends_with(".js") => run_js(r, root),
            Some(p) if p.ends_with(".rs") => run_rs(r, root),
            _ => false,
        };
        results.insert(r.clone(), ok);
    }
    results
}
