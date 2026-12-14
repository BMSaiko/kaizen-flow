use crate::frontmatter;
use crate::sp_list::{collect, Sp};
use std::path::{Path, PathBuf};

const STATES: [&str; 3] = ["TODO", "Doing", "Done"];

#[derive(Debug)]
pub struct Resolved {
    pub slug: String,
    pub path: PathBuf,
    pub status: String,
    pub repo_root: PathBuf,
    pub via_stub: bool,
}

struct Candidate {
    slug: String,
    path: PathBuf,
    status: String,
    projeto: String,
}

pub fn sp_root() -> PathBuf {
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
    let text = std::fs::read_to_string(path).ok()?;
    let fm = frontmatter::parse(&text).ok()?;
    let slug = fm.texto("slug");
    (!slug.is_empty()).then(|| slug.to_string())
}

fn repo_field(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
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
    let mut warnings = String::new();
    let sps = collect(root, true, &mut warnings);
    let vault_matches: Vec<&Sp> = sps.iter().filter(|s| s.slug == r).collect();
    let central = scan_central(&sp_root());
    let central_matches: Vec<&Candidate> = central.iter().filter(|c| c.slug == r).collect();

    if let Some(sp) = vault_matches.first() {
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
        });
    }

    if let Some(c) = central_matches.first() {
        return Ok(Resolved {
            slug: c.slug.clone(),
            path: c.path.clone(),
            status: c.status.clone(),
            repo_root: code_root().join(&c.projeto),
            via_stub: false,
        });
    }

    Err(format!("slug n\u{e3}o encontrado: {r}"))
}

pub fn repo_of_path(path: &Path) -> Option<PathBuf> {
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

pub fn central_sps() -> Vec<Sp> {
    scan_central(&sp_root())
        .into_iter()
        .filter_map(|c| {
            let text = std::fs::read_to_string(&c.path).ok()?;
            let fm = frontmatter::parse(&text).ok()?;
            let priority = fm.texto("priority").to_uppercase();
            Some(Sp {
                slug: c.slug,
                status: c.status,
                priority: if ["P1", "P2", "P3"].contains(&priority.as_str()) {
                    priority
                } else {
                    "P3".to_string()
                },
                created: crate::sp_list::parse_date(fm.texto("created")),
                project: if fm.tem("project") {
                    fm.texto("project").to_string()
                } else {
                    c.projeto
                },
                warning: String::new(),
                parent: fm.texto("parent").to_string(),
                depends_on: frontmatter::parse_list(fm.get("depends_on")),
                kind: fm.texto("kind").to_string(),
                path: c.path,
            })
        })
        .collect()
}
