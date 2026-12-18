use super::file::{stamp, write};
use super::now_epoch;
use crate::cmd::handoff_pane::{HandoffError, Res};
use std::path::{Path, PathBuf};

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

pub(crate) fn precompact_body(sp_text: &str, sp_path: &Path) -> String {
    let slug = frontmatter_field(sp_text, "slug").unwrap_or_else(|| {
        sp_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let progress = last_section(sp_text, "## Progresso");
    let fase = progress.as_deref().and_then(|s| {
        super::rx(r"(?im)^\s*[-*]?\s*\**Fase\**\s*:\s*(\S+)")
            .captures(s)
            .map(|c| c[1].to_string())
    });
    let mut body = format!(
        "**SP**: {slug}\n**Fase**: {}\n**Próximo comando**: kf sp-estado {slug}\n**Jobs em fundo**: nenhum\n\n**Estado**\n- PreCompact: a sessão atingiu o limiar de contexto (~70%)\n",
        fase.unwrap_or_else(|| "(sem progresso registado)".into())
    );
    if let Some(p) = &progress {
        for line in p.lines().skip(1) {
            let t = line.trim().trim_start_matches("- ").trim();
            if !t.is_empty() {
                body.push_str(&format!("- {t}\n"));
            }
        }
    }
    if let Some(u) = last_section(sp_text, "## Último passo") {
        let t: Vec<&str> = u
            .lines()
            .skip(1)
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if !t.is_empty() {
            body.push_str(&format!("- Último passo: {}\n", t.join(" ")));
        }
    }
    body.push_str(&format!("\n## Verify\n- file: {}\n", sp_path.display()));
    body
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

pub(crate) fn precompact_run(dir: &Path, slug: Option<&str>, handoffs: &Path) -> Res<PathBuf> {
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
    let body = precompact_body(&text, &sp_path);
    let slug = frontmatter_field(&text, "slug").unwrap_or_else(|| {
        sp_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let epoch = crate::tempo::agora();
    write(handoffs, &body, &slug, &stamp(epoch), "", now_epoch())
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
        let body = precompact_body(SP_FIXTURE, &sp);
        assert!(body.contains("**SP**: fixture-x"));
        assert!(body.contains("**Fase**: da"));
        assert!(body.contains("**Próximo comando**: kf sp-estado fixture-x"));
        assert!(body.contains("**Jobs em fundo**: nenhum"));
        assert!(body.contains("fez A"));
        assert!(body.contains("## Verify"));
        assert!(body.contains(&format!("- file: {}", sp.display())));
        validate_v2(&body).unwrap();
    }

    #[test]
    fn precompact_body_without_progresso_uses_placeholder() {
        let d = dir("pc2");
        let sp = d.join("fixture-y.md");
        std::fs::write(&sp, "---\nstatus: Doing\n---\n# SP\n").unwrap();
        let body = precompact_body("---\nstatus: Doing\n---\n# SP\n", &sp);
        assert!(body.contains("(sem progresso registado)"));
        validate_v2(&body).unwrap();
    }

    #[test]
    fn precompact_run_fixture_writes_v2_handoff() {
        let d = dir("pc3");
        let sp_dir = d.join("x").join("sp").join("kaizenflow").join("Doing");
        std::fs::create_dir_all(&sp_dir).unwrap();
        let sp = sp_dir.join("fixture-x.md");
        std::fs::write(&sp, SP_FIXTURE).unwrap();
        let handoffs = d.join("handoffs");
        let path = precompact_run(&d, Some("fixture-x"), &handoffs).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("format: 2"));
        assert!(text.contains("**SP**: fixture-x"));
        assert!(text.contains("## Verify"));
        assert!(path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .contains("fixture-x"));
    }
}
