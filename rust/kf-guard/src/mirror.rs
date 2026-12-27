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

fn stale_copies(toplevel: &Path) -> Vec<(PathBuf, PathBuf, Vec<u8>)> {
    let core = toplevel.join("core/skills");
    if !core.is_dir() {
        return Vec::new();
    }
    let cfg = kf_ligados::config(toplevel);
    let mut files = Vec::new();
    collect(&core, &mut files);
    files.sort();
    files
        .into_iter()
        .filter_map(|f| {
            let rel = f.strip_prefix(&core).ok()?.to_path_buf();
            let want = kf_ligados::render(&std::fs::read(&f).ok()?, &cfg);
            let mirror = toplevel.join(".claude/skills").join(&rel);
            (std::fs::read(&mirror).ok().as_ref() != Some(&want)).then_some((rel, mirror, want))
        })
        .collect()
}

pub fn skills_mirror_diff(toplevel: &Path) -> Vec<String> {
    stale_copies(toplevel)
        .into_iter()
        .map(|(rel, mirror, _)| {
            if mirror.exists() {
                format!(".claude/skills/{}", rel.display())
            } else {
                format!("core/skills/{} (sem espelho)", rel.display())
            }
        })
        .collect()
}

pub fn skills_mirror_apply(toplevel: &Path) -> std::io::Result<Vec<String>> {
    let mut written = Vec::new();
    for (rel, mirror, want) in stale_copies(toplevel) {
        if let Some(parent) = mirror.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&mirror, want)?;
        written.push(format!(".claude/skills/{}", rel.display()));
    }
    Ok(written)
}
