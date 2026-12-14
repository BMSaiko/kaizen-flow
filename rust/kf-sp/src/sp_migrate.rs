use std::path::{Path, PathBuf};

const ESTADOS: &[&str] = &["TODO", "Doing", "Done"];

const USAGE: &str = "uso: kf sp-migrate <projeto> [--root <vault>] [--apply] [--revert]\n";

pub fn project_dir(vault: &Path, project: &str) -> PathBuf {
    crate::sp_report::sp_root_of(vault).join(project)
}

pub fn project_repo(project: &str) -> Option<PathBuf> {
    let dir = crate::sp_resolve::code_root().join(project);
    dir.join(".git").exists().then_some(dir)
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
    let root = root.unwrap_or_else(|| kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")));
    Ok((root, project, apply, revert))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let (root, project, _apply, _revert) = match parse(args) {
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
    let sp_root = crate::sp_resolve::sp_root();
    let mut out = String::new();
    for estado in ESTADOS {
        let src = dir.join("sp").join(estado);
        let dst = sp_root.join(&project).join(estado);
        let Ok(rd) = std::fs::read_dir(&src) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".md") || name == "MOC.md" {
                continue;
            }
            out.push_str(&format!(
                "{estado}: {} -> {}\n",
                e.path().display(),
                dst.join(&name).display()
            ));
        }
    }
    if out.is_empty() {
        out.push_str("sem alterações\n");
    }
    (out, String::new(), 0)
}