use std::path::{Path, PathBuf};
use std::process::Command;

const ESTADOS: &[&str] = &["TODO", "Doing", "Done"];

const USAGE: &str = "uso: kf sp-migrate <projeto> [--root <vault>] [--apply] [--revert]\n";

pub fn project_dir(vault: &Path, project: &str) -> PathBuf {
    crate::sp_report::sp_root_of(vault).join(project)
}

pub fn project_repo(project: &str) -> Option<PathBuf> {
    let dir = crate::sp_resolve::code_root().join(project);
    dir.join(".git").exists().then_some(dir)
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
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e == "md")
                && p.file_name().is_some_and(|n| n != "MOC.md")
                && !is_stub(p)
        })
        .collect();
    out.sort();
    out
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
    let Some(end) = end else { return text.to_string() };
    let extra = format!("repo: {repo}\npath: {}", path.display());
    lines.insert(end, &extra);
    lines.join("\n")
}

fn backup(vault_sp: &Path, central: &Path, sp_root: &Path, project: &str) -> Result<PathBuf, String> {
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
        .args(["-cf", out.to_str().unwrap_or_default(), "-C", staging.to_str().unwrap_or_default(), "."])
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

fn apply(vault: &Path, project: &str) -> Result<String, String> {
    let dir = project_dir(vault, project);
    let vault_sp = dir.join("sp");
    let sp_root = crate::sp_resolve::sp_root();
    let central = sp_root.join(project);
    let backup_path = backup(&vault_sp, &central, &sp_root, project)?;
    let mut moved = Vec::new();
    for estado in ESTADOS {
        for src in sp_files(&vault_sp.join(estado)) {
            let name = src.file_name().unwrap().to_string_lossy().into_owned();
            let dst = central.join(estado).join(&name);
            std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
            let text = std::fs::read_to_string(&src).map_err(|e| e.to_string())?;
            let stub = inject_stub_fields(&text, project, &dst);
            std::fs::write(&src, stub).map_err(|e| e.to_string())?;
            if *estado == "Done" {
                let arquivo = vault_sp.join("arquivo").join(&name);
                std::fs::create_dir_all(arquivo.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::copy(&dst, &arquivo).map_err(|e| e.to_string())?;
            }
            moved.push(format!("{estado}: {name} -> {}", dst.display()));
        }
    }
    if moved.is_empty() {
        return Ok("sem alterações\n".into());
    }
    let mut out = moved.join("\n");
    out.push('\n');
    out.push_str(&format!("backup: {}\n", backup_path.display()));
    Ok(out)
}

fn parse(args: &[String]) -> Result<(PathBuf, String, bool, bool), (String, i32)> {
    let mut root: Option<PathBuf> = None;
    let mut project: Option<String> = None;
    let mut apply = false;
    let mut revert = false;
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
        return Err((format!("erro: --apply e --revert são exclusivos\n{USAGE}"), 1));
    }
    let project = project.ok_or_else(|| (format!("erro: falta <projeto>\n{USAGE}"), 1))?;
    let root =
        root.unwrap_or_else(|| kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")));
    Ok((root, project, apply, revert))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let (root, project, apply, _revert) = match parse(args) {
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
    if project_repo(&project).is_none() {
        return (
            String::new(),
            format!(
                "erro: projeto '{project}' sem repo em {}\n",
                crate::sp_resolve::code_root().join(&project).display()
            ),
            1,
        );
    }
    if apply {
        return match apply(&root, &project) {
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
    (out, String::new(), 0)
}