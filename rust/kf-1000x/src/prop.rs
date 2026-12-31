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
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

pub(crate) fn is_property_test(source: &str, name: &str) -> bool {
    source.contains("proptest!") && source.contains(&format!("fn {name}("))
}

fn git_in_root(root: &str, args: &[&str]) -> Result<String, String> {
    let out = kf_git::command()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

pub(crate) fn is_fix_subject(subject: &str) -> bool {
    let head = subject.split(':').next().unwrap_or("");
    let head = head.split('(').next().unwrap_or("").trim_end_matches('!');
    head == "fix"
}

fn guard(args: &[String]) -> (String, String, i32) {
    let root = flag(args, "--root").unwrap_or_else(|| ".".to_string());
    let rev = flag(args, "--rev").unwrap_or_else(|| "HEAD".to_string());
    let subject = match git_in_root(&root, &["log", "-1", "--format=%s", &rev]) {
        Ok(s) => s.trim().to_string(),
        Err(e) => return (String::new(), e, 1),
    };
    if !is_fix_subject(&subject) {
        return (format!("not a fix: {subject}\n"), String::new(), 0);
    }
    let files = match git_in_root(
        &root,
        &["diff-tree", "--no-commit-id", "--name-only", "-r", &rev],
    ) {
        Ok(f) => f,
        Err(e) => return (String::new(), e, 1),
    };
    let touched = files.lines().any(|f| {
        fs::read_to_string(Path::new(&root).join(f))
            .map(|t| t.contains("proptest!"))
            .unwrap_or(false)
    });
    if touched {
        (
            format!("fix has a property test: {subject}\n"),
            String::new(),
            0,
        )
    } else {
        (
            format!("no property test in fix: {subject}\n"),
            String::new(),
            1,
        )
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    if args.first().map(String::as_str) == Some("guard") {
        return guard(&args[1..]);
    }
    if args.first().map(String::as_str) != Some("check") {
        return (
            String::new(),
            "usage: kf 1000x prop <check --registry FILE --root DIR|guard --root DIR --rev REV>\n"
                .to_string(),
            2,
        );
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
            out.push_str(&format!(
                "missing: {} ({}::{})\n",
                entry.bug, entry.file, entry.test
            ));
        }
    }
    out.push_str(&format!("{covered} covered, {missing} missing\n"));
    (out, String::new(), if missing == 0 { 0 } else { 1 })
}
