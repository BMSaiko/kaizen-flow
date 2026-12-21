use crate::init::install;
use crate::{self_exe, sp_root_of, target, Out};
use std::path::{Path, PathBuf};

fn problems(dest: &Path) -> Vec<String> {
    let root = sp_root_of(dest);
    if root.exists() {
        vec![]
    } else {
        vec![format!(
            "missing: {}",
            root.strip_prefix(dest).unwrap_or(&root).display()
        )]
    }
}

fn collect(d: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else {
            let name = e.file_name().to_string_lossy().into_owned();
            let norm = p.to_string_lossy().replace('\\', "/");
            let in_state = ["/sp/TODO/", "/sp/Doing/", "/sp/Done/"]
                .iter()
                .any(|s| norm.contains(s));
            if name.ends_with(".md") && in_state && !name.starts_with('_') {
                out.push(p);
            }
        }
    }
}

pub fn backend() -> (&'static str, &'static str) {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if set("HERDR_PANE_ID") {
        ("cli", "herdr")
    } else if set("WEZTERM_PANE") {
        ("cli", "wezterm")
    } else if set("TMUX_PANE") {
        ("cli", "tmux")
    } else {
        ("app", "clipboard")
    }
}

pub fn run(args: &[String]) -> Out {
    let fix = args.iter().any(|a| a == "--fix");
    let arg = args.iter().find(|a| *a != "--fix");
    let dest = target(arg);
    let shown = arg.map(String::as_str).unwrap_or(".");
    let mut err = String::new();
    let mut out = String::new();
    if !dest.is_dir() {
        let m = kf_sp::kf_errors::erro(
            "EC-046",
            &format!("{} is not a directory", dest.display()),
            "doctor checks the install inside a project folder",
            "nothing changed",
            "`kf doctor <project folder>`",
        )
        .unwrap_or_default();
        return (out, format!("{m}\n"), 1);
    }
    let mut probs = problems(&dest);
    if !probs.is_empty() && fix {
        out += &format!(
            "doctor --fix: restoring {} problem(s) (nothing existing is overwritten)\n",
            probs.len()
        );
        let _ = install(&dest, None);
        probs = problems(&dest);
    }
    if !probs.is_empty() {
        let mut list = probs.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
        if probs.len() > 5 {
            list += &format!(" (+{})", probs.len() - 5);
        }
        let next = if fix {
            "review the pieces above by hand".to_string()
        } else {
            format!("`kf doctor {shown} --fix` restores the missing ones")
        };
        let m = kf_sp::kf_errors::erro(
            "EC-047",
            &format!("{} kaizen piece(s) missing: {list}", probs.len()),
            "partial, deleted or older install",
            if fix {
                "--fix restored what it could; nothing existing was overwritten"
            } else {
                "nothing changed"
            },
            &next,
        )
        .unwrap_or_default();
        err += &format!("{m}\n");
    }
    let mut rc = if probs.is_empty() { 0 } else { 1 };
    let mut sps = Vec::new();
    collect(&sp_root_of(&dest), &mut sps);
    if !sps.is_empty() {
        let st = std::process::Command::new(self_exe())
            .arg("sp-validate")
            .args(&sps)
            .current_dir(&dest)
            .status();
        match st {
            Ok(s) if s.success() => {}
            _ => rc = 1,
        }
    }
    let (mode, be) = backend();
    out += &format!("handoff: {mode} ({be})\n");
    out += &if rc == 0 {
        format!("doctor: ok ({} SPs)\n", sps.len())
    } else {
        "doctor: problems\n".to_string()
    };
    (out, err, rc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn missing_dir_is_ec046() {
        let d = tempfile::tempdir().unwrap();
        let (_, err, rc) = run(&s(&[d.path().join("nope").to_str().unwrap()]));
        assert_eq!(rc, 1);
        assert!(err.starts_with("EC-046 "));
    }

    #[test]
    fn missing_install_is_ec047_and_fix_restores_without_overwriting() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().to_str().unwrap();
        let (_, err, rc) = run(&s(&[p]));
        assert_eq!(rc, 1);
        assert!(err.contains("EC-047 "));
        assert!(err.contains("--fix"));
        let (out, _, rc) = run(&s(&[p, "--fix"]));
        assert_eq!(rc, 0);
        assert!(out.contains("doctor: ok (0 SPs)"));
        let marker = d
            .path()
            .join("knowledge/projects/kaizen/_default/sp/TODO/_keep.md");
        std::fs::write(&marker, "mine").unwrap();
        let (_, _, rc) = run(&s(&[p, "--fix"]));
        assert_eq!(rc, 0);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "mine");
    }

    #[test]
    fn complete_install_is_ok() {
        let d = tempfile::tempdir().unwrap();
        crate::init::install(d.path(), None).unwrap();
        let (out, _, rc) = run(&s(&[d.path().to_str().unwrap()]));
        assert_eq!(rc, 0);
        assert!(out.contains("handoff: "));
    }
}
