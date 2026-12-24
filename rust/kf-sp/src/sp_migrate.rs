use std::path::{Path, PathBuf};
use std::process::Command;

const ESTADOS: &[&str] = &["TODO", "Doing", "Done"];

pub const USAGE: &str =
    "uso: kf sp-migrate <projeto> [--root <vault>] [--apply] [--revert] [--sem-stubs]\n";

pub(crate) fn project_dir(vault: &Path, project: &str) -> PathBuf {
    crate::sp_report::sp_root_of(vault).join(project)
}

fn normalize_name(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '-' && *c != '_')
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub fn project_repo(project: &str) -> Option<PathBuf> {
    let dir = crate::sp_resolve::code_root().join(project);
    if dir.join(".git").exists() {
        return Some(dir);
    }
    let want = normalize_name(project);
    let rd = std::fs::read_dir(crate::sp_resolve::code_root()).ok()?;
    for e in rd.flatten() {
        let path = e.path();
        if !path.join(".git").exists() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if normalize_name(&name) == want {
            return Some(path);
        }
    }
    None
}

fn is_stub(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| crate::frontmatter::parse(&t).ok())
        .map(|fm| !fm.texto("repo").is_empty())
        .unwrap_or(false)
}

fn sp_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p: &PathBuf| {
            p.is_file()
                && p.extension().is_some_and(|e| e == "md")
                && p.file_name().is_some_and(|n| n != "MOC.md")
                && !is_stub(p)
        })
        .collect();
    out.sort();
    out
}

fn all_md_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn frontmatter_path_field(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| crate::frontmatter::parse(&t).ok())
        .map(|fm| fm.texto("path").to_string())
        .unwrap_or_default()
}

