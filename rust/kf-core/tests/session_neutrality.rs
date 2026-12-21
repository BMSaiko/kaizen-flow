use std::fs;
use std::path::{Path, PathBuf};

const FORBIDDEN: [&str; 6] = [
    "CLAUDE_CODE_SESSION_ID",
    "PI_SESSION_ID",
    "CLAUDE_PID",
    "CLAUDE_CONTEXT_LIMIT",
    "CLAUDE_PROJECT_DIR",
    "KF_SESSION_ID",
];

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if n != "target" && n != "tests" {
                walk(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn harness_session_vars_only_in_session_module() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut bad = Vec::new();
    for f in files {
        if f.ends_with("kf-core/src/session.rs") {
            continue;
        }
        let text = fs::read_to_string(&f).unwrap_or_default();
        let prod = text.split("#[cfg(test)]").next().unwrap_or("");
        for v in FORBIDDEN {
            if prod.contains(v) {
                bad.push(format!("{}: {v}", f.display()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
