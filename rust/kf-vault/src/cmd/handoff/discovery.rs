use super::file::{set_meta, stamp, write};
use super::now_epoch;
use crate::cmd::handoff_pane::{HandoffError, Res};
use crate::root;
use kf_orq::handoff_policy as policy;
use std::path::{Path, PathBuf};

const CLIP: usize = 300;

pub(crate) fn central_sps_dir() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local/share/kaizen-flow/sps"))
}

fn walkable(name: &str) -> bool {
    !name.starts_with('.') && name != "node_modules" && name != "target"
}

pub(crate) fn find_sp_file(dir: &Path, slug: &str) -> Option<PathBuf> {
    let name = format!("{slug}.md");
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() {
                if p.file_name().and_then(|n| n.to_str()).is_some_and(walkable) {
                    stack.push(p);
                }
            } else if p.file_name().and_then(|n| n.to_str()) == Some(name.as_str()) {
                return Some(p);
            }
        }
    }
    None
}

fn is_sp_doing(dir: &Path) -> bool {
    let parent_sp = dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("sp");
    parent_sp || dir.to_string_lossy().contains("/sps/")
}

pub(crate) fn latest_doing_sp(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(PathBuf, f64)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if !ft.is_dir() {
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !walkable(name) {
                continue;
            }
            if name == "Doing" && is_sp_doing(&p) {
                if let Ok(sub) = std::fs::read_dir(&p) {
                    for f in sub.flatten() {
                        let fp = f.path();
                        if fp.extension().and_then(|x| x.to_str()) != Some("md") {
                            continue;
                        }
                        let m = f
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs_f64())
                            .unwrap_or(0.0);
                        if best.as_ref().is_none_or(|(_, bm)| m > *bm) {
                            best = Some((fp, m));
                        }
                    }
                }
            }
            stack.push(p);
        }
    }
    best.map(|(p, _)| p)
}

pub(crate) fn last_section(text: &str, prefix: &str) -> Option<String> {
    let mut found: Option<String> = None;
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("## ") {
            if let Some(s) = current.take() {
                if s.starts_with(prefix) {
                    found = Some(s);
                }
            }
            current = Some(format!("{line}\n"));
        } else if let Some(s) = current.as_mut() {
            s.push_str(line);
            s.push('\n');
        }
    }
    if let Some(s) = current {
        if s.starts_with(prefix) {
            found = Some(s);
        }
    }
    found
}

