use crate::frontmatter;
use crate::sp_list::Sp;
use std::path::{Path, PathBuf};

const STATES: [&str; 3] = ["TODO", "Doing", "Done"];

#[derive(Debug)]
pub struct Resolved {
    pub slug: String,
    pub path: PathBuf,
    pub status: String,
    pub repo_root: PathBuf,
    pub via_stub: bool,
    pub warnings: Vec<String>,
}

struct Candidate {
    slug: String,
    path: PathBuf,
    status: String,
    projeto: String,
}

thread_local! {
    static ROOT_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn set_root_override(root: Option<&Path>) {
    ROOT_OVERRIDE.with(|c| *c.borrow_mut() = root.map(Path::to_path_buf));
}

pub fn sp_root() -> PathBuf {
    if let Some(p) = ROOT_OVERRIDE.with(|c| c.borrow().clone()) {
        return p;
    }
    std::env::var("KF_SP_ROOT")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(home_share)
}

fn home_share() -> PathBuf {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local/share/kaizen-flow/sps"))
        .unwrap_or_else(|| PathBuf::from(".local/share/kaizen-flow/sps"))
}

pub fn code_root() -> PathBuf {
    std::env::var("SB_CODE_ROOT")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_code_root)
}

fn default_code_root() -> PathBuf {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join("Documents/code"))
        .unwrap_or_else(|| PathBuf::from("Documents/code"))
}

fn stem(name: &str) -> String {
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

fn slug_of(path: &Path) -> Option<String> {
    let text = read_frontmatter(path)?;
    let fm = frontmatter::parse(&text).ok()?;
    let slug = fm.texto("slug");
    (!slug.is_empty()).then(|| slug.to_string())
}

fn repo_field(path: &Path) -> Option<String> {
    let text = read_frontmatter(path)?;
    let fm = frontmatter::parse(&text).ok()?;
    let repo = fm.texto("repo");
    (!repo.is_empty()).then(|| repo.to_string())
}

fn scan_central(sp_root: &Path) -> Vec<Candidate> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(sp_root) else {
        return out;
    };
    for proj in projects.flatten() {
        let path = proj.path();
        if !path.is_dir() {
            continue;
        }
        let projeto = proj.file_name().to_string_lossy().into_owned();
        for state in STATES {
            let dir = path.join(state);
            let Ok(files) = std::fs::read_dir(&dir) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".md") || name == "MOC.md" {
                    continue;
                }
                let fpath = file.path();
                let slug = slug_of(&fpath).unwrap_or_else(|| stem(&name));
                out.push(Candidate {
                    slug,
                    path: fpath,
                    status: state.to_string(),
                    projeto: projeto.clone(),
                });
            }
        }
    }
    out
}

pub fn resolve_ref(root: &Path, r: &str) -> Result<Resolved, String> {
    let (locations, warnings) = crate::sp_locations::find_sp(root, r);
    let central = scan_central(&sp_root());
    let central_matches: Vec<&Candidate> = central.iter().filter(|c| c.slug == r).collect();

    if let Some(loc) = locations.first() {
        let sp = &loc.sp;
        if let Some(projeto) = repo_field(&sp.path) {
            let target = sp_root()
                .join(&projeto)
                .join(&sp.status)
                .join(format!("{}.md", sp.slug));
            if !target.is_file() {
                return Err(format!(
                    "stub {r}: ficheiro real ausente: {}",
                    target.display()
                ));
            }
            return Ok(Resolved {
                slug: sp.slug.clone(),
                path: target,
                status: sp.status.clone(),
                repo_root: code_root().join(projeto),
                via_stub: true,
                warnings,
            });
        }
        if let Some(c) = central_matches.first() {
            return Err(format!(
                "slug duplicado {r}: {} | {}",
                sp.path.display(),
                c.path.display()
            ));
        }
        return Ok(Resolved {
            slug: sp.slug.clone(),
            path: sp.path.clone(),
            status: sp.status.clone(),
            repo_root: root.to_path_buf(),
            via_stub: false,
            warnings,
        });
    }

    if let Some(c) = central_matches.first() {
        return Ok(Resolved {
            slug: c.slug.clone(),
            path: c.path.clone(),
            status: c.status.clone(),
            repo_root: code_root().join(&c.projeto),
            via_stub: false,
            warnings,
        });
    }

    Err(format!("slug n\u{e3}o encontrado: {r}"))
}

