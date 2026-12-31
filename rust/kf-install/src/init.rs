use crate::{docs_root_of, lints, sp_root_of, target, Out};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

const METHODS: [&str; 3] = ["worktree-pr", "worktree-merge", "direto"];

fn read_cfg(dest: &Path) -> Option<Map<String, Value>> {
    let f = dest.join("kaizen.config.json");
    if !f.exists() {
        return Some(Map::new());
    }
    let text = fs::read_to_string(&f).ok()?;
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

fn save(dest: &Path, cfg: &Map<String, Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&Value::Object(cfg.clone())).unwrap_or_default();
    let path = dest.join("kaizen.config.json");
    fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

pub fn detect_test_cmd(dest: &Path) -> Option<&'static str> {
    let read = |f: &str| {
        fs::read_to_string(dest.join(f))
            .ok()
            .map(|t| t.trim_start_matches('\u{feff}').to_string())
    };
    if let Some(pkg) = read("package.json") {
        if let Ok(v) = serde_json::from_str::<Value>(&pkg) {
            if let Some(t) = v.pointer("/scripts/test").and_then(Value::as_str) {
                if !t.trim().is_empty() && !t.contains("no test specified") {
                    return Some("npm test");
                }
            }
        }
    }
    if read("pytest.ini").is_some() {
        return Some("pytest");
    }
    if let Some(p) = read("pyproject.toml") {
        if p.lines().any(|l| {
            l.trim_start_matches([' ', '\t'])
                .starts_with("[tool.pytest")
        }) {
            return Some("pytest");
        }
    }
    if read("Cargo.toml").is_some() {
        return Some("cargo test");
    }
    if read("go.mod").is_some() {
        return Some("go test ./...");
    }
    None
}

fn write_test_cmd(dest: &Path) -> Result<Option<&'static str>, String> {
    let Some(mut cfg) = read_cfg(dest) else {
        return Ok(None);
    };
    let mut cur = match cfg.get("test") {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Ok(None),
    };
    if cur
        .get("cmd")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        return Ok(None);
    }
    let Some(cmd) = detect_test_cmd(dest) else {
        return Ok(None);
    };
    cur.insert("cmd".into(), json!(cmd));
    cfg.insert("test".into(), Value::Object(cur));
    save(dest, &cfg)?;
    Ok(Some(cmd))
}

fn write_method(dest: &Path, method: &str) -> Result<bool, String> {
    let Some(mut cfg) = read_cfg(dest) else {
        return Ok(false);
    };
    let mut cur = match cfg.get("desenvolvimento") {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Ok(false),
    };
    if cur.contains_key("metodo") {
        return Ok(false);
    }
    cur.insert("metodo".into(), json!(method));
    cfg.insert("desenvolvimento".into(), Value::Object(cur));
    save(dest, &cfg)?;
    Ok(true)
}

fn write_gate(dest: &Path, commands: &[String]) -> Result<(), String> {
    let mut cfg = read_cfg(dest).ok_or("kaizen.config.json is unreadable")?;
    cfg.insert("gate".into(), json!({ "full": commands }));
    save(dest, &cfg)
}