pub(crate) fn frontmatter_field(text: &str, key: &str) -> Option<String> {
    let mut in_fm = false;
    for line in text.lines() {
        if line.trim() == "---" {
            if in_fm {
                break;
            }
            in_fm = true;
            continue;
        }
        if in_fm {
            if let Some(v) = line.strip_prefix(&format!("{key}:")) {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn clip(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(CLIP)
        .collect()
}

pub(crate) struct Evidence {
    pub closed: Option<String>,
    pub changed: Vec<String>,
}

fn evidence(sp_text: &str, slug: &str, root: &Path) -> Evidence {
    let changed = policy::sp_worktree(sp_text, slug, root)
        .and_then(|w| {
            let out = policy::git_trim_end(&w, &["status", "--porcelain"])?;
            Some(
                out.lines()
                    .filter_map(|l| l.get(3..))
                    .map(|f| w.join(f))
                    .filter(|f| f.is_file())
                    .map(|f| f.display().to_string())
                    .collect(),
            )
        })
        .unwrap_or_default();
    Evidence {
        closed: policy::closed_steps(slug, &root::vault_root()).pop(),
        changed,
    }
}

pub(crate) fn precompact_body(sp_text: &str, sp_path: &Path, ev: &Evidence) -> Option<String> {
    let slug = sp_slug(sp_text, sp_path);
    let progress = last_section(sp_text, "## Progresso").unwrap_or_default();
    let get = |label: &str| policy::field(&progress, label).map(|v| clip(&v));
    let last = last_section(sp_text, "## Último passo")
        .map(|u| clip(&u.lines().skip(1).collect::<Vec<_>>().join(" ")))
        .filter(|u| !u.is_empty())
        .or_else(|| get("Último passo"));
    let facts: Vec<String> = [
        get("Factos"),
        last,
        ev.closed.as_ref().map(|s| format!("passo fechado: {s}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let next = get("Próximo passo");
    if facts.is_empty() && next.is_none() && ev.changed.is_empty() {
        return None;
    }
    let phase = get("Fase")
        .or_else(|| {
            ev.closed
                .as_ref()
                .and_then(|s| s.split('/').next().map(String::from))
        })
        .unwrap_or_else(|| "por confirmar".into());
    let mut body = format!(
        "**SP**: {slug}\n**Fase**: {phase}\n**Próximo comando**: {}\n**Jobs em fundo**: {}\n",
        next.unwrap_or_else(|| format!("kf next {slug}")),
        get("Jobs em fundo").unwrap_or_else(|| "nenhum".into())
    );
    if !ev.changed.is_empty() {
        let shown: Vec<String> = ev.changed.iter().take(policy::MAX_READ).cloned().collect();
        body.push_str(&format!("**Ler**: {}\n", shown.join(", ")));
    }
    if !facts.is_empty() {
        body.push_str(&format!("**Factos**: {}\n", facts.join(" · ")));
    }
    if let Some(open) = get("Em aberto").or_else(|| get("Gates por correr")) {
        body.push_str(&format!("**Em aberto**: {open}\n"));
    }
    body.push_str(&format!("\n## Verify\n- file: {}\n", sp_path.display()));
    Some(body)
}

fn sp_slug(text: &str, path: &Path) -> String {
    frontmatter_field(text, "slug").unwrap_or_else(|| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    })
}

fn resolve_stub(path: &Path) -> PathBuf {
    let Ok(text) = std::fs::read_to_string(path) else {
        return path.to_path_buf();
    };
    let slug = frontmatter_field(&text, "slug").unwrap_or_default();
    let status = frontmatter_field(&text, "status").unwrap_or_default();
    if slug.is_empty() || status.is_empty() {
        return path.to_path_buf();
    }
    kf_sp::sp_resolve::stub_real(path, &status, &slug).unwrap_or_else(|| path.to_path_buf())
}

pub(crate) fn precompact_run(
    dir: &Path,
    slug: Option<&str>,
    handoffs: &Path,
) -> Res<Option<PathBuf>> {
    let slug = slug.map(str::trim).filter(|s| !s.is_empty());
    let sp_path = match slug {
        Some(s) => {
            find_sp_file(dir, s).or_else(|| central_sps_dir().and_then(|c| find_sp_file(&c, s)))
        }
        None => {
            latest_doing_sp(dir).or_else(|| central_sps_dir().and_then(|c| latest_doing_sp(&c)))
        }
    };
    let sp_path =
        sp_path.ok_or_else(|| HandoffError("SP não encontrado para --precompact".into()))?;
    let sp_path = resolve_stub(&sp_path);
    let text = std::fs::read_to_string(&sp_path).map_err(|e| HandoffError(e.to_string()))?;
    let slug = sp_slug(&text, &sp_path);
    let Some(body) = precompact_body(&text, &sp_path, &evidence(&text, &slug, dir)) else {
        return Ok(None);
    };
    let epoch = crate::time::agora();
    let path = write(handoffs, &body, &slug, &stamp(epoch), "", now_epoch())?;
    set_meta(&path, "auto", "true")?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff::testutil::*;
    use crate::cmd::handoff::verify::validate_v2;

    #[test]
    fn precompact_body_builds_v2_from_sp() {
        let d = dir("pc1");
        let sp = d.join("fixture-x.md");
        std::fs::write(&sp, SP_FIXTURE).unwrap();
        let body = precompact_body(SP_FIXTURE, &sp, &none()).unwrap();
        assert!(body.contains("**SP**: fixture-x"));
        assert!(body.contains("**Fase**: da"));
        assert!(body.contains("**Próximo comando**: kf next fixture-x"));
        assert!(body.contains("**Jobs em fundo**: nenhum"));
        assert!(body.contains("fez A"));
        assert!(body.contains("## Verify"));
        assert!(body.contains(&format!("- file: {}", sp.display())));
        validate_v2(&body).unwrap();
    }

    fn none() -> Evidence {
        Evidence {
            closed: None,
            changed: vec![],
        }
    }

    #[test]
    fn precompact_body_is_skipped_when_empty_and_filled_from_evidence() {
        let sp = Path::new("/x/fixture-y.md");
        let text = "---\nstatus: Doing\n---\n# SP\n";
        assert!(precompact_body(text, sp, &none()).is_none());
        let ev = Evidence {
            closed: Some("fazer/p1".into()),
            changed: (0..9).map(|i| format!("/r/{i}.rs")).collect(),
        };
        let body = precompact_body(text, sp, &ev).unwrap();
        assert!(body.contains("**Fase**: fazer") && body.contains("passo fechado: fazer/p1"));
        assert!(body.contains("/r/4.rs") && !body.contains("/r/5.rs"));
        validate_v2(&body).unwrap();
        policy::check_free(&body).unwrap();
    }

    #[test]
    fn precompact_run_fixture_writes_v2_handoff() {
        let d = dir("pc3");
        let sp_dir = d.join("x").join("sp").join("kaizen-flow").join("Doing");
        std::fs::create_dir_all(&sp_dir).unwrap();
        let sp = sp_dir.join("fixture-x.md");
        std::fs::write(&sp, SP_FIXTURE).unwrap();
        let handoffs = d.join("handoffs");
        let path = precompact_run(&d, Some("fixture-x"), &handoffs)
            .unwrap()
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("format: 2"));
        assert!(text.contains("**SP**: fixture-x") && text.contains("auto: true"));
        assert!(text.contains("## Verify"));
        assert!(path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .contains("fixture-x"));
    }
}
