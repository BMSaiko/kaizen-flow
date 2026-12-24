use crate::cmd::{handoff, handoff_pane};
use crate::json::{self, Json};
use crate::loop_state;
use crate::root;
use kf_config as config;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_AGE_H: f64 = 12.0;
const LAUNCH_WINDOW: i64 = 300;
const MAX_NAMES: usize = 3;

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

fn just_launched(path: &Path, now: i64) -> bool {
    handoff::meta(path, "launched")
        .and_then(|v| v.parse::<i64>().ok())
        .is_some_and(|t| (0..LAUNCH_WINDOW).contains(&(now - t)))
}

pub(crate) struct Offer {
    pub own: Option<PathBuf>,
    pub others: Vec<PathBuf>,
}

pub(crate) fn offer(files: Vec<PathBuf>, pane: Option<&str>, now: i64) -> Offer {
    let mut out = Offer {
        own: None,
        others: Vec::new(),
    };
    for f in files {
        if just_launched(&f, now) {
            continue;
        }
        let mine = handoff::meta(&f, "chain").is_some()
            && handoff::meta(&f, "auto").is_none()
            && handoff::meta(&f, "pane").as_deref() == pane;
        if mine && out.own.is_none() {
            out.own = Some(f);
        } else {
            out.others.push(f);
        }
    }
    out
}

pub(crate) fn build_context(offer: &Offer) -> String {
    let mut parts = Vec::new();
    if let Some(text) = offer
        .own
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
    {
        parts.push(format!(
            "[handoff] Continuas a sessão anterior deste painel (handoff já lido e apagado, não corras --consume). {} Se o utilizador pedir outro assunto, segue o pedido.\n{}",
            kf_orq::handoff_policy::RESUME_RULE,
            text.trim()
        ));
    }
    if let Some(folder) = offer.others.first().and_then(|p| p.parent()) {
        let names: Vec<String> = offer
            .others
            .iter()
            .take(MAX_NAMES)
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        let rest = offer.others.len() - names.len();
        let more = if rest > 0 {
            format!(" (+{rest})")
        } else {
            String::new()
        };
        parts.push(format!(
            "[handoff] De outras sessões, em {}: {}{more}. Não os retomes sem o utilizador pedir; para retomar: `kf handoff --consume <ficheiro>`.",
            folder.display(),
            names.join(", ")
        ));
    }
    parts.join("\n")
}

pub fn hook(
    stdin_text: &str,
    folder: &Path,
    now: Option<f64>,
    loops_base: Option<&Path>,
    pane: Option<&str>,
) -> (String, Option<PathBuf>) {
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
        return (String::new(), None);
    }
    let sid = data.get("session_id").and_then(Json::as_str);
    let now_i = now.map(|n| n as i64).unwrap_or_else(crate::time::agora);
    let order = loop_state::resume_order(loops_base, now_i, sid);
    let offer = offer(pending(folder, now, MAX_AGE_H), pane, now_i);
    let ctx = [build_context(&offer), order]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if ctx.is_empty() {
        return (String::new(), None);
    }
    let inner = Json::Obj(vec![
        ("hookEventName".into(), Json::Str("SessionStart".into())),
        ("additionalContext".into(), Json::Str(ctx)),
    ]);
    let out = json::dumps(
        &Json::Obj(vec![("hookSpecificOutput".into(), inner)]),
        false,
    );
    (out, offer.own)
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
    let pane = handoff_pane::current_pane(&handoff_pane::process_env());
    let (out, own) = hook(&input, &folder, None, None, pane.as_deref());
    if out.is_empty() {
        return 0;
    }
    let Some(own) = own else {
        println!("{out}");
        return 0;
    };
    let chain = handoff::meta(&own, "chain");
    let mut print = |_: &str| {
        use std::io::Write;
        let mut so = std::io::stdout();
        writeln!(so, "{out}")?;
        so.flush()
    };
    if let Err(e) = handoff::consume(&own, &mut print) {
        eprintln!("aviso: {e}");
    }
    let data = json::parse(&input).unwrap_or(Json::Obj(vec![]));
    if let Some(key) = chain {
        let sid = data.get("session_id").and_then(Json::as_str);
        kf_orq::handoff_policy::remember_chain(&folder, sid, &key);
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

    fn mine(folder: &Path, name: &str, extra: &str) -> PathBuf {
        let p = mk(folder, name, 0);
        fs::write(
            &p,
            format!("---\nformat: 2\nchain: k\npane: P=1\n{extra}---\nObjetivo: body-{name}\n"),
        )
        .unwrap();
        p
    }

    fn go(input: &str, d: &Path, l: &str) -> (String, Option<PathBuf>) {
        hook(input, d, None, Some(&loops(l)), Some("P=1"))
    }

    #[test]
    fn nothing_to_offer_without_recent_handoffs_or_on_resume() {
        let d = dir("none");
        assert_eq!(go(r#"{"source":"clear"}"#, &d, "a").0, "");
        mk(&d, "2026-11-10-pendentes.md", 0);
        mk(&d, "velho.md", 13);
        assert_eq!(go(r#"{"source":"clear"}"#, &d, "a").0, "");
        mine(&d, "a.md", "");
        for s in ["resume", "compact"] {
            assert_eq!(go(&format!("{{\"source\":\"{s}\"}}"), &d, "a").0, "");
        }
        assert_eq!(go("{}", &d.join("nao-existe"), "a").0, "");
    }

    #[test]
    fn own_pane_gets_the_text_and_garbage_input_means_startup() {
        let d = dir("own");
        let p = mine(&d, "a.md", "");
        mk(&d, "x.md", 1);
        for input in [r#"{"source":"clear"}"#, "não-json"] {
            let (out, own) = go(input, &d, "b");
            assert_eq!(own.as_ref(), Some(&p));
            assert!(out.contains("body-a.md") && out.contains("x.md"));
            assert!(out.contains("SessionStart"));
        }
        assert!(p.exists());
    }

    #[test]
    fn other_panes_old_format_and_automatic_are_only_mentioned() {
        let d = dir("others");
        mine(&d, "auto.md", "auto: true\n");
        for i in 0..4 {
            mk(&d, &format!("old{i}.md"), 1);
        }
        let (out, own) = go("{}", &d, "c");
        assert!(own.is_none());
        assert!(out.contains("Não os retomes") && out.contains("(+2)"));
        assert!(!out.contains("body-auto"));
        let p = mine(&d, "b.md", "");
        let (_, own) = hook("{}", &d, None, Some(&loops("c")), Some("P=2"));
        assert!(own.is_none() && p.exists());
    }

    #[test]
    fn a_launch_in_progress_is_left_to_its_own_prompt() {
        let d = dir("launched");
        let now = crate::time::agora();
        mine(&d, "a.md", &format!("launched: {now}\n"));
        assert_eq!(go("{}", &d, "d").0, "");
        mine(&d, "a.md", &format!("launched: {}\n", now - 900));
        assert!(go("{}", &d, "d").1.is_some());
    }
}