pub(crate) fn gates_repo_of(path: &Path) -> Option<PathBuf> {
    kf_wt::gates_repo::gates_repo_for_sp(path).or_else(|| repo_of_path(path))
}

pub(crate) fn repo_of_path(path: &Path) -> Option<PathBuf> {
    let rel = path.strip_prefix(sp_root()).ok()?;
    let proj = rel
        .components()
        .next()?
        .as_os_str()
        .to_string_lossy()
        .into_owned();
    if proj.is_empty() {
        return None;
    }
    let dir = code_root().join(proj);
    dir.is_dir().then_some(dir)
}

pub fn stub_real(path: &Path, status: &str, slug: &str) -> Option<PathBuf> {
    let repo = repo_field(path)?;
    if repo.is_empty() {
        return None;
    }
    let target = sp_root().join(repo).join(status).join(format!("{slug}.md"));
    target.is_file().then_some(target)
}

fn read_frontmatter(path: &Path) -> Option<String> {
    use std::io::BufRead;
    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let first = match (&mut reader).lines().next() {
        Some(Ok(line)) => line,
        _ => return None,
    };
    if first.trim_end() != "---" {
        return None;
    }
    let mut out = first;
    out.push('\n');
    for line in (&mut reader).lines() {
        let line = line.ok()?;
        let closed = line.trim_end() == "---";
        out.push_str(&line);
        out.push('\n');
        if closed {
            break;
        }
        if out.len() > 65536 {
            return None;
        }
    }
    Some(out)
}

fn sp_from_fm(
    fm: &frontmatter::Frontmatter,
    path: &Path,
    slug: &str,
    status: &str,
    projeto: &str,
) -> Sp {
    let priority = fm.texto("priority").to_uppercase();
    Sp {
        slug: slug.to_string(),
        status: status.to_string(),
        priority: if ["P1", "P2", "P3", "P4"].contains(&priority.as_str()) {
            priority
        } else {
            "P3".to_string()
        },
        created: crate::sp_list::parse_date(fm.texto("created")),
        project: if fm.tem("project") {
            fm.texto("project").to_string()
        } else {
            projeto.to_string()
        },
        warning: String::new(),
        origin: String::new(),
        parent: fm.texto("parent").to_string(),
        depends_on: frontmatter::parse_list(fm.get("depends_on")),
        kind: fm.texto("kind").to_string(),
        path: path.to_path_buf(),
    }
}

pub(crate) fn sp_from_file(path: &Path, slug: &str, status: &str, projeto: &str) -> Option<Sp> {
    let text = read_frontmatter(path)?;
    let fm = frontmatter::parse(&text).ok()?;
    Some(sp_from_fm(&fm, path, slug, status, projeto))
}

fn central_sp_from(path: &Path, name: &str, state: &str, projeto: &str) -> Option<Sp> {
    let text = read_frontmatter(path)?;
    let fm = frontmatter::parse(&text).ok()?;
    let slug_field = fm.texto("slug");
    let slug = if slug_field.is_empty() {
        stem(name)
    } else {
        slug_field.to_string()
    };
    let mut sp = sp_from_fm(&fm, path, &slug, state, projeto);
    if fm.tem("status") && fm.texto("status") != state {
        sp.warning = "⚠ status≠pasta".to_string();
    }
    Some(sp)
}

pub const MIGRATE_HINT: &str =
    "; so existe na central; se vive numa worktree, move o ficheiro para a pasta central";

