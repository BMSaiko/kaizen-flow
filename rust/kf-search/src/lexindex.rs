use crate::corpus::{list_files, FileEntry};
use crate::lexical::fold;
use std::collections::HashMap;
use std::path::Path;

const MAGIC: &[u8; 8] = b"KFLEX002";
const ABSENT: u32 = u32::MAX;
const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

struct Entry {
    rel: String,
    size: u64,
    mtime_ns: u64,
    words: u32,
}

pub struct LexIndex {
    entries: Vec<Entry>,
    data: Vec<u8>,
    token_offsets: usize,
    token_blob: usize,
    post_offsets: usize,
    postings: usize,
    ntokens: usize,
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}

fn tokens_of(folded: &str) -> HashMap<&str, u32> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for token in folded.split(|c: char| !c.is_alphanumeric()) {
        if !token.is_empty() {
            *counts.entry(token).or_insert(0) += 1;
        }
    }
    counts
}

pub fn build(files: &[FileEntry]) -> Vec<u8> {
    let mut entries: Vec<Entry> = Vec::with_capacity(files.len());
    let mut postings: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
    for (id, file) in files.iter().enumerate() {
        let words = match std::fs::read_to_string(&file.abs) {
            Ok(text) => {
                let folded = fold(&text);
                let words = folded.split_whitespace().count() as u32;
                for (token, tf) in tokens_of(&folded) {
                    postings
                        .entry(token.to_string())
                        .or_default()
                        .push((id as u32, tf));
                }
                words
            }
            Err(_) => ABSENT,
        };
        entries.push(Entry {
            rel: file.rel.clone(),
            size: file.size,
            mtime_ns: file.mtime_ns,
            words,
        });
    }
    let mut tokens: Vec<(String, Vec<(u32, u32)>)> = postings.into_iter().collect();
    tokens.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_u32(&mut out, entries.len() as u32);
    put_u32(&mut out, tokens.len() as u32);
    for e in &entries {
        put_u32(&mut out, e.rel.len() as u32);
        out.extend_from_slice(e.rel.as_bytes());
        put_u64(&mut out, e.size);
        put_u64(&mut out, e.mtime_ns);
        put_u32(&mut out, e.words);
    }
    let mut offset = 0u32;
    put_u32(&mut out, offset);
    for (t, _) in &tokens {
        offset += t.len() as u32 + 1;
        put_u32(&mut out, offset);
    }
    put_u32(&mut out, offset);
    for (t, _) in &tokens {
        out.extend_from_slice(t.as_bytes());
        out.push(0);
    }
    let mut start = 0u32;
    put_u32(&mut out, start);
    for (_, p) in &tokens {
        start += p.len() as u32;
        put_u32(&mut out, start);
    }
    put_u32(&mut out, start);
    for (_, p) in &tokens {
        for (doc, tf) in p {
            put_u32(&mut out, *doc);
            put_u32(&mut out, *tf);
        }
    }
    out
}

impl LexIndex {
    pub fn parse(data: Vec<u8>) -> Option<LexIndex> {
        let mut cur = Cursor {
            data: &data,
            pos: 0,
        };
        if cur.take(8)? != MAGIC {
            return None;
        }
        let ndocs = cur.u32()? as usize;
        let ntokens = cur.u32()? as usize;
        let mut entries = Vec::with_capacity(ndocs);
        for _ in 0..ndocs {
            let len = cur.u32()? as usize;
            let rel = std::str::from_utf8(cur.take(len)?).ok()?.to_string();
            let size = cur.u64()?;
            let mtime_ns = cur.u64()?;
            let words = cur.u32()?;
            entries.push(Entry {
                rel,
                size,
                mtime_ns,
                words,
            });
        }
        let token_offsets = cur.pos;
        cur.take((ntokens + 1) * 4)?;
        let blob_len = cur.u32()? as usize;
        let token_blob = cur.pos;
        cur.take(blob_len)?;
        let post_offsets = cur.pos;
        cur.take((ntokens + 1) * 4)?;
        let npost = cur.u32()? as usize;
        let postings = cur.pos;
        cur.take(npost.checked_mul(8)?)?;
        if cur.pos != data.len() {
            return None;
        }
        let index = LexIndex {
            entries,
            data,
            token_offsets,
            token_blob,
            post_offsets,
            postings,
            ntokens,
        };
        if index.u32_at(index.token_offsets + ntokens * 4) as usize != blob_len {
            return None;
        }
        Some(index)
    }

