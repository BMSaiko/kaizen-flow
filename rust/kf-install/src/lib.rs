pub mod demo;
pub mod doctor;
pub mod init;
mod lints;
pub mod privacy;

use std::path::{Path, PathBuf};

pub type Out = (String, String, i32);

pub fn target(arg: Option<&String>) -> PathBuf {
    let p = Path::new(arg.map(String::as_str).unwrap_or("."));
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    }
}

pub fn sp_root_of(dest: &Path) -> PathBuf {
    let cfg = kf_config::ler(dest);
    let rel = kf_config::sp_root(&cfg);
    let p = Path::new(&rel);
    if p.is_absolute() || rel.split('/').any(|s| s == "..") {
        dest.join(kf_config::DEFAULT_SP_ROOT)
    } else {
        dest.join(rel)
    }
}

pub fn docs_root_of(dest: &Path) -> Option<PathBuf> {
    let cfg = kf_config::ler(dest);
    let v = cfg.get("docsRoot").and_then(|v| v.as_str())?;
    let p = Path::new(v);
    if v.is_empty() || p.is_absolute() || v.split('/').any(|s| s == "..") {
        return None;
    }
    Some(dest.join(v))
}

pub fn self_exe() -> PathBuf {
    std::env::var_os("KF_BIN")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("kf"))
}

pub fn run_status(args: &[String]) -> Out {
    let dest = target(args.first());
    if !sp_root_of(&dest).exists() {
        let msg = kf_sp::kf_errors::erro(
            "EC-057",
            &format!("{} has no kaizen installed", dest.display()),
            "status lists the SPs of the project where `kf init` ran",
            "nothing changed",
            &format!(
                "`kf init {}` installs kaizen there",
                args.first().map(String::as_str).unwrap_or(".")
            ),
        )
        .unwrap_or_default();
        return (String::new(), format!("{msg}\n"), 1);
    }
    let r = std::process::Command::new(self_exe())
        .args(["sp-list", "--all", "--root"])
        .arg(&dest)
        .current_dir(&dest)
        .output();
    match r {
        Ok(o) => (
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
            o.status.code().unwrap_or(1),
        ),
        Err(e) => (String::new(), format!("error: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_without_install_is_ec057() {
        let d = tempfile::tempdir().unwrap();
        let (out, err, rc) = run_status(&[d.path().to_string_lossy().into_owned()]);
        assert_eq!(rc, 1);
        assert!(out.is_empty());
        assert!(err.contains("EC-057"));
    }
}
