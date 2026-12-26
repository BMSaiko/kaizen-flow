use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

const FOLDERS: [&str; 3] = ["TODO", "Doing", "Done"];
const SKIP_DIRS: [&str; 2] = ["arquivo", "_sessions"];

#[derive(Debug)]
pub struct Action {
    pub source: PathBuf,
    pub target: PathBuf,
    pub fixes: Vec<(&'static str, String)>,
    pub reason: String,
    pub blocked: String,
}

fn is_attachment(stem: &str) -> bool {
    stem.ends_with("-DP") || stem.ends_with("-REPORT")
}

fn ends_with_date(slug: &str) -> bool {
    Regex::new(r"-\d{4}-\d{2}-\d{2}$").unwrap().is_match(slug)
}

fn read_lf(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn set_field(text: &str, key: &str, value: &str) -> String {
    let re = Regex::new(&format!(r"(?m)^{}:.*$", regex::escape(key))).unwrap();
    re.replace(text, |_: &regex::Captures| format!("{key}: {value}"))
        .into_owned()
}

fn collect_md(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_md(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

fn list_md(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_md(root, &mut out);
    out.sort();
    out
}

fn reasons_and_fixes(
    path: &Path,
    fm: &serde_json::Map<String, serde_json::Value>,
    folder: Option<&str>,
    folder_proj: Option<&str>,
    status: &str,
    proj: &str,
) -> (Vec<String>, Vec<(&'static str, String)>, String) {
    let text = |k: &str| fm.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let mut reasons = Vec::new();
    let mut fixes = Vec::new();
    if folder.is_none() {
        reasons.push("fora de sp/{TODO,Doing,Done}".to_string());
    }
    if folder_proj.is_none() {
        reasons.push("SP sem projeto na raiz".to_string());
    }
    if !text("status").is_empty() && text("status") != status {
        fixes.push(("status", status.to_string()));
        reasons.push(format!("status {}≠{}", text("status"), status));
    }
    if !text("project").is_empty() && text("project") != proj {
        fixes.push(("project", proj.to_string()));
        reasons.push(format!("project {}≠{}", text("project"), proj));
    }
    let mut name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !text("slug").is_empty() && !text("date").is_empty() {
        let slug = text("slug");
        let expected = if ends_with_date(slug) {
            format!("{slug}.md")
        } else {
            format!("{slug}-{}.md", text("date"))
        };
        if name != expected {
            name = expected;
            reasons.push("nome fora do padrão".to_string());
        }
    }
    (reasons, fixes, name)
}

fn action_for(root: &Path, path: &Path, project: Option<&str>) -> Option<Action> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let file_name = parts.last()?.clone();
    let stem = file_name.strip_suffix(".md").unwrap_or(&file_name);
    let dirs = &parts[..parts.len() - 1];
    if parts.iter().any(|p| SKIP_DIRS.contains(&p.as_str()))
        || file_name == "MOC.md"
        || is_attachment(stem)
        || !dirs.iter().any(|p| p == "sp")
    {
        return None;
    }
    let idx = parts.iter().position(|p| p == "sp")?;
    let fm = kf_engine::frontmatter(&read_lf(path)?);
    if fm.get("phase").and_then(|v| v.as_str()) != Some("SP") {
        return None;
    }
    let folder_proj = if idx >= 1 {
        Some(parts[idx - 1].as_str())
    } else {
        None
    };
    let fm_text = |k: &str| fm.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let proj = match folder_proj {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => fm_text("project"),
    };
    let rest = &parts[idx + 1..parts.len() - 1];
    let folder = if rest.len() == 1 && FOLDERS.contains(&rest[0].as_str()) {
        Some(rest[0].as_str())
    } else {
        None
    };
    if project.is_some_and(|p| proj != p) {
        return None;
    }
    let status = match folder {
        Some(f) => f.to_string(),
        None => fm_text("status"),
    };
    if !FOLDERS.contains(&status.as_str()) {
        return Some(Action {
            source: path.to_path_buf(),
            target: path.to_path_buf(),
            fixes: Vec::new(),
            reason: "pasta/estado desconhecido".to_string(),
            blocked: "manual".to_string(),
        });
    }
    if proj.is_empty() || !root.join(&proj).is_dir() {
        return Some(Action {
            source: path.to_path_buf(),
            target: path.to_path_buf(),
            fixes: Vec::new(),
            reason: "projeto inexistente".to_string(),
            blocked: "manual".to_string(),
        });
    }
    let (reasons, fixes, name) = reasons_and_fixes(path, &fm, folder, folder_proj, &status, &proj);
    if reasons.is_empty() {
        return None;
    }
    let target = root.join(&proj).join("sp").join(&status).join(name);
    let blocked = if target != path && target.exists() {
        "destino já existe"
    } else {
        ""
    };
    Some(Action {
        source: path.to_path_buf(),
        target,
        fixes,
        reason: reasons.join("; "),
        blocked: blocked.to_string(),
    })
}

pub fn plan(root: &Path, project: Option<&str>) -> Vec<Action> {
    list_md(root)
        .iter()
        .filter_map(|p| action_for(root, p, project))
        .collect()
}

pub fn apply(action: &Action) -> std::io::Result<()> {
    if !action.blocked.is_empty() {
        return Ok(());
    }
    let mut text = fs::read_to_string(&action.source)?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    for (key, value) in &action.fixes {
        text = set_field(&text, key, value);
    }
    if let Some(parent) = action.target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&action.target, text)?;
    if action.target != action.source {
        fs::remove_file(&action.source)?;
    }
    Ok(())
}

fn default_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let cfg = kf_config::ler(&cwd);
    super::norm(&cwd.join(kf_config::sp_root(&cfg)))
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut project = None;
    let mut root = None;
    let mut do_apply = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--apply" => do_apply = true,
            "--project" => project = it.next().cloned(),
            "--root" => root = it.next().cloned(),
            other => {
                return (
                    String::new(),
                    format!("kf sp-organize: argumento desconhecido: {other}\n"),
                    2,
                )
            }
        }
    }
    let root = root
        .map(|r| super::norm(Path::new(&r)))
        .unwrap_or_else(default_root);
    let actions = plan(&root, project.as_deref());
    if actions.is_empty() {
        return ("nada a fazer\n".to_string(), String::new(), 0);
    }
    let mut out = String::new();
    let mut err = String::new();
    let mut pending = 0;
    for a in &actions {
        let src = rel(&root, &a.source);
        let dst = rel(&root, &a.target);
        if !a.blocked.is_empty() {
            out.push_str(&format!(
                "BLOQUEADO ({}) {src} :: {}\n",
                a.blocked, a.reason
            ));
            pending += 1;
        } else if do_apply {
            match apply(a) {
                Ok(()) => out.push_str(&format!("aplicado {src} -> {dst} :: {}\n", a.reason)),
                Err(e) => {
                    err.push_str(&format!("erro: {src}: {e}\n"));
                    pending += 1;
                }
            }
        } else {
            out.push_str(&format!("{src} -> {dst} :: {}\n", a.reason));
            pending += 1;
        }
    }
    (out, err, if pending > 0 { 1 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sp(root: &Path, rel: &str, slug: &str, status: &str, project: &str, date: &str) -> PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "---\nstatus: {status}\nphase: SP\nslug: {slug}\ndate: {date}\nproject: {project}\n---\n# corpo\n"
            ),
        )
        .unwrap();
        path
    }

    fn std_sp(root: &Path, rel: &str, status: &str) -> PathBuf {
        sp(root, rel, "abc", status, "atlas", "2026-10-18")
    }

    #[test]
    fn conforme_nao_tem_desvios() {
        let t = TempDir::new().unwrap();
        std_sp(t.path(), "atlas/sp/TODO/abc-2026-10-18.md", "TODO");
        assert!(plan(t.path(), None).is_empty());
    }

    #[test]
    fn status_diferente_da_pasta_corrige_frontmatter() {
        let t = TempDir::new().unwrap();
        let path = std_sp(t.path(), "atlas/sp/Doing/abc-2026-10-18.md", "TODO");
        let actions = plan(t.path(), None);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].target, path);
        assert!(actions[0].reason.contains("status"));
        apply(&actions[0]).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("status: Doing"));
    }

    #[test]
    fn nome_com_data_duplicada_e_renomeado() {
        let t = TempDir::new().unwrap();
        let old = std_sp(
            t.path(),
            "atlas/sp/TODO/abc-2026-10-18-2026-10-18.md",
            "TODO",
        );
        let actions = plan(t.path(), None);
        apply(&actions[0]).unwrap();
        assert!(!old.exists());
        assert!(t.path().join("atlas/sp/TODO/abc-2026-10-18.md").is_file());
    }

    #[test]
    fn sp_na_raiz_sem_projeto_vai_para_o_projeto_do_frontmatter() {
        let t = TempDir::new().unwrap();
        fs::create_dir_all(t.path().join("atlas/sp/TODO")).unwrap();
        std_sp(t.path(), "sp/Done/abc-2026-10-18.md", "Done");
        let actions = plan(t.path(), None);
        apply(&actions[0]).unwrap();
        assert!(t.path().join("atlas/sp/Done/abc-2026-10-18.md").is_file());
    }

    #[test]
    fn project_diferente_da_pasta_corrige_frontmatter() {
        let t = TempDir::new().unwrap();
        let path = sp(
            t.path(),
            "atlas/sp/TODO/abc-2026-10-18.md",
            "abc",
            "TODO",
            "outro",
            "2026-10-18",
        );
        let actions = plan(t.path(), None);
        apply(&actions[0]).unwrap();
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("project: atlas"));
    }

    #[test]
    fn sp_diretamente_em_sp_move_para_pasta_do_estado() {
        let t = TempDir::new().unwrap();
        std_sp(t.path(), "atlas/sp/abc-2026-10-18.md", "TODO");
        let actions = plan(t.path(), None);
        apply(&actions[0]).unwrap();
        assert!(t.path().join("atlas/sp/TODO/abc-2026-10-18.md").is_file());
    }

    #[test]
    fn colisao_nao_sobrescreve() {
        let t = TempDir::new().unwrap();
        let dup = std_sp(
            t.path(),
            "atlas/sp/TODO/abc-2026-10-18-2026-10-18.md",
            "TODO",
        );
        std_sp(t.path(), "atlas/sp/TODO/abc-2026-10-18.md", "TODO");
        let actions = plan(t.path(), None);
        assert_eq!(actions.len(), 1);
        assert!(!actions[0].blocked.is_empty());
        apply(&actions[0]).unwrap();
        assert!(dup.is_file());
    }

    #[test]
    fn exclusoes_nao_sao_tocadas() {
        let t = TempDir::new().unwrap();
        sp(
            t.path(),
            "atlas/sp/arquivo/x-2026-09-06.md",
            "y",
            "TODO",
            "atlas",
            "2026-10-18",
        );
        sp(
            t.path(),
            "pi/sp/TODO/_sessions/s.md",
            "z",
            "TODO",
            "atlas",
            "2026-10-18",
        );
        std_sp(t.path(), "atlas/sp/TODO/abc-2026-10-18-DP.md", "TODO");
        std_sp(t.path(), "atlas/sp/TODO/abc-2026-10-18-REPORT.md", "TODO");
        fs::create_dir_all(t.path().join("plans/sp")).unwrap();
        fs::write(t.path().join("plans/sp/MOC.md"), "# moc").unwrap();
        assert!(plan(t.path(), None).is_empty());
    }

    #[test]
    fn filtro_por_projeto() {
        let t = TempDir::new().unwrap();
        std_sp(t.path(), "atlas/sp/Doing/abc-2026-10-18.md", "TODO");
        sp(
            t.path(),
            "hermes/sp/Doing/abc-2026-10-18.md",
            "abc",
            "TODO",
            "hermes",
            "2026-10-18",
        );
        assert_eq!(plan(t.path(), Some("hermes")).len(), 1);
    }

    #[test]
    fn idempotente_e_dry_run_por_defeito() {
        let t = TempDir::new().unwrap();
        let path = std_sp(t.path(), "atlas/sp/Doing/abc-2026-10-18.md", "TODO");
        let root = t.path().to_string_lossy().into_owned();
        let (_, _, rc) = run(&["--root".into(), root.clone()]);
        assert_eq!(rc, 1);
        assert!(fs::read_to_string(&path).unwrap().contains("status: TODO"));
        let (_, _, rc) = run(&["--root".into(), root.clone(), "--apply".into()]);
        assert_eq!(rc, 0);
        let (out, _, rc) = run(&["--root".into(), root]);
        assert_eq!(rc, 0);
        assert!(out.contains("nada a fazer"));
    }
}