pub fn install(dest: &Path, method: Option<&str>) -> Result<String, String> {
    if let Some(m) = method {
        if !METHODS.contains(&m) {
            return Err(format!("unknown method: {m} ({})", METHODS.join("|")));
        }
    }
    if dest.exists() && !dest.is_dir() {
        return Err(format!("{} is not a directory", dest.display()));
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let sp = sp_root_of(dest);
    let docs = docs_root_of(dest).unwrap_or_else(|| sp.clone());
    for (kind, root) in [("sp", &sp), ("dr", &docs), ("dp", &docs)] {
        for s in ["TODO", "Doing", "Done"] {
            fs::create_dir_all(root.join("_default").join(kind).join(s))
                .map_err(|e| e.to_string())?;
        }
    }
    let mut out = String::new();
    if let Some(c) = write_test_cmd(dest)? {
        out += &format!("test.cmd detected: {c} (editable in kaizen.config.json)\n");
    }
    if let Some(m) = method {
        if write_method(dest, m)? {
            out += &format!("desenvolvimento.metodo: {m} (kaizen.config.json)\n");
        } else {
            out += "desenvolvimento.metodo kept: already set or kaizen.config.json unreadable\n";
        }
    }
    out += &format!(
        "init: SP, DR and DP folders created in {}\n",
        dest.display()
    );
    Ok(out)
}

fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-".contains(c);
    if word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub fn run(args: &[String]) -> Out {
    let mut method = None;
    let mut accept = false;
    let mut pos = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--metodo" {
            match it.next() {
                Some(v) => method = Some(v.clone()),
                None => {
                    return (
                        String::new(),
                        "error: --metodo needs one of worktree-pr|worktree-merge|direto\n".into(),
                        1,
                    )
                }
            }
        } else if a == "--lints" {
            accept = true;
        } else if a.starts_with('-') {
            return (String::new(), format!("error: unknown argument: {a}\n"), 1);
        } else {
            pos.push(a.clone());
        }
    }
    let command = match pos.first() {
        Some(repo) => format!("kf init {} --lints", shell_word(repo)),
        None => "kf init --lints".to_string(),
    };
    let dest = target(pos.first());
    let result = install(&dest, method.as_deref())
        .and_then(|out| Ok(out + &lints::run(&dest, accept, &command, write_gate)?));
    match result {
        Ok(o) => (o, String::new(), 0),
        Err(e) => (String::new(), format!("error: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[cfg(unix)]
    #[test]
    fn install_fails_when_the_config_cannot_be_written() {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(
            "/nonexistent-kf-dir/config.json",
            d.path().join("kaizen.config.json"),
        )
        .unwrap();
        let err = install(d.path(), Some("direto")).unwrap_err();
        assert!(err.contains("kaizen.config.json"), "{err}");
    }

    #[test]
    fn creates_folders_and_keeps_existing_files() {
        let d = tempfile::tempdir().unwrap();
        let f = d
            .path()
            .join("knowledge/projects/kaizen/_default/sp/TODO/a.md");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, "keep").unwrap();
        let (_, _, rc) = run(&s(&[d.path().to_str().unwrap()]));
        assert_eq!(rc, 0);
        assert_eq!(fs::read_to_string(&f).unwrap(), "keep");
        for k in ["sp", "dr", "dp"] {
            for st in ["TODO", "Doing", "Done"] {
                assert!(d
                    .path()
                    .join("knowledge/projects/kaizen/_default")
                    .join(k)
                    .join(st)
                    .is_dir());
            }
        }
    }

    #[test]
    fn path_that_is_a_file_fails() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("file.txt");
        fs::write(&f, "x").unwrap();
        let (_, err, rc) = run(&s(&[f.to_str().unwrap()]));
        assert_eq!(rc, 1);
        assert!(err.contains("not a directory"));
        assert_eq!(fs::read_to_string(&f).unwrap(), "x");
    }

    #[test]
    fn respects_sp_root_and_docs_root_and_rejects_escapes() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("kaizen.config.json"),
            r#"{"spRoot":"../out","docsRoot":"docs/x"}"#,
        )
        .unwrap();
        run(&s(&[d.path().to_str().unwrap()]));
        assert!(d
            .path()
            .join("knowledge/projects/kaizen/_default/sp/TODO")
            .is_dir());
        assert!(d.path().join("docs/x/_default/dr/Done").is_dir());
    }

    #[test]
    fn detects_test_cmd_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("Cargo.toml"), "[package]\n").unwrap();
        let (out, _, _) = run(&s(&[d.path().to_str().unwrap()]));
        assert!(out.contains("test.cmd detected: cargo test"));
        fs::write(
            d.path().join("kaizen.config.json"),
            r#"{"test":{"cmd":"make t"},"x":1}"#,
        )
        .unwrap();
        let (out, _, _) = run(&s(&[d.path().to_str().unwrap()]));
        assert!(!out.contains("detected"));
        let v: Value =
            serde_json::from_str(&fs::read_to_string(d.path().join("kaizen.config.json")).unwrap())
                .unwrap();
        assert_eq!(v["test"]["cmd"], "make t");
        assert_eq!(v["x"], 1);
    }

    #[test]
    fn no_manifest_writes_no_config() {
        let d = tempfile::tempdir().unwrap();
        run(&s(&[d.path().to_str().unwrap()]));
        assert!(!d.path().join("kaizen.config.json").exists());
    }

    #[test]
    fn npm_placeholder_script_is_ignored() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("package.json"),
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )
        .unwrap();
        assert_eq!(detect_test_cmd(d.path()), None);
        fs::write(
            d.path().join("package.json"),
            r#"{"scripts":{"test":"jest"}}"#,
        )
        .unwrap();
        assert_eq!(detect_test_cmd(d.path()), Some("npm test"));
    }

    #[test]
    fn method_is_written_once_and_validated() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().to_str().unwrap();
        let (_, err, rc) = run(&s(&[p, "--metodo", "bad"]));
        assert_eq!(rc, 1);
        assert!(err.contains("unknown method"));
        let (out, _, rc) = run(&s(&[p, "--metodo", "direto"]));
        assert_eq!(rc, 0);
        assert!(out.contains("desenvolvimento.metodo: direto"));
        let (out, _, _) = run(&s(&[p, "--metodo", "worktree-pr"]));
        assert!(out.contains("kept"));
        let v: Value =
            serde_json::from_str(&fs::read_to_string(d.path().join("kaizen.config.json")).unwrap())
                .unwrap();
        assert_eq!(v["desenvolvimento"]["metodo"], "direto");
        let (_, err, rc) = run(&s(&["--metodo"]));
        assert_eq!(rc, 1);
        assert!(err.contains("--metodo"));
    }

    #[test]
    fn unreadable_config_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("kaizen.config.json"), "{broken").unwrap();
        fs::write(d.path().join("Cargo.toml"), "x").unwrap();
        run(&s(&[d.path().to_str().unwrap(), "--metodo", "direto"]));
        assert_eq!(
            fs::read_to_string(d.path().join("kaizen.config.json")).unwrap(),
            "{broken"
        );
    }
}
