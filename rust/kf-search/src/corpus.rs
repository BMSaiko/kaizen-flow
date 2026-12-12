use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const SKIP_DIRS: &[&str] = &["node_modules", "target"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub rel: String,
    pub abs: PathBuf,
    pub size: u64,
    pub mtime_ns: u64,
}

const PARALLEL_DEPTH: usize = 2;

pub fn list_files(root: &Path) -> Vec<FileEntry> {
    walk(root, root, PARALLEL_DEPTH)
}

fn walk(dir: &Path, root: &Path, parallel: usize) -> Vec<FileEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut slots: Vec<Slot> = Vec::new();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || SKIP_DIRS.contains(&name) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            slots.push(Slot::Dir(path));
        } else if meta.is_file() && path.extension().is_some_and(|e| e == "md") {
            slots.push(Slot::File(entry(&path, root, &meta)));
        }
    }
    if parallel == 0 {
        let mut out = Vec::new();
        for slot in slots {
            match slot {
                Slot::File(f) => out.push(f),
                Slot::Dir(d) => out.extend(walk(&d, root, 0)),
            }
        }
        return out;
    }
    std::thread::scope(|scope| {
        let handles: Vec<Joined> = slots
            .into_iter()
            .map(|slot| match slot {
                Slot::File(f) => Joined::File(f),
                Slot::Dir(d) => Joined::Dir(scope.spawn(move || walk(&d, root, parallel - 1))),
            })
            .collect();
        let mut out = Vec::new();
        for handle in handles {
            match handle {
                Joined::File(f) => out.push(f),
                Joined::Dir(h) => out.extend(h.join().unwrap_or_default()),
            }
        }
        out
    })
}

enum Slot {
    File(FileEntry),
    Dir(PathBuf),
}

enum Joined<'a> {
    File(FileEntry),
    Dir(std::thread::ScopedJoinHandle<'a, Vec<FileEntry>>),
}

fn entry(path: &Path, root: &Path, meta: &fs::Metadata) -> FileEntry {
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    FileEntry {
        rel,
        abs: path.to_path_buf(),
        size: meta.len(),
        mtime_ns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_markdown_in_sorted_order_and_skips_hidden_and_vendor_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("b.md"), "b").unwrap();
        fs::write(root.join("a.md"), "a").unwrap();
        fs::write(root.join("c.txt"), "c").unwrap();
        fs::write(root.join("sub/d.md"), "dd").unwrap();
        fs::write(root.join(".git/x.md"), "x").unwrap();
        fs::write(root.join("node_modules/y.md"), "y").unwrap();
        let rels: Vec<String> = list_files(root).into_iter().map(|f| f.rel).collect();
        assert_eq!(rels, vec!["a.md", "b.md", "sub/d.md"]);
    }

    #[test]
    fn records_size_and_mtime() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "hello").unwrap();
        let files = list_files(dir.path());
        assert_eq!(files[0].size, 5);
        assert!(files[0].mtime_ns > 0);
    }

    #[test]
    fn parallel_walk_keeps_global_path_order_across_depths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "a/b/c/d.md",
            "a/b/z.md",
            "a/y.md",
            "a.md",
            "b/x.md",
            "c/d/e/f/g.md",
            "z.md",
        ] {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let rels: Vec<String> = list_files(root).into_iter().map(|f| f.rel).collect();
        let mut sorted = rels.clone();
        sorted.sort();
        assert_eq!(rels.len(), 7);
        assert_eq!(
            rels,
            vec![
                "a/b/c/d.md",
                "a/b/z.md",
                "a/y.md",
                "a.md",
                "b/x.md",
                "c/d/e/f/g.md",
                "z.md"
            ]
        );
        assert_ne!(rels, sorted);
    }
}