    fn u32_at(&self, pos: usize) -> u32 {
        u32::from_le_bytes([
            self.data[pos],
            self.data[pos + 1],
            self.data[pos + 2],
            self.data[pos + 3],
        ])
    }

    fn blob(&self) -> &str {
        let end = self.u32_at(self.token_offsets + self.ntokens * 4) as usize;
        std::str::from_utf8(&self.data[self.token_blob..self.token_blob + end]).unwrap_or("")
    }

    fn token_at(&self, i: usize) -> usize {
        self.u32_at(self.token_offsets + i * 4) as usize
    }

    fn term_hits(&self, blob: &str, term: &str) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut token = 0usize;
        for (pos, _) in blob.match_indices(term) {
            while self.token_at(token + 1) <= pos {
                token += 1;
            }
            match out.last_mut() {
                Some(last) if last.0 == token => last.1 += 1,
                _ => out.push((token, 1)),
            }
        }
        out
    }

    fn postings_of(&self, i: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
        let a = self.u32_at(self.post_offsets + i * 4) as usize;
        let b = self.u32_at(self.post_offsets + (i + 1) * 4) as usize;
        (a..b).map(move |p| {
            let base = self.postings + p * 8;
            (self.u32_at(base) as usize, self.u32_at(base + 4))
        })
    }

    pub fn matches(&self, files: &[FileEntry]) -> bool {
        self.entries.len() == files.len()
            && self
                .entries
                .iter()
                .zip(files)
                .all(|(e, f)| e.rel == f.rel && e.size == f.size && e.mtime_ns == f.mtime_ns)
    }

    #[cfg(test)]
    pub fn doc_count(&self) -> usize {
        self.entries.iter().filter(|e| e.words != ABSENT).count()
    }

    pub fn rank_bm25(&self, terms: &[String], k: usize) -> Vec<String> {
        let live: Vec<usize> = (0..self.entries.len())
            .filter(|&d| self.entries[d].words != ABSENT)
            .collect();
        if terms.is_empty() || live.is_empty() {
            return Vec::new();
        }
        let n = live.len() as f64;
        let avg_len = live
            .iter()
            .map(|&d| self.entries[d].words as usize)
            .sum::<usize>() as f64
            / n;
        let mut counts: HashMap<usize, Vec<usize>> = HashMap::new();
        let blob = self.blob();
        for (ti, term) in terms.iter().enumerate() {
            for (i, in_token) in self.term_hits(blob, term) {
                for (doc, tf) in self.postings_of(i) {
                    counts.entry(doc).or_insert_with(|| vec![0; terms.len()])[ti] +=
                        in_token * tf as usize;
                }
            }
        }
        let idf: Vec<f64> = (0..terms.len())
            .map(|i| {
                let df = counts.values().filter(|c| c[i] > 0).count() as f64;
                ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
            })
            .collect();
        let mut scored: Vec<(f64, &str)> = counts
            .iter()
            .map(|(&doc, c)| {
                let entry = &self.entries[doc];
                let norm = 1.0 - BM25_B + BM25_B * (entry.words as f64 / avg_len.max(1.0));
                let mut score = 0.0;
                for (i, &tf) in c.iter().enumerate() {
                    if tf > 0 {
                        let tf = tf as f64;
                        score += idf[i] * tf * (BM25_K1 + 1.0) / (tf + BM25_K1 * norm);
                    }
                }
                (score, entry.rel.as_str())
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(b.1))
        });
        scored.truncate(k);
        scored.into_iter().map(|(_, p)| p.to_string()).collect()
    }
}