fn inject_stub_fields(text: &str, repo: &str, path: &Path) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return text.to_string();
    }
    let end = lines[1..]
        .iter()
        .position(|l| l.trim() == "---")
        .map(|i| i + 1);
    let Some(end) = end else {
        return text.to_string();
    };
    let extra = format!("repo: {repo}\npath: {}", path.display());
    lines.insert(end, &extra);
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn backup(
    vault_sp: &Path,
    central: &Path,
    sp_root: &Path,
    project: &str,
) -> Result<PathBuf, String> {
    let dir = sp_root.join("_backups");
    std::fs::create_dir_all(&dir).map_err(|e| format!("_backups: {e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let out = dir.join(format!("{project}-{stamp}.tar"));
    let staging = tempfile_dir()?;
    let stage_vault = staging.join("vault-sp");
    copy_tree(vault_sp, &stage_vault)?;
    let stage_central = staging.join("central");
    if central.is_dir() {
        copy_tree(central, &stage_central)?;
    }
    let status = Command::new("tar")
        .args([
            "-cf",
            out.to_str().unwrap_or_default(),
            "-C",
            staging.to_str().unwrap_or_default(),
            ".",
        ])
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    let _ = std::fs::remove_dir_all(staging);
    if !status.success() {
        return Err("tar falhou".into());
    }
    Ok(out)
}

fn tempfile_dir() -> Result<PathBuf, String> {
    let base = std::env::temp_dir().join(format!("kf-sp-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    Ok(base)
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let d = dst.join(e.file_name());
        if p.is_dir() {
            copy_tree(&p, &d)?;
        } else {
            std::fs::copy(&p, &d).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn latest_backup(sp_root: &Path, project: &str) -> Result<PathBuf, String> {
    let dir = sp_root.join("_backups");
    let prefix = format!("{project}-");
    let mut best: Option<(String, PathBuf)> = None;
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("sem backup: _backups: {e}"))?;
    for e in rd.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if !name.starts_with(&prefix) || !name.ends_with(".tar") {
            continue;
        }
        if best.as_ref().is_none_or(|(b, _)| name > *b) {
            best = Some((name, p));
        }
    }
    best.map(|(_, p)| p)
        .ok_or_else(|| format!("sem backup para '{project}'"))
}

fn revert(vault: &Path, project: &str) -> Result<String, String> {
    let sp_root = crate::sp_resolve::sp_root();
    let backup_path = latest_backup(&sp_root, project)?;
    let staging = tempfile_dir()?;
    let status = Command::new("tar")
        .args([
            "-xf",
            backup_path.to_str().unwrap_or_default(),
            "-C",
            staging.to_str().unwrap_or_default(),
        ])
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("tar falhou".into());
    }
    let target = vault_dir(vault, project);
    let central = sp_root.join(project);
    let staged_vault = staging.join("vault-sp");
    let staged_central = staging.join("central");
    if staged_vault.is_dir() {
        let _ = std::fs::remove_dir_all(&target);
        copy_tree(&staged_vault, &target)?;
    } else if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    if staged_central.is_dir() {
        let _ = std::fs::remove_dir_all(&central);
        copy_tree(&staged_central, &central)?;
    } else if central.exists() {
        std::fs::remove_dir_all(&central).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_dir_all(&staging);
    Ok(format!("revertido a partir de {}\n", backup_path.display()))
}

fn vault_dir(vault: &Path, project: &str) -> PathBuf {
    project_dir(vault, project).join("sp")
}

fn check_sp_root(vault: &Path, sp_root: &Path) -> Result<(), String> {
    let canon = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .into_owned()
    };
    let root = canon(sp_root);
    if root == canon(vault) || root.starts_with(&format!("{}/", canon(vault))) {
        return Err(format!("sp_root '{root}' está dentro do vault"));
    }
    if let Ok(rd) = std::fs::read_dir(crate::sp_resolve::code_root()) {
        for e in rd.flatten() {
            let repo = e.path();
            if !repo.join(".git").exists() {
                continue;
            }
            let r = canon(&repo);
            if root == r || root.starts_with(&format!("{r}/")) {
                return Err(format!(
                    "sp_root '{root}' está dentro do repo de código {}",
                    repo.display()
                ));
            }
        }
    }
    Ok(())
}

fn slug_of_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let fm = crate::frontmatter::parse(&text).ok()?;
    let slug = fm.texto("slug");
    (!slug.is_empty()).then(|| slug.to_string())
}

fn check_duplicate_slugs(
    sp_root: &Path,
    moves: &[(PathBuf, PathBuf, String)],
) -> Result<(), String> {
    let mut stack = vec![sp_root.to_path_buf()];
    while let Some(d) = stack.pop() {
        if d.file_name().is_some_and(|n| n == "_backups") {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                if let Some(slug) = slug_of_file(&p) {
                    for (_, dst, mslug) in moves {
                        if *mslug == slug && &p != dst {
                            return Err(format!(
                                "slug duplicado '{slug}': {} | {}",
                                p.display(),
                                dst.display()
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn ensure_gitignore(sp_root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(sp_root).map_err(|e| format!("sp_root: {e}"))?;
    let path = sp_root.join(".gitignore");
    if path.exists() {
        return Ok(());
    }
    std::fs::write(&path, "_backups/\n").map_err(|e| e.to_string())
}

fn apply(vault: &Path, project: &str, sem_stubs: bool) -> Result<String, String> {
    let dir = project_dir(vault, project);
    let vault_sp = dir.join("sp");
    let sp_root = crate::sp_resolve::sp_root();
    check_sp_root(vault, &sp_root)?;
    let central = sp_root.join(project);
    let mut plan: Vec<(PathBuf, PathBuf, String)> = Vec::new();
    for estado in ESTADOS {
        for src in sp_files(&vault_sp.join(estado)) {
            let name = src.file_name().unwrap().to_string_lossy().into_owned();
            let dst = central.join(estado).join(&name);
            let slug =
                slug_of_file(&src).unwrap_or_else(|| name.trim_end_matches(".md").to_string());
            plan.push((src, dst, slug));
        }
    }
    if plan.is_empty() && !sem_stubs {
        return Ok("sem alterações\n".into());
    }
    check_duplicate_slugs(&sp_root, &plan)?;
    let backup_path = backup(&vault_sp, &central, &sp_root, project)?;
    ensure_gitignore(&sp_root)?;
    let mut moved = Vec::new();
    if sem_stubs {
        for stub in all_md_files(&vault_sp).iter().filter(|p| is_stub(p)) {
            let target = frontmatter_path_field(stub);
            if target.is_empty() {
                continue;
            }
            let target = PathBuf::from(target);
            if !target.exists() {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::copy(stub, &target).map_err(|e| e.to_string())?;
                moved.push(format!(
                    "stub órfão reposto: {} -> {}",
                    stub.display(),
                    target.display()
                ));
            }
        }
        for (src, dst, _) in &plan {
            std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::copy(src, dst).map_err(|e| e.to_string())?;
            std::fs::remove_file(src).map_err(|e| e.to_string())?;
            moved.push(format!(
                "{}: {} -> {}",
                dst.parent()
                    .and_then(|p| p.file_name())
                    .unwrap_or_default()
                    .to_string_lossy(),
                src.display(),
                dst.display()
            ));
        }
        std::fs::remove_dir_all(&vault_sp).map_err(|e| e.to_string())?;
        moved.push(format!(
            "sp/ do vault removido (--sem-stubs): {}",
            vault_sp.display()
        ));
    } else {
        for (src, dst, _) in &plan {
            std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::copy(src, dst).map_err(|e| e.to_string())?;
            let text = std::fs::read_to_string(src).map_err(|e| e.to_string())?;
            let stub = inject_stub_fields(&text, project, dst);
            std::fs::write(src, stub).map_err(|e| e.to_string())?;
            if dst
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|n| n == "Done")
            {
                let arquivo = vault_sp.join("arquivo").join(dst.file_name().unwrap());
                std::fs::create_dir_all(arquivo.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::copy(dst, &arquivo).map_err(|e| e.to_string())?;
            }
            moved.push(format!(
                "{}: {} -> {}",
                dst.parent()
                    .and_then(|p| p.file_name())
                    .unwrap_or_default()
                    .to_string_lossy(),
                src.display(),
                dst.display()
            ));
        }
    }
    let mut out = moved.join("\n");
    out.push('\n');
    out.push_str(&format!("backup: {}\n", backup_path.display()));
    Ok(out)
}

type ParseOk = (PathBuf, String, bool, bool, bool);

fn parse(args: &[String]) -> Result<ParseOk, (String, i32)> {
    let mut root: Option<PathBuf> = None;
    let mut project: Option<String> = None;
    let mut apply = false;
    let mut revert = false;
    let mut sem_stubs = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err((format!("erro: --root exige valor\n{USAGE}"), 1));
                };
                root = Some(PathBuf::from(v));
            }
            "--apply" => apply = true,
            "--revert" => revert = true,
            "--sem-stubs" => sem_stubs = true,
            s if s.starts_with("--") => {
                return Err((format!("erro: flag desconhecida {s}\n{USAGE}"), 1));
            }
            s => {
                if project.is_some() {
                    return Err((format!("erro: argumento a mais: {s}\n{USAGE}"), 1));
                }
                project = Some(s.to_string());
            }
        }
        i += 1;
    }
    if apply && revert {
        return Err((
            format!("erro: --apply e --revert são exclusivos\n{USAGE}"),
            1,
        ));
    }
    let project = project.ok_or_else(|| (format!("erro: falta <projeto>\n{USAGE}"), 1))?;
    let root = root
        .unwrap_or_else(|| kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")));
    Ok((root, project, apply, revert, sem_stubs))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let (root, project, do_apply, do_revert, sem_stubs) = match parse(args) {
        Ok(v) => v,
        Err((e, rc)) => return (String::new(), e, rc),
    };
    let dir = project_dir(&root, &project);
    if !dir.join("sp").is_dir() {
        return (
            String::new(),
            format!("erro: projeto '{project}' sem sp/ em {}\n", dir.display()),
            1,
        );
    }
    if let Err(e) = check_sp_root(&root, &crate::sp_resolve::sp_root()) {
        return (String::new(), format!("erro: {e}\n"), 1);
    }
    if do_apply {
        return match apply(&root, &project, sem_stubs) {
            Ok(out) => (out, String::new(), 0),
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        };
    }
    if do_revert {
        return match revert(&root, &project) {
            Ok(out) => (out, String::new(), 0),
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        };
    }
    let sp_root = crate::sp_resolve::sp_root();
    let mut out = String::new();
    for estado in ESTADOS {
        for src in sp_files(&dir.join("sp").join(estado)) {
            let name = src.file_name().unwrap().to_string_lossy().into_owned();
            out.push_str(&format!(
                "{estado}: {} -> {}\n",
                src.display(),
                sp_root.join(&project).join(estado).join(name).display()
            ));
        }
    }
    if out.is_empty() {
        out.push_str("sem alterações\n");
    }
    if sem_stubs {
        out.push_str("--sem-stubs: após copiar, o sp/ do vault é removido (sem stubs)\n");
    }
    (out, String::new(), 0)
}
