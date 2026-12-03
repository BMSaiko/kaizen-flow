use std::collections::HashSet;
use std::path::Path;

fn slugs_with_state(root: &Path) -> Vec<String> {
    let dir = root.join(".kaizen").join("estado");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut slugs: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| n.ends_with(".json") && !n.ends_with(".lock.json"))
        .map(|n| n[..n.len() - ".json".len()].to_string())
        .collect();
    slugs.sort();
    slugs
}

fn collect_done(dir: &Path, in_done: bool, out: &mut HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            collect_done(
                &path,
                name == "Done" && dir.file_name().is_some_and(|p| p == "sp"),
                out,
            );
        } else if in_done && name.ends_with(".md") {
            out.insert(name[..name.len() - ".md".len()].to_string());
        }
    }
}

pub fn slugs_in_done(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    collect_done(&root.join("knowledge").join("projects"), false, &mut out);
    out
}

pub fn candidates(root: &Path) -> Vec<String> {
    let alive: Vec<String> = slugs_with_state(root)
        .into_iter()
        .filter(|s| kf_disco::dono(root, s, None)["estado"] != "vivo")
        .collect();
    if alive.is_empty() {
        return Vec::new();
    }
    let done = slugs_in_done(root);
    alive.into_iter().filter(|s| !done.contains(s)).collect()
}
