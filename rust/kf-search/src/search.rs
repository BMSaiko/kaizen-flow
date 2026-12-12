use crate::bench::{load_docs, parse_args, Options};
use crate::embed::{cache_root, Bge, Embed};
use crate::index::Index;
use crate::lexical::{rank_bm25, stems, Doc};
use crate::semantic::{fuse, rank_semantic};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const FUSION_DEPTH: usize = 50;

pub(crate) fn index_path(root: &Path) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(root.to_string_lossy().as_bytes());
    let id: String = hasher
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    cache_root().join(format!("index-{id}.sqlite"))
}

pub(crate) fn sync_vectors(
    root: &Path,
    docs: &[Doc],
    chunks: usize,
    embedder: &mut dyn Embed,
) -> Result<Vec<(String, Vec<f32>)>, String> {
    let mut index = Index::open(&index_path(root), &format!("{}:c{chunks}", embedder.id()))?;
    let mut last = 0usize;
    let stats = index.sync(docs, chunks, embedder, &mut |done, total| {
        if done == total || done >= last + 256 {
            last = done;
            eprintln!("kf search: embedded {done}/{total}");
        }
    })?;
    eprintln!(
        "kf search: index ready · embedded {} · reused {} · removed {} · chunks written {}",
        stats.embedded, stats.reused, stats.removed, stats.chunks
    );
    index.vectors()
}

fn resolve(opts: &Options) -> Result<PathBuf, String> {
    let root = match &opts.root {
        Some(r) => r.clone(),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    if !root.is_dir() {
        return Err(format!("root {} is not a directory", root.display()));
    }
    Ok(std::fs::canonicalize(&root).unwrap_or(root))
}

pub(crate) fn run_index(args: &[String]) -> (String, String, i32) {
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let root = match resolve(&opts) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let docs = load_docs(&root, Path::new(""));
    let mut embedder = match Bge::load() {
        Ok(e) => e,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
    };
    match sync_vectors(&root, &docs, opts.chunks, &mut embedder) {
        Ok(v) => (
            format!("docs {} · chunks {}\n", docs.len(), v.len()),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), format!("kf search: {e}\n"), 1),
    }
}

fn split_query(args: &[String]) -> (Vec<String>, Vec<String>, bool) {
    let mut words = Vec::new();
    let mut rest = Vec::new();
    let mut lexical = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--lexical" => lexical = true,
            "--root" | "--k" | "--chunks" => {
                rest.push(args[i].clone());
                if let Some(v) = args.get(i + 1) {
                    rest.push(v.clone());
                }
                i += 1;
            }
            _ => words.push(args[i].clone()),
        }
        i += 1;
    }
    (words, rest, lexical)
}

pub(crate) fn run_query(args: &[String]) -> (String, String, i32) {
    let (words, rest, lexical) = split_query(args);
    let query = words.join(" ");
    if query.trim().is_empty() {
        return (
            String::new(),
            "kf search: query text is required\n".to_string(),
            2,
        );
    }
    let opts = match parse_args(&rest) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let root = match resolve(&opts) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let docs = load_docs(&root, Path::new(""));
    let terms = stems(&query);
    let lex: Vec<String> = rank_bm25(&terms, &docs, FUSION_DEPTH)
        .into_iter()
        .map(|h| h.path)
        .collect();
    let paths = if lexical {
        lex.into_iter().take(opts.k).collect()
    } else {
        let mut embedder = match Bge::load() {
            Ok(e) => e,
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
        };
        let vectors = match sync_vectors(&root, &docs, opts.chunks, &mut embedder) {
            Ok(v) => v,
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
        };
        let vector = match embedder.embed(std::slice::from_ref(&query)) {
            Ok(mut v) if !v.is_empty() => v.remove(0),
            Ok(_) => return (String::new(), "kf search: empty embedding\n".to_string(), 1),
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
        };
        let sem = rank_semantic(&vector, &vectors, FUSION_DEPTH);
        fuse(&[lex, sem], opts.k)
    };
    let mut out = String::new();
    for (i, p) in paths.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, p));
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_query_separates_flags_from_words() {
        let args: Vec<String> = ["erro", "no", "merge", "--k", "3", "--lexical"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (words, rest, lexical) = split_query(&args);
        assert_eq!(words, vec!["erro", "no", "merge"]);
        assert_eq!(rest, vec!["--k", "3"]);
        assert!(lexical);
    }

    #[test]
    fn empty_query_is_a_usage_error() {
        let (_, err, rc) = run_query(&[]);
        assert_eq!(rc, 2);
        assert!(err.contains("query text"));
    }

    #[test]
    fn lexical_query_needs_no_model() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "merge conflict resolution notes").unwrap();
        std::fs::write(dir.path().join("b.md"), "cooking recipe pasta").unwrap();
        let args: Vec<String> = [
            "merge",
            "conflict",
            "--lexical",
            "--root",
            dir.path().to_str().unwrap(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (out, err, rc) = run_query(&args);
        assert_eq!(rc, 0, "{err}");
        assert!(out.starts_with("1. a.md"));
    }

    #[test]
    fn index_path_depends_on_root() {
        assert_ne!(index_path(Path::new("/a")), index_path(Path::new("/b")));
    }
}
