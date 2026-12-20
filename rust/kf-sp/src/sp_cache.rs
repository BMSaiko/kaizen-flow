use std::cell::RefCell;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::sp_list::{Data, Sp};

thread_local! {
    static CACHE_DIR_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Seam de testes: substitui o directório de cache por um tempdir (thread-local,
/// não partilhado entre threads do mesmo processo).
#[cfg(test)]
pub(crate) fn set_cache_dir_override(p: Option<PathBuf>) {
    CACHE_DIR_OVERRIDE.with(|c| *c.borrow_mut() = p);
}

pub(crate) fn cache_dir_efetivo() -> PathBuf {
    CACHE_DIR_OVERRIDE
        .with(|c| c.borrow().clone())
        .unwrap_or_else(cache_dir_padrao)
}

pub fn cache_dir_padrao() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("kf")
        .join("sp")
}

pub fn cache_file(dir: &Path, path: &Path) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.to_string_lossy().hash(&mut h);
    dir.join(format!("sp-{:016x}.json", h.finish()))
}

/// Hash da listagem de `.md`. DefaultHasher (SipHash) é estável dentro de uma
/// versão do Rust mas não entre versões: após um rebuild com toolchain nova, um
/// miss de cache é esperado e benigno (recalcula e regrava).
pub fn listing_hash(dir: &Path) -> Option<u64> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let rd = fs::read_dir(&d).ok()?;
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() && !ft.is_symlink() {
                stack.push(e.path());
            } else if !ft.is_dir() && e.file_name().to_string_lossy().ends_with(".md") {
                let Ok(m) = e.metadata() else { continue };
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0);
                h.write(e.path().to_string_lossy().as_bytes());
                h.write_u64(mtime);
                h.write_u64(m.len());
                h.write_u8(b';');
            }
        }
    }
    Some(h.finish())
}

pub(crate) fn sp_to_json(sp: &Sp) -> Value {
    let created = match sp.created {
        Some(Data(y, m, d)) => json!([y, m, d]),
        None => Value::Null,
    };
    json!({
        "slug": sp.slug,
        "status": sp.status,
        "priority": sp.priority,
        "created": created,
        "project": sp.project,
        "warning": sp.warning,
        "parent": sp.parent,
        "depends_on": sp.depends_on,
        "kind": sp.kind,
        "path": sp.path.to_string_lossy(),
    })
}

pub(crate) fn sp_from_json(v: &Value) -> Option<Sp> {
    let created = match v.get("created") {
        Some(Value::Array(a)) if a.len() == 3 => {
            let (Some(y), Some(m), Some(d)) = (a[0].as_i64(), a[1].as_i64(), a[2].as_i64()) else {
                return None;
            };
            Some(Data(y as i32, m as u32, d as u32))
        }
        Some(Value::Null) => None,
        _ => return None,
    };
    let campo = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let depends_on = v
        .get("depends_on")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let sp = Sp {
        slug: campo("slug"),
        status: campo("status"),
        priority: campo("priority"),
        created,
        project: campo("project"),
        warning: campo("warning"),
        origin: campo("origin"),
        parent: campo("parent"),
        depends_on,
        kind: campo("kind"),
        path: PathBuf::from(campo("path")),
    };
    (!sp.slug.is_empty()).then_some(sp)
}

pub fn cache_parse(texto: &str) -> Option<(u64, String, Vec<Sp>, String)> {
    let v: Value = serde_json::from_str(texto).ok()?;
    let hash = v.get("hash")?.as_u64()?;
    let path = v
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let avisos = v
        .get("avisos")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut sps = Vec::new();
    for item in v.get("sps")?.as_array()? {
        sps.push(sp_from_json(item)?);
    }
    Some((hash, path, sps, avisos))
}

pub fn write_cache(cache: &Path, path: &Path, hash: u64, avisos: &str, sps: &[Sp]) {
    let payload = json!({
        "hash": hash,
        "path": path.to_string_lossy(),
        "avisos": avisos,
        "sps": sps.iter().map(sp_to_json).collect::<Vec<_>>(),
    });
    if fs::create_dir_all(cache).is_ok() {
        let gitignore = cache.join(".gitignore");
        if !gitignore.exists() {
            let _ = fs::write(&gitignore, "*\n");
        }
        let file = cache_file(cache, path);
        let tmp = file.with_added_extension("tmp");
        if fs::write(&tmp, serde_json::to_string(&payload).unwrap_or_default()).is_ok() {
            let _ = fs::rename(&tmp, &file);
        }
    }
}

