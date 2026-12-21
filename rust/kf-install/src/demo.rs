use crate::init::install;
use crate::{self_exe, Out};
use std::path::Path;
use std::process::Command;

const PROJECT: &str = "demo";

fn run(
    cmd: &Path,
    args: &[&str],
    cwd: &Path,
    label: &str,
    ok: &[i32],
    out: &mut String,
) -> Result<String, String> {
    let r = Command::new(cmd)
        .args(args)
        .current_dir(cwd)
        .env("KF_SP_ROOT", cwd.join("_sp_root"))
        .output()
        .map_err(|e| format!("{label} failed: {e}"))?;
    let rc = r.status.code().unwrap_or(1);
    let so = String::from_utf8_lossy(&r.stdout).into_owned();
    if !ok.contains(&rc) {
        return Err(format!(
            "{label} failed (rc {rc}): {}",
            String::from_utf8_lossy(&r.stderr).trim()
        ));
    }
    for l in so.lines().filter(|l| !l.is_empty()) {
        out.push_str(&format!("    {l}\n"));
    }
    Ok(so)
}

fn cycle(dir: &Path, out: &mut String) -> Result<(), String> {
    let kf = self_exe();
    out.push_str("[init] new git repo and kaizen-flow folders\n");
    run(
        Path::new("git"),
        &["init", "-q"],
        dir,
        "git init",
        &[0],
        out,
    )?;
    install(dir, None)?;
    for s in ["TODO", "Doing", "Done"] {
        std::fs::create_dir_all(
            dir.join("knowledge/projects/kaizen")
                .join(PROJECT)
                .join("sp")
                .join(s),
        )
        .map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir.join("_sp_root").join(PROJECT).join(s))
            .map_err(|e| e.to_string())?;
    }
    out.push_str(
        "[sp-new] an SP (super prompt = user story) is born in TODO with a verifiable gate\n",
    );
    let made = run(
        &kf,
        &[
            "sp-new",
            "--project",
            PROJECT,
            "--slug",
            "ola",
            "--priority",
            "P3",
            "--gate",
            "git --version",
        ],
        dir,
        "sp-new",
        &[0],
        out,
    )?;
    let last = made.trim().lines().last().unwrap_or("").trim().to_string();
    let slug = Path::new(&last)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    if slug.is_empty() {
        return Err("sp-new did not return the created SP".into());
    }
    out.push_str("[doing] the SP moves to Doing: work starts\n");
    run(
        &kf,
        &["sp-move", &slug, "doing"],
        dir,
        "sp-move doing",
        &[0],
        out,
    )?;
    out.push_str("[gates] the SP gates run and each command shows its RC\n");
    run(&kf, &["sp-gates", &slug], dir, "sp-gates", &[0], out)?;
    out.push_str("[done] gates green: the SP closes in Done\n");
    run(
        &kf,
        &["sp-move", &slug, "done"],
        dir,
        "sp-move done",
        &[0],
        out,
    )?;
    out.push_str("[report] the report sums up changed, verified and proven (rc 3 = empty \"Dificuldades\": /reflect fills it in a real cycle)\n");
    run(&kf, &["sp-report", &slug], dir, "sp-report", &[0, 3], out)?;
    Ok(())
}

pub fn run_demo(args: &[String]) -> Out {
    let unknown: Vec<&String> = args.iter().filter(|a| *a != "--keep").collect();
    if !unknown.is_empty() {
        let u = unknown
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return (
            String::new(),
            format!("error: unknown arguments: {u} (usage: kf demo [--keep])\n"),
            1,
        );
    }
    let keep = args.iter().any(|a| a == "--keep");
    let dir = std::env::temp_dir().join(format!(
        "kaizen-demo-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (String::new(), format!("error: {e}\n"), 1);
    }
    let mut out = format!("demo: {}\n", dir.display());
    let r = cycle(&dir, &mut out);
    let rc = match &r {
        Ok(()) => {
            out += &format!(
                "demo done: the SP -> gates -> Done cycle ran in {}{}\n",
                dir.display(),
                if keep {
                    ""
                } else {
                    " (deleted at the end; use --keep to keep it)"
                }
            );
            0
        }
        Err(_) => 1,
    };
    if !keep {
        let _ = std::fs::remove_dir_all(&dir);
    }
    (
        out,
        r.err().map(|e| format!("error: {e}\n")).unwrap_or_default(),
        rc,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_argument_is_rejected() {
        let (_, err, rc) = run_demo(&["--x".to_string()]);
        assert_eq!(rc, 1);
        assert!(err.contains("unknown arguments: --x"));
    }
}