pub fn central_sps() -> Vec<Sp> {
    let root = sp_root();
    let mut jobs: Vec<(PathBuf, String, String, String)> = Vec::new();
    if let Ok(projects) = std::fs::read_dir(&root) {
        for proj in projects.flatten() {
            let path = proj.path();
            if !path.is_dir() {
                continue;
            }
            let projeto = proj.file_name().to_string_lossy().into_owned();
            for state in STATES {
                let dir = path.join(state);
                let Ok(files) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for file in files.flatten() {
                    let name = file.file_name().to_string_lossy().into_owned();
                    if !name.ends_with(".md") || name == "MOC.md" {
                        continue;
                    }
                    jobs.push((file.path(), name, state.to_string(), projeto.clone()));
                }
            }
        }
    }
    if jobs.is_empty() {
        return Vec::new();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get() * 2)
        .unwrap_or(8)
        .min(jobs.len());
    let chunk = jobs.len().div_ceil(workers);
    std::thread::scope(|s| {
        for chunk in jobs.chunks(chunk) {
            let tx = tx.clone();
            s.spawn(move || {
                for (path, name, state, projeto) in chunk {
                    if let Some(sp) = central_sp_from(path, name, state, projeto) {
                        let _ = tx.send(sp);
                    }
                }
            });
        }
        drop(tx);
    });
    let mut sps: Vec<Sp> = rx.into_iter().collect();
    sps.sort_by(|a, b| a.path.cmp(&b.path));
    sps
}

pub fn central_sps_cached(cache: &Path) -> Vec<Sp> {
    let root = sp_root();
    let Some(hash) = crate::sp_cache::listing_hash(&root) else {
        return central_sps();
    };
    let file = crate::sp_cache::cache_file(cache, &root);
    if let Ok(texto) = std::fs::read_to_string(&file) {
        if let Some((h, _, sps, _)) = crate::sp_cache::cache_parse(&texto) {
            if h == hash {
                return sps;
            }
        }
    }
    let sps = central_sps();
    crate::sp_cache::write_cache(cache, &root, hash, "", &sps);
    sps
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_sp(path: &std::path::Path, body: &str) {
        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(body.as_bytes()).unwrap();
    }

    #[test]
    fn sp_from_file_reads_frontmatter_fields() {
        let dir = kf_test::scratch("kf_sp_resolve_fm_ok");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sp-x.md");
        write_sp(
            &path,
            "---\nstatus: Doing\npriority: p1\nproject: kaizen-flow\n---\n# Body\npriority: P9\n",
        );
        let sp = sp_from_file(&path, "sp-x", "Doing", "fallback").unwrap();
        assert_eq!(sp.priority, "P1");
        assert_eq!(sp.project, "kaizen-flow");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sp_from_file_body_after_fence_does_not_leak() {
        let dir = kf_test::scratch("kf_sp_resolve_fm_leak");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sp-y.md");
        write_sp(
            &path,
            "---\nstatus: Done\n---\n# Body\nproject: leaked\nparent: leaked-parent\n",
        );
        let sp = sp_from_file(&path, "sp-y", "Done", "fallback").unwrap();
        assert_eq!(sp.project, "fallback");
        assert_eq!(sp.parent, "");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sp_from_file_without_frontmatter_is_none() {
        let dir = kf_test::scratch("kf_sp_resolve_fm_none");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sp-z.md");
        write_sp(&path, "# No frontmatter\nkey: value\n");
        assert!(sp_from_file(&path, "sp-z", "TODO", "fallback").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sp_from_file_unclosed_frontmatter_reads_to_end() {
        let dir = kf_test::scratch("kf_sp_resolve_fm_unclosed");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sp-w.md");
        write_sp(&path, "---\nstatus: Doing\npriority: P2\n");
        let sp = sp_from_file(&path, "sp-w", "Doing", "fallback").unwrap();
        assert_eq!(sp.priority, "P2");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
