use std::path::{Path, PathBuf};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else {
            out.push(p);
        }
    }
}

pub fn skills_mirror_hook(event: &[u8], cwd: &Path) -> (String, u8) {
    let edited = serde_json::from_slice::<serde_json::Value>(event)
        .ok()
        .and_then(|v| v["tool_input"]["file_path"].as_str().map(PathBuf::from));
    let start = edited.unwrap_or_else(|| cwd.to_path_buf());
    let Some(root) = start.ancestors().find(|d| d.join("core/skills").is_dir()) else {
        return (String::new(), 0);
    };
    let bad = skills_mirror_diff(root);
    if bad.is_empty() {
        return (String::new(), 0);
    }
    let msg = format!(
        "skills-mirror: core/skills -> .claude/skills diverge: {} (repeat the change in the mirror)\n",
        bad.join(", ")
    );
    (msg, 2)
}

pub fn skills_mirror_diff(toplevel: &Path) -> Vec<String> {
    let core = toplevel.join("core/skills");
    if !core.is_dir() {
        return Vec::new();
    }
    let cfg = kf_ligados::config(toplevel);
    let mut files = Vec::new();
    collect(&core, &mut files);
    files.sort();
    let mut bad = Vec::new();
    for f in files {
        let Ok(rel) = f.strip_prefix(&core) else {
            continue;
        };
        let Ok(src) = std::fs::read(&f) else {
            continue;
        };
        let want = kf_ligados::render(&src, &cfg);
        let mirror = toplevel.join(".claude/skills").join(rel);
        match std::fs::read(&mirror) {
            Ok(have) if have == want => {}
            Ok(_) => bad.push(format!(".claude/skills/{}", rel.display())),
            Err(_) => bad.push(format!("core/skills/{} (sem espelho)", rel.display())),
        }
    }
    bad
}
