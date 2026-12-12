use crate::bench::{load_docs, parse_args, Options};
use crate::embed::{cache_root, Bge, Embed};
use crate::index::{status, Index};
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

pub(crate) const STATUS_MISSING_RC: i32 = 3;

pub(crate) fn run_status(args: &[String]) -> (String, String, i32) {
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let root = match resolve(&opts) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let docs = load_docs(&root, Path::new(""));
    match status(&index_path(&root), &docs, opts.chunks) {
        Ok(None) => (
            format!("missing docs={}\n", docs.len()),
            String::new(),
            STATUS_MISSING_RC,
        ),
        Ok(Some(s)) if s.pending == 0 && s.removed == 0 => {
            (format!("fresh docs={}\n", s.docs), String::new(), 0)
        }
        Ok(Some(s)) => (
            format!(
                "stale docs={} pending={} removed={}\n",
                s.docs, s.pending, s.removed
            ),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), format!("kf search: {e}\n"), 1),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Semantic,
    Lexical,
    Off,
}

pub(crate) fn choose_mode(indexed: bool, semantic_only: bool) -> Mode {
    match (indexed, semantic_only) {
        (true, _) => Mode::Semantic,
        (false, false) => Mode::Lexical,
        (false, true) => Mode::Off,
    }
}

pub(crate) fn run_recall(args: &[String]) -> (String, String, i32) {
    let semantic_only = args.iter().any(|a| a == "--semantic-only");
    let rest: Vec<String> = args
        .iter()
        .filter(|a| a.as_str() != "--semantic-only")
        .cloned()
        .collect();
    let (_, flags, _) = split_query(&rest);
    let opts = match parse_args(&flags) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let root = match resolve(&opts) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let indexed = index_path(&root).is_file();
    match choose_mode(indexed, semantic_only) {
        Mode::Off => (
            String::new(),
            "kf search: no index; recall is off\n".to_string(),
            STATUS_MISSING_RC,
        ),
        Mode::Semantic => run_query(&rest),
        Mode::Lexical => {
            let mut lexical = rest;
            lexical.push("--lexical".to_string());
            let (out, err, rc) = run_query(&lexical);
            (
                out,
                format!("kf search: no index; lexical fallback\n{err}"),
                rc,
            )
        }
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
    fn status_reports_missing_without_creating_an_index() {
        let cache = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "alpha").unwrap();
        std::env::set_var("KF_SEARCH_CACHE", cache.path());
        let args = vec![
            "--root".to_string(),
            root.path().to_str().unwrap().to_string(),
        ];
        let (out, _, rc) = run_status(&args);
        assert_eq!(rc, STATUS_MISSING_RC);
        assert!(out.starts_with("missing docs=1"));
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }

    #[test]
    fn choose_mode_covers_index_and_flag() {
        assert_eq!(choose_mode(true, false), Mode::Semantic);
        assert_eq!(choose_mode(true, true), Mode::Semantic);
        assert_eq!(choose_mode(false, false), Mode::Lexical);
        assert_eq!(choose_mode(false, true), Mode::Off);
    }

    #[test]
    fn recall_without_index_falls_back_to_lexical() {
        let cache = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "merge conflict resolution").unwrap();
        std::fs::write(root.path().join("b.md"), "cooking pasta").unwrap();
        std::env::set_var("KF_SEARCH_CACHE", cache.path());
        let args: Vec<String> = ["merge", "conflict", "--root", root.path().to_str().unwrap()]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (out, err, rc) = run_recall(&args);
        assert_eq!(rc, 0, "{err}");
        assert!(out.starts_with("1. a.md"));
        assert!(err.contains("lexical fallback"));
    }

    #[test]
    fn recall_semantic_only_without_index_is_off() {
        let cache = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "merge conflict").unwrap();
        std::env::set_var("KF_SEARCH_CACHE", cache.path());
        let args: Vec<String> = [
            "merge",
            "--semantic-only",
            "--root",
            root.path().to_str().unwrap(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (out, err, rc) = run_recall(&args);
        assert_eq!(rc, STATUS_MISSING_RC);
        assert!(out.is_empty());
        assert!(err.contains("recall is off"));
    }

    #[test]
    fn index_path_depends_on_root() {
        assert_ne!(index_path(Path::new("/a")), index_path(Path::new("/b")));
    }
}