pub fn load_or_build(root: &Path, cache: &Path) -> Result<LexIndex, String> {
    let cache_path = cache.to_path_buf();
    let reader = std::thread::spawn(move || std::fs::read(cache_path));
    let files = list_files(root);
    let cached = reader
        .join()
        .unwrap_or_else(|_| Err(std::io::ErrorKind::Other.into()));
    if let Ok(bytes) = cached {
        if let Some(index) = LexIndex::parse(bytes) {
            if index.matches(&files) {
                return Ok(index);
            }
        }
    }
    let bytes = build(&files);
    if let Some(parent) = cache.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("lexical index: {}: {e}", parent.display()))?;
    }
    let tmp = cache.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("lexical index: {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, cache).map_err(|e| format!("lexical index: {}: {e}", cache.display()))?;
    LexIndex::parse(bytes).ok_or_else(|| "lexical index: corrupt after build".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexical::{rank_bm25, stems, Doc};

    fn corpus(dir: &Path) {
        std::fs::write(
            dir.join("a.md"),
            "Merge conflict resolution: resolving conflicts in merges",
        )
        .unwrap();
        std::fs::write(dir.join("b.md"), "cooking pasta recipe with tomato").unwrap();
        std::fs::write(
            dir.join("c.md"),
            "merge merge merge strategy for conflict-free branches",
        )
        .unwrap();
        std::fs::write(dir.join("d.md"), "Conflição de merges e ação").unwrap();
    }

    #[test]
    fn matches_reference_bm25_exactly() {
        let dir = tempfile::tempdir().unwrap();
        corpus(dir.path());
        let files = list_files(dir.path());
        let docs: Vec<Doc> = files
            .iter()
            .map(|f| Doc::new(&f.rel, &std::fs::read_to_string(&f.abs).unwrap()))
            .collect();
        let index = LexIndex::parse(build(&files)).unwrap();
        for query in [
            "merge conflict",
            "conflicao acao",
            "pasta tomato merge",
            "zzzz",
        ] {
            let terms = stems(query);
            let expected: Vec<String> = rank_bm25(&terms, &docs, 50)
                .into_iter()
                .map(|h| h.path)
                .collect();
            assert_eq!(index.rank_bm25(&terms, 50), expected, "{query}");
        }
    }

    #[test]
    fn empty_terms_and_empty_corpus_rank_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let index = LexIndex::parse(build(&list_files(dir.path()))).unwrap();
        assert!(index.rank_bm25(&["abc".to_string()], 5).is_empty());
        corpus(dir.path());
        let index = LexIndex::parse(build(&list_files(dir.path()))).unwrap();
        assert!(index.rank_bm25(&[], 5).is_empty());
    }

    #[test]
    fn rebuilds_when_a_file_changes_and_reuses_otherwise() {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        corpus(dir.path());
        let path = cache.path().join("lex.bin");
        let first = load_or_build(dir.path(), &path).unwrap();
        assert_eq!(first.doc_count(), 4);
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        let again = load_or_build(dir.path(), &path).unwrap();
        assert_eq!(again.doc_count(), 4);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);
        std::fs::write(dir.path().join("e.md"), "brand new note about zucchini").unwrap();
        let third = load_or_build(dir.path(), &path).unwrap();
        assert_eq!(third.doc_count(), 5);
        assert_eq!(third.rank_bm25(&["zucchini".to_string()], 5)[0], "e.md");
    }

    #[test]
    fn corrupt_cache_is_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        corpus(dir.path());
        let path = cache.path().join("lex.bin");
        std::fs::write(&path, b"garbage").unwrap();
        assert_eq!(load_or_build(dir.path(), &path).unwrap().doc_count(), 4);
    }

    #[test]
    fn truncated_data_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        corpus(dir.path());
        let mut bytes = build(&list_files(dir.path()));
        bytes.truncate(bytes.len() - 3);
        assert!(LexIndex::parse(bytes).is_none());
    }

    #[test]
    fn unreadable_file_is_left_out_of_the_corpus() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "alpha beta").unwrap();
        std::fs::write(dir.path().join("bad.md"), [0xff, 0xfe, 0xfd]).unwrap();
        let index = LexIndex::parse(build(&list_files(dir.path()))).unwrap();
        assert_eq!(index.doc_count(), 1);
    }
}