const PRUNE_INTERVAL_SECS: u64 = 300;

pub fn prune_orphans_throttled(cache: &Path) {
    let marker = cache.join(".pruned");
    let fresh = fs::metadata(&marker)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() < PRUNE_INTERVAL_SECS);
    if fresh {
        return;
    }
    prune_orphans(cache);
    if cache.is_dir() {
        let _ = fs::write(&marker, "");
    }
}

pub fn prune_orphans(cache: &Path) {
    let Ok(rd) = fs::read_dir(cache) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("sp-") || !name.ends_with(".json") {
            continue;
        }
        let keep = fs::read_to_string(e.path())
            .ok()
            .and_then(|t| cache_parse(&t))
            .map(|(_, path, _, _)| !path.is_empty() && Path::new(&path).exists())
            .unwrap_or(false);
        if !keep {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(slug: &str, status: &str, path: &Path) -> Sp {
        Sp {
            slug: slug.to_string(),
            status: status.to_string(),
            priority: "P2".to_string(),
            created: Some(Data(2026, 12, 1)),
            project: "proj".to_string(),
            warning: String::new(),
            origin: String::new(),
            parent: String::new(),
            depends_on: vec![],
            kind: String::new(),
            path: path.to_path_buf(),
        }
    }

    fn escreve_sp(root: &Path, folder: &str, slug: &str) {
        let dir = root.join("proj").join("sp").join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{slug}.md")),
            format!("---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# {slug}\n"),
        )
        .unwrap();
    }

    #[test]
    fn sp_json_roundtrip() {
        let s = sp("a", "TODO", Path::new("/tmp/a.md"));
        let back = sp_from_json(&sp_to_json(&s)).unwrap();
        assert_eq!(back.slug, s.slug);
        assert_eq!(back.status, s.status);
        assert_eq!(back.created, s.created);
        assert_eq!(back.path, s.path);
    }

    #[test]
    fn prune_removes_missing_paths_and_keeps_valid() {
        let cache = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        escreve_sp(a.path(), "TODO", "a");
        escreve_sp(b.path(), "TODO", "b");
        let ha = listing_hash(a.path()).unwrap();
        let hb = listing_hash(b.path()).unwrap();
        write_cache(
            cache.path(),
            a.path(),
            ha,
            "",
            &[sp("a", "TODO", &a.path().join("x.md"))],
        );
        write_cache(
            cache.path(),
            b.path(),
            hb,
            "",
            &[sp("b", "TODO", &b.path().join("x.md"))],
        );
        fs::remove_dir_all(b.path()).unwrap();
        prune_orphans(cache.path());
        assert!(cache_file(cache.path(), a.path()).exists());
        assert!(!cache_file(cache.path(), b.path()).exists());
    }

    #[test]
    fn prune_empty_cache_is_fine() {
        let cache = tempfile::tempdir().unwrap();
        prune_orphans(cache.path());
    }

    #[test]
    fn prune_all_orphan_leaves_only_gitignore() {
        let cache = tempfile::tempdir().unwrap();
        let gone = tempfile::tempdir().unwrap();
        escreve_sp(gone.path(), "TODO", "g");
        let h = listing_hash(gone.path()).unwrap();
        write_cache(
            cache.path(),
            gone.path(),
            h,
            "",
            &[sp("g", "TODO", &gone.path().join("g.md"))],
        );
        fs::remove_dir_all(gone.path()).unwrap();
        prune_orphans(cache.path());
        let restantes: Vec<String> = fs::read_dir(cache.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(restantes, vec![".gitignore".to_string()]);
    }

    #[test]
    fn prune_removes_entry_without_path_field() {
        let cache = tempfile::tempdir().unwrap();
        let file = cache.path().join("sp-0000000000000000.json");
        fs::write(&file, r#"{"hash": 1, "avisos": "", "sps": []}"#).unwrap();
        prune_orphans(cache.path());
        assert!(!file.exists());
    }
}
