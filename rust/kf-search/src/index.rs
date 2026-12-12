use crate::chunk::chunks;
use crate::embed::Embed;
use crate::lexical::Doc;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;

const EMBED_GROUP: usize = 64;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncStats {
    pub embedded: usize,
    pub reused: usize,
    pub removed: usize,
    pub chunks: usize,
}

pub struct Index {
    conn: Connection,
}

fn sql(e: rusqlite::Error) -> String {
    format!("index: {e}")
}

pub fn digest(text: &str, max_chunks: usize) -> String {
    let mut hasher = Sha256::new();
    hasher.update(max_chunks.to_le_bytes());
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn encode(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn decode(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub docs: usize,
    pub pending: usize,
    pub removed: usize,
}

pub fn status(path: &Path, docs: &[Doc], max_chunks: usize) -> Result<Option<Status>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(sql)?;
    let known: std::collections::HashMap<String, String> = {
        let mut stmt = conn.prepare("SELECT path, hash FROM docs").map_err(sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)?
    };
    let live: HashSet<&str> = docs.iter().map(|d| d.path.as_str()).collect();
    let removed = known.keys().filter(|p| !live.contains(p.as_str())).count();
    let pending = docs
        .iter()
        .filter(|d| {
            known.get(&d.path).map(String::as_str) != Some(digest(&d.text, max_chunks).as_str())
        })
        .count();
    Ok(Some(Status {
        docs: docs.len(),
        pending,
        removed,
    }))
}

impl Index {
    pub fn open(path: &Path, model_id: &str) -> Result<Index, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("index: {}: {e}", parent.display()))?;
        }
        let conn = Connection::open(path).map_err(sql)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS docs (path TEXT PRIMARY KEY, hash TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS chunks (
                 path TEXT NOT NULL,
                 idx INTEGER NOT NULL,
                 vec BLOB NOT NULL,
                 PRIMARY KEY (path, idx)
             );",
        )
        .map_err(sql)?;
        let stored: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'model'", [], |r| {
                r.get(0)
            })
            .ok();
        if stored.as_deref() != Some(model_id) {
            conn.execute_batch("DELETE FROM chunks; DELETE FROM docs;")
                .map_err(sql)?;
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('model', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![model_id],
            )
            .map_err(sql)?;
        }
        Ok(Index { conn })
    }

    pub fn sync(
        &mut self,
        docs: &[Doc],
        max_chunks: usize,
        embedder: &mut dyn Embed,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<SyncStats, String> {
        let mut stats = SyncStats::default();
        let known: Vec<(String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT path, hash FROM docs")
                .map_err(sql)?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(sql)?;
            rows.collect::<Result<_, _>>().map_err(sql)?
        };
        let live: HashSet<&str> = docs.iter().map(|d| d.path.as_str()).collect();
        for (path, _) in &known {
            if !live.contains(path.as_str()) {
                self.delete(path)?;
                stats.removed += 1;
            }
        }
        let hashes: std::collections::HashMap<&str, &str> = known
            .iter()
            .map(|(p, h)| (p.as_str(), h.as_str()))
            .collect();
        let mut pending: Vec<(&Doc, String)> = Vec::new();
        for doc in docs {
            let hash = digest(&doc.text, max_chunks);
            if hashes.get(doc.path.as_str()) == Some(&hash.as_str()) {
                stats.reused += 1;
            } else {
                pending.push((doc, hash));
            }
        }
        let total = pending.len();
        let mut done = 0;
        for group in pending.chunks(EMBED_GROUP) {
            let mut texts: Vec<String> = Vec::new();
            let mut owners: Vec<usize> = Vec::new();
            for (i, (doc, _)) in group.iter().enumerate() {
                for piece in chunks(&doc.path, &doc.text, max_chunks) {
                    texts.push(piece);
                    owners.push(i);
                }
            }
            let vectors = embedder.embed(&texts)?;
            if vectors.len() != texts.len() {
                return Err(format!(
                    "index: embedder returned {} vectors for {} chunks",
                    vectors.len(),
                    texts.len()
                ));
            }
            let tx = self.conn.transaction().map_err(sql)?;
            for (i, (doc, hash)) in group.iter().enumerate() {
                tx.execute("DELETE FROM chunks WHERE path = ?1", params![doc.path])
                    .map_err(sql)?;
                let mut idx = 0i64;
                for (vector, owner) in vectors.iter().zip(owners.iter()) {
                    if *owner == i {
                        tx.execute(
                            "INSERT INTO chunks (path, idx, vec) VALUES (?1, ?2, ?3)",
                            params![doc.path, idx, encode(vector)],
                        )
                        .map_err(sql)?;
                        idx += 1;
                        stats.chunks += 1;
                    }
                }
                tx.execute(
                    "INSERT INTO docs (path, hash) VALUES (?1, ?2)
                     ON CONFLICT(path) DO UPDATE SET hash = excluded.hash",
                    params![doc.path, hash],
                )
                .map_err(sql)?;
                stats.embedded += 1;
            }
            tx.commit().map_err(sql)?;
            done += group.len();
            progress(done, total);
        }
        Ok(stats)
    }

    fn delete(&self, path: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM chunks WHERE path = ?1", params![path])
            .map_err(sql)?;
        self.conn
            .execute("DELETE FROM docs WHERE path = ?1", params![path])
            .map_err(sql)?;
        Ok(())
    }

    pub fn vectors(&self) -> Result<Vec<(String, Vec<f32>)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, vec FROM chunks ORDER BY path, idx")
            .map_err(sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })
            .map_err(sql)?;
        let mut out = Vec::new();
        for row in rows {
            let (path, bytes) = row.map_err(sql)?;
            out.push((path, decode(&bytes)));
        }
        Ok(out)
    }

    pub fn stamp(&self) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = 'stamp'", [], |r| {
                r.get(0)
            })
            .ok()
    }

    pub fn set_stamp(&self, stamp: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO meta (key, value) VALUES ('stamp', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![stamp],
            )
            .map_err(sql)?;
        Ok(())
    }

    pub fn clear_stamp(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM meta WHERE key = 'stamp'", [])
            .map_err(sql)?;
        Ok(())
    }

    pub fn doc_count(&self) -> Result<usize, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM docs", [], |r| r.get::<_, i64>(0))
            .map(|n| n as usize)
            .map_err(sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::normalize;

    struct Fake {
        calls: usize,
    }

    impl Embed for Fake {
        fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
            self.calls += texts.len();
            Ok(texts
                .iter()
                .map(|t| normalize(vec![t.len() as f32, 1.0, 0.0]))
                .collect())
        }
        fn id(&self) -> String {
            "fake".to_string()
        }
    }

    fn no_progress() -> impl FnMut(usize, usize) {
        |_, _| {}
    }

    #[test]
    fn roundtrip_encoding() {
        let v = vec![0.5f32, -1.25, 3.0];
        assert_eq!(decode(&encode(&v)), v);
    }

    #[test]
    fn second_sync_reuses_unchanged_docs() {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("i.sqlite"), "fake").unwrap();
        let docs = vec![
            Doc::new("a.md", "alpha text"),
            Doc::new("b.md", "beta text"),
        ];
        let mut fake = Fake { calls: 0 };
        let first = index.sync(&docs, 3, &mut fake, &mut no_progress()).unwrap();
        assert_eq!((first.embedded, first.reused), (2, 0));
        let calls = fake.calls;
        let second = index.sync(&docs, 3, &mut fake, &mut no_progress()).unwrap();
        assert_eq!((second.embedded, second.reused), (0, 2));
        assert_eq!(fake.calls, calls);
    }

    #[test]
    fn changed_and_removed_docs_are_handled() {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("i.sqlite"), "fake").unwrap();
        let mut fake = Fake { calls: 0 };
        let v1 = vec![Doc::new("a.md", "one"), Doc::new("b.md", "two")];
        index.sync(&v1, 3, &mut fake, &mut no_progress()).unwrap();
        let v2 = vec![Doc::new("a.md", "one changed")];
        let stats = index.sync(&v2, 3, &mut fake, &mut no_progress()).unwrap();
        assert_eq!((stats.embedded, stats.removed), (1, 1));
        assert_eq!(index.doc_count().unwrap(), 1);
        assert!(index.vectors().unwrap().iter().all(|(p, _)| p == "a.md"));
    }

    #[test]
    fn model_change_rebuilds_everything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let docs = vec![Doc::new("a.md", "one")];
        let mut fake = Fake { calls: 0 };
        Index::open(&path, "m1")
            .unwrap()
            .sync(&docs, 3, &mut fake, &mut no_progress())
            .unwrap();
        let mut index = Index::open(&path, "m2").unwrap();
        assert_eq!(index.doc_count().unwrap(), 0);
        let stats = index.sync(&docs, 3, &mut fake, &mut no_progress()).unwrap();
        assert_eq!(stats.embedded, 1);
    }

    #[test]
    fn status_is_none_without_an_index_file() {
        let dir = tempfile::tempdir().unwrap();
        let docs = vec![Doc::new("a.md", "one")];
        let path = dir.path().join("missing.sqlite");
        assert_eq!(status(&path, &docs, 3).unwrap(), None);
        assert!(!path.exists());
    }

    #[test]
    fn status_counts_pending_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let mut fake = Fake { calls: 0 };
        let v1 = vec![Doc::new("a.md", "one"), Doc::new("b.md", "two")];
        Index::open(&path, "fake")
            .unwrap()
            .sync(&v1, 3, &mut fake, &mut no_progress())
            .unwrap();
        assert_eq!(
            status(&path, &v1, 3).unwrap(),
            Some(Status {
                docs: 2,
                pending: 0,
                removed: 0
            })
        );
        let v2 = vec![Doc::new("a.md", "one changed"), Doc::new("c.md", "new")];
        assert_eq!(
            status(&path, &v2, 3).unwrap(),
            Some(Status {
                docs: 2,
                pending: 2,
                removed: 1
            })
        );
    }

    #[test]
    fn mismatched_embedder_output_is_an_error() {
        struct Bad;
        impl Embed for Bad {
            fn embed(&mut self, _: &[String]) -> Result<Vec<Vec<f32>>, String> {
                Ok(Vec::new())
            }
            fn id(&self) -> String {
                "bad".to_string()
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("i.sqlite"), "bad").unwrap();
        let docs = vec![Doc::new("a.md", "one")];
        assert!(index.sync(&docs, 3, &mut Bad, &mut no_progress()).is_err());
    }
}
