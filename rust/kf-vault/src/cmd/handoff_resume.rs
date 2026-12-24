use crate::json::{self, Json};
use crate::loop_state;
use crate::root;
use kf_config as config;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_AGE_H: f64 = 12.0;

fn mtime_secs(t: SystemTime) -> f64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn pending(folder: &Path, now: Option<f64>, max_age_h: f64) -> Vec<PathBuf> {
    let now = now.unwrap_or_else(|| mtime_secs(SystemTime::now()));
    let cutoff = now - max_age_h * 3600.0;
    let mut found: Vec<(f64, PathBuf)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".md") || name.ends_with("-pendentes.md") || !p.is_file() {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let Ok(m) = meta.modified() else { continue };
        let m = mtime_secs(m);
        if m >= cutoff {
            found.push((m, p));
        }
    }
    found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    found.into_iter().map(|(_, p)| p).collect()
}

pub(crate) fn build_context(files: &[PathBuf]) -> String {
    let Some(first) = files.first() else {
        return String::new();
    };
    let mut text = format!(
        "[handoff] Há um handoff por retomar. Antes de tudo, corre `kf handoff --consume \"{}\"` (lê o handoff e só depois o apaga). {}",
        first.to_string_lossy(),
        kf_orq::handoff_policy::RESUME_RULE
    );
    if files.len() > 1 {
        let names: Vec<String> = files[1..]
            .iter()
            .map(|f| {
                f.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        text.push_str(&format!(" Outros pendentes: {}.", names.join(", ")));
    }
    text
}

pub fn hook(
    stdin_text: &str,
    folder: &Path,
    now: Option<f64>,
    loops_base: Option<&Path>,
) -> String {
    let data = json::parse(if stdin_text.trim().is_empty() {
        "{}"
    } else {
        stdin_text
    })
    .unwrap_or(Json::Obj(vec![]));
    let source = data
        .get("source")
        .and_then(Json::as_str)
        .unwrap_or("startup");
    if source != "clear" && source != "startup" {
        return String::new();
    }
    let sid = data.get("session_id").and_then(Json::as_str);
    let now_i = now.map(|n| n as i64).unwrap_or_else(crate::time::agora);
    let order = loop_state::resume_order(loops_base, now_i, sid);
    let ctx = [build_context(&pending(folder, now, MAX_AGE_H)), order]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if ctx.is_empty() {
        return String::new();
    }
    let inner = Json::Obj(vec![
        ("hookEventName".into(), Json::Str("SessionStart".into())),
        ("additionalContext".into(), Json::Str(ctx)),
    ]);
    json::dumps(
        &Json::Obj(vec![("hookSpecificOutput".into(), inner)]),
        false,
    )
}

fn default_dir() -> PathBuf {
    let repo = root::vault_root();
    let cfg = config::ler(&repo);
    repo.join(config::sp_root(&cfg)).join("handoffs")
}

pub fn run(args: &[String]) -> u8 {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let folder = args.first().map(PathBuf::from).unwrap_or_else(default_dir);
    let out = hook(&input, &folder, None, None);
    if !out.is_empty() {
        println!("{out}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    fn dir(name: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-hr-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn mk(folder: &Path, name: &str, age_h: u64) -> PathBuf {
        let p = folder.join(name);
        fs::write(&p, "x").unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_h * 3600);
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(t)
            .unwrap();
        p
    }

    fn loops(name: &str) -> PathBuf {
        dir(&format!("loops-{name}"))
    }

    #[test]
    fn handoff_resume_no_handoff_no_output() {
        let d = dir("none");
        assert_eq!(
            hook(r#"{"source":"clear"}"#, &d, None, Some(&loops("a"))),
            ""
        );
    }

    #[test]
    fn handoff_resume_ignores_pending_and_old() {
        let d = dir("old");
        mk(&d, "2026-11-10-pendentes.md", 0);
        mk(&d, "velho.md", 13);
        assert_eq!(
            hook(r#"{"source":"clear"}"#, &d, None, Some(&loops("b"))),
            ""
        );
    }

    #[test]
    fn handoff_resume_newest_first_and_others_listed() {
        let d = dir("newest");
        mk(&d, "a.md", 2);
        let b = mk(&d, "b.md", 1);
        let out = json::parse(&hook(r#"{"source":"clear"}"#, &d, None, Some(&loops("c")))).unwrap();
        let o = out.get("hookSpecificOutput").unwrap();
        assert_eq!(
            o.get("hookEventName").and_then(Json::as_str),
            Some("SessionStart")
        );
        let ctx = o.get("additionalContext").and_then(Json::as_str).unwrap();
        assert!(ctx.contains(&format!("--consume \"{}\"", b.to_string_lossy())));
        assert!(ctx.contains("Outros pendentes: a.md."));
    }

    #[test]
    fn handoff_resume_ignores_resume_and_compact() {
        let d = dir("src");
        mk(&d, "a.md", 0);
        assert_eq!(
            hook(r#"{"source":"resume"}"#, &d, None, Some(&loops("d"))),
            ""
        );
        assert_eq!(
            hook(r#"{"source":"compact"}"#, &d, None, Some(&loops("d"))),
            ""
        );
    }

    #[test]
    fn handoff_resume_does_not_delete() {
        let d = dir("keep");
        let a = mk(&d, "a.md", 0);
        hook(r#"{"source":"startup"}"#, &d, None, Some(&loops("e")));
        assert!(a.exists());
    }

    #[test]
    fn handoff_resume_garbage_stdin_defaults_to_startup() {
        let d = dir("garbage");
        mk(&d, "a.md", 0);
        assert!(hook("não-json", &d, None, Some(&loops("f"))).contains("--consume"));
        assert_eq!(
            hook("{}", &d.join("nao-existe"), None, Some(&loops("f"))),
            ""
        );
    }

    #[test]
    fn handoff_resume_build_context_lists_others() {
        let d = dir("ctx");
        let a = mk(&d, "a.md", 0);
        let b = mk(&d, "b.md", 0);
        let ctx = build_context(&[a.clone(), b]);
        assert!(
            ctx.contains("Outros pendentes: b.md.")
                && ctx.contains(&a.to_string_lossy().to_string())
        );
    }
}
