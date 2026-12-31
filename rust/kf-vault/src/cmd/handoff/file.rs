use super::verify::has_verify_block;
use crate::cmd::handoff_pane::{err, HandoffError, Res};
use crate::root;
use kf_config as config;
use kf_orq::handoff_policy as policy;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_AGE_DAYS: f64 = 7.0;
pub const DEFAULT_SLUG: &str = "conversa";
pub const CLAIMED_SUFFIX: &str = ".claimed";
pub const FORMAT_V2_LINE: &str = "format: 2";

pub(crate) struct Stamp {
    pub file: String,
    pub iso: String,
    pub human: String,
}

pub(crate) fn local_format(epoch: i64, fmt: &str) -> String {
    Command::new("date")
        .args(["-d", &format!("@{epoch}"), &format!("+{fmt}")])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub(crate) fn stamp(epoch: i64) -> Stamp {
    Stamp {
        file: local_format(epoch, "%Y-%m-%d-%H%M"),
        iso: local_format(epoch, "%Y-%m-%dT%H:%M:%S"),
        human: local_format(epoch, "%Y-%m-%d %H:%M"),
    }
}

pub(crate) fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending && !out.is_empty() {
                out.push('-');
            }
            pending = false;
            out.push(c);
        } else {
            pending = true;
        }
    }
    if out.is_empty() {
        DEFAULT_SLUG.to_string()
    } else {
        out
    }
}

fn is_handoff_file(p: &Path) -> bool {
    match p.extension().and_then(|x| x.to_str()) {
        Some("md") => true,
        Some("claimed") => p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(&format!(".md{CLAIMED_SUFFIX}"))),
        _ => false,
    }
}

pub fn cleanup(folder: &Path, keep: Option<&Path>, max_age_days: f64, now: f64) {
    let cutoff = now - max_age_days * 86400.0;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let keep = keep.and_then(|k| std::fs::canonicalize(k).ok());
    for e in entries.flatten() {
        let p = e.path();
        if !is_handoff_file(&p) {
            continue;
        }
        if let (Some(k), Ok(c)) = (&keep, std::fs::canonicalize(&p)) {
            if *k == c {
                continue;
            }
        }
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let m = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(f64::MAX);
        if m < cutoff {
            let _ = std::fs::remove_file(&p);
        }
    }
}

pub(crate) fn write(
    folder: &Path,
    body: &str,
    slug: &str,
    st: &Stamp,
    loops: &str,
    now: f64,
) -> Res<PathBuf> {
    policy::check_free(body).map_err(HandoffError)?;
    std::fs::create_dir_all(folder).map_err(|e| HandoffError(e.to_string()))?;
    let slug = slugify(slug);
    let path = folder.join(format!("{}-{slug}.md", st.file));
    let head = format!(
        "---\ntype: handoff\ncreated: {}\n{FORMAT_V2_LINE}\n---\n",
        st.iso
    );
    let mut clean = body.replace("\r\n", "\n");
    if !has_verify_block(&clean) {
        clean = format!(
            "{}\n\n## Verify\n- file: {}\n",
            clean.trim_end_matches('\n'),
            folder.display()
        );
    }
    let mut text = format!(
        "{head}# Handoff {} ({slug})\n\n{}\n",
        st.human,
        clean.trim_matches('\n')
    );
    if !loops.is_empty() {
        text.push_str(&format!("\n{loops}\n"));
    }
    std::fs::write(&path, text.as_bytes()).map_err(|e| HandoffError(e.to_string()))?;
    cleanup(folder, Some(&path), MAX_AGE_DAYS, now);
    Ok(path)
}

pub(crate) struct Guard<'a> {
    pub cwd: &'a Path,
    pub session: Option<&'a str>,
    pub epoch: i64,
    pub pane: Option<String>,
}

pub(crate) fn write_guarded(
    folder: &Path,
    body: &str,
    slug: &str,
    loops: &str,
    now: f64,
    guard: &Guard,
    extra: Vec<String>,
) -> Res<(PathBuf, bool)> {
    let key = policy::chain_key(folder, guard.session, &slugify(slug));
    let roots = policy::roots(body, guard.cwd);
    let mut bases = vec![guard.cwd.to_path_buf()];
    bases.extend(roots.iter().cloned());
    let body = &policy::current_paths(body, &bases);
    policy::validate_free(body, Some(&bases), extra).map_err(HandoffError)?;
    let mark = policy::fingerprint(&roots, loops);
    let session = policy::Session {
        id: guard.session,
        now: guard.epoch,
    };
    let verdict =
        policy::evaluate(folder, &key, body, mark.as_deref(), &session).map_err(HandoffError)?;
    let path = write(folder, body, slug, &stamp(guard.epoch), loops, now)?;
    set_meta(&path, "chain", &key)?;
    if let Some(pane) = &guard.pane {
        set_meta(&path, "pane", pane)?;
    }
    if verdict.halted {
        set_meta(&path, "stalled", "true")?;
    }
    policy::commit(folder, &key, &verdict).map_err(HandoffError)?;
    policy::remember_chain(folder, guard.session, &key);
    Ok((path, verdict.halted))
}

pub(crate) fn set_meta(path: &Path, key: &str, value: &str) -> Res<()> {
    let text = std::fs::read_to_string(path).map_err(|e| HandoffError(e.to_string()))?;
    let line = format!("{FORMAT_V2_LINE}\n{key}: {value}");
    std::fs::write(path, text.replacen(FORMAT_V2_LINE, &line, 1))
        .map_err(|e| HandoffError(e.to_string()))
}

pub(crate) fn meta(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    super::discovery::frontmatter_field(&text, key)
}

pub(crate) fn chain_of(path: &Path) -> Option<String> {
    meta(path, "chain")
}

pub(crate) fn mark_launched(path: &Path) -> Res<()> {
    set_meta(path, "launched", &crate::time::agora().to_string())
}

pub fn check(path: &Path) -> Res<PathBuf> {
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str());
    if !is_handoff_file(path) || parent != Some("handoffs") {
        return err(format!(
            "não é um ficheiro de handoff (esperado handoffs/*.md): {}",
            path.display()
        ));
    }
    if !path.is_file() {
        return err(format!("o handoff não existe: {}", path.display()));
    }
    Ok(path.to_path_buf())
}

pub fn claim(path: &Path, iso: &str) -> Res<PathBuf> {
    let path = check(path)?;
    let claimed = PathBuf::from(format!("{}{CLAIMED_SUFFIX}", path.display()));
    std::fs::rename(&path, &claimed)
        .map_err(|e| HandoffError(format!("claim falhou em {}: {e}", path.display())))?;
    let bytes = std::fs::read(&claimed).map_err(|e| HandoffError(e.to_string()))?;
    let mut text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    if let Some(pos) = text.find("\n---\n") {
        text.insert_str(pos + 1, &format!("claimed: {iso}\n"));
        std::fs::write(&claimed, text.as_bytes()).map_err(|e| HandoffError(e.to_string()))?;
    }
    Ok(claimed)
}

pub fn consume(path: &Path, out: &mut dyn FnMut(&str) -> std::io::Result<()>) -> Res<()> {
    let path = check(path)?;
    let epoch = crate::time::agora();
    let claimed = if path.to_string_lossy().ends_with(CLAIMED_SUFFIX) {
        path.clone()
    } else {
        claim(&path, &crate::time::iso_z(epoch))?
    };
    let bytes = std::fs::read(&claimed).map_err(|e| HandoffError(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| HandoffError(e.to_string()))?;
    if let Err(e) = out(&text) {
        let _ = std::fs::rename(&claimed, &path);
        return Err(HandoffError(e.to_string()));
    }
    let report = super::verify::verify(&claimed)?;
    if !report.failures.is_empty() {
        return err(format!(
            "verify falhou ({} de {} asserções): {}",
            report.failures.len(),
            report.checked,
            report.failures.join("; ")
        ));
    }
    std::fs::remove_file(&claimed).map_err(|e| HandoffError(e.to_string()))
}

pub fn default_dir() -> PathBuf {
    let repo = root::vault_root();
    let cfg = config::ler(&repo);
    repo.join(config::sp_root(&cfg)).join("handoffs")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::handoff::now_epoch;
    use crate::cmd::handoff::testutil::*;

    #[test]
    fn write_names_file_with_date_time_slug() {
        let d = dir("name");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "Conversa Livre!",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        assert_eq!(p.file_name().unwrap(), "2026-10-18-0905-conversa-livre.md");
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.starts_with("---\n")
                && text.contains("type: handoff")
                && text.contains("**Próximo passo**")
        );
        assert!(text.contains("# Handoff 2026-10-18 09:05 (conversa-livre)"));
    }

    #[test]
    fn write_empty_slug_uses_default() {
        let d = dir("slug");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        assert_eq!(p.file_name().unwrap(), "2026-10-18-0905-conversa.md");
    }

    #[test]
    fn write_keeps_new_and_recent_files() {
        let d = dir("keep").join("handoffs");
        let a = write(&d, BODY, "a", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let b = write(&d, BODY, "b", &st("2026-10-18-0906"), "", now_epoch()).unwrap();
        assert!(a.exists() && b.exists());
    }

    #[test]
    fn write_cleans_only_old_md() {
        let d = dir("clean").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let (old, fresh, other) = (d.join("velho.md"), d.join("novo.md"), d.join("notas.txt"));
        for f in [&old, &fresh, &other] {
            std::fs::write(f, "x").unwrap();
        }
        set_age(&old, 8);
        set_age(&other, 8);
        write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        assert!(!old.exists() && fresh.exists() && other.exists());
    }

    #[test]
    fn write_rejects_wide_handoff_and_copied_section() {
        let d = dir("lines").join("h");
        let e = |b: &str| write(&d, b, "z", &st("x"), "", now_epoch()).unwrap_err().0;
        assert!(e(&format!("{BODY}{}", "a".repeat(2001))).contains("caracteres"));
        assert!(e("## 3. Objective\nx\n").contains("repete uma secção do SP"));
    }

    #[test]
    fn guarded_write_marks_the_third_idle_session_even_with_new_slugs() {
        let root = dir("guarded");
        let d = root.join("handoffs");
        kf_orq::handoff_policy::git_trim_end(&root, &["init", "-q"]).unwrap();
        let go = |sid: &str, slug: &str, body: &str| {
            let g = Guard {
                cwd: &root,
                session: Some(sid),
                epoch: 1_800_000_000,
                pane: Some("herdr:7".into()),
            };
            write_guarded(&d, body, slug, "", now_epoch(), &g, Vec::new())
        };
        let hand_to = |p: &Path, sid: &str| {
            kf_orq::handoff_policy::remember_chain(&d, Some(sid), &chain_of(p).unwrap());
        };
        let (p, halted) = go("s1", "first", BODY).unwrap();
        assert!(!halted);
        assert_eq!(meta(&p, "pane").as_deref(), Some("herdr:7"));
        hand_to(&p, "s2");
        assert!(go("s2", "renamed", BODY).is_err());
        let split = "Objetivo: a\nPróximo passo: d\nFactos: e\n";
        let (p, halted) = go("s2", "renamed", split).unwrap();
        assert!(!halted);
        hand_to(&p, "s3");
        let (last, halted) = go("s3", "again", BODY).unwrap();
        assert!(halted);
        assert!(std::fs::read_to_string(last)
            .unwrap()
            .contains("stalled: true"));
    }

    #[test]
    fn write_appends_loops_block_outside_limit() {
        let d = dir("loops");
        let p = write(
            &d.join("h"),
            BODY,
            "a",
            &st("x"),
            "## Loops ativos\n- /ronda",
            now_epoch(),
        )
        .unwrap();
        assert!(std::fs::read_to_string(p)
            .unwrap()
            .contains("## Loops ativos"));
    }

    #[test]
    fn loops_block_only_for_own_session() {
        let base = dir("loopstate");
        let now = crate::time::agora();
        crate::loop_state::set_state(
            "ronda",
            now + 3600,
            Some(&base),
            &[
                ("perm", crate::json::Json::Str("SB: commit,merge".into())),
                ("sessao", crate::json::Json::Str("dono".into())),
                ("pid", crate::json::Json::Int(999_999_991)),
            ],
        )
        .unwrap();
        assert_eq!(
            crate::loop_state::handoff_block(Some(&base), now, Some(Some("alheia"))),
            ""
        );
        let own = crate::loop_state::handoff_block(Some(&base), now, Some(Some("dono")));
        assert!(
            own.contains("## Loops ativos")
                && own.contains("/ronda")
                && own.contains("SB: commit,merge")
        );
    }

    #[test]
    fn consume_prints_then_deletes() {
        let d = dir("consume").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let mut seen = Vec::new();
        consume(&p, &mut |t| {
            seen.push((t.to_string(), claimed.exists()));
            Ok(())
        })
        .unwrap();
        assert!(seen[0].0.contains("**Próximo passo**") && seen[0].1);
        assert!(!p.exists() && !claimed.exists());
    }

    #[test]
    fn claim_renames_to_claimed_and_records_timestamp() {
        let d = dir("claim").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = claim(&p, "2026-10-18T09:05:00").unwrap();
        assert_eq!(claimed.file_name().unwrap(), "2026-10-18-0905-z.md.claimed");
        assert!(!p.exists());
        let text = std::fs::read_to_string(&claimed).unwrap();
        assert!(text.contains("claimed: 2026-10-18T09:05:00"));
    }

    #[test]
    fn claim_twice_fails_second() {
        let d = dir("claim2").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        claim(&p, "2026-10-18T09:05:00").unwrap();
        let e = claim(&p, "2026-10-18T09:06:00").unwrap_err();
        assert!(e.0.contains("claim"));
    }

    #[test]
    fn claim_missing_file_fails() {
        let d = dir("claim3").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        assert!(claim(&d.join("handoffs").join("nao.md"), "x").is_err());
    }

    #[test]
    fn consume_claims_prints_verifies_and_deletes() {
        let d = dir("consume2").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let mut seen = Vec::new();
        consume(&p, &mut |t| {
            seen.push(t.to_string());
            Ok(())
        })
        .unwrap();
        assert!(seen[0].contains("**Próximo passo**"));
        assert!(!p.exists() && !claimed.exists());
    }

    #[test]
    fn consume_already_claimed_file_works() {
        let d = dir("consume4").join("handoffs");
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("alvo.md");
        std::fs::write(&target, "x").unwrap();
        let body = format!("{BODY}\n## Verify\n- file: {}\n", target.display());
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = claim(&p, "2026-10-18T090500Z").unwrap();
        let mut seen = Vec::new();
        consume(&claimed, &mut |t| {
            seen.push(t.to_string());
            Ok(())
        })
        .unwrap();
        assert!(seen[0].contains("**Próximo passo**"));
        assert!(!claimed.exists());
    }

    #[test]
    fn consume_verify_failure_keeps_claimed() {
        let d = dir("consume3").join("handoffs");
        let body = format!(
            "{BODY}\n## Verify\n- file: {}\n",
            d.join("nao.md").display()
        );
        let p = write(&d, &body, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let claimed = p.with_extension("md.claimed");
        let r = consume(&p, &mut |_| Ok(())).unwrap_err();
        assert!(r.0.contains("verify"));
        assert!(claimed.exists());
    }

    #[test]
    fn consume_print_failure_keeps_file() {
        let d = dir("boom").join("handoffs");
        let p = write(&d, BODY, "z", &st("2026-10-18-0905"), "", now_epoch()).unwrap();
        let r = consume(&p, &mut |_| Err(std::io::Error::other("sem saída")));
        assert!(r.is_err() && p.exists());
    }

    #[test]
    fn consume_rejects_non_handoff_and_missing() {
        let d = dir("reject");
        let outside = d.join("outros").join("x.md");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, "x").unwrap();
        assert!(check(&outside)
            .unwrap_err()
            .0
            .contains("não é um ficheiro de handoff"));
        assert!(outside.exists());
        assert!(check(&d.join("handoffs").join("nao.md"))
            .unwrap_err()
            .0
            .contains("não existe"));
    }

    #[test]
    fn auto_rejects_missing_or_outside_handoffs() {
        let d = dir("auto");
        assert!(check(&d.join("handoffs").join("nao.md")).is_err());
        let other = d.join("x.md");
        std::fs::write(&other, "x").unwrap();
        assert!(check(&other).is_err());
    }

    #[test]
    fn write_keeps_reversals_with_and_without() {
        let d = dir("rev").join("handoffs");
        let with = write(
            &d,
            "**Objetivo**: a\n**Próximo passo**: c\n**Reversões**: adapter -> trait, razão: v1.0\n",
            "z",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        let text = std::fs::read_to_string(&with).unwrap();
        assert!(text.contains("**Reversões**: adapter -> trait"));
        let without = write(
            &d,
            "**Objetivo**: a\n**Próximo passo**: c\n",
            "y",
            &st("2026-10-18-0906"),
            "",
            now_epoch(),
        )
        .unwrap();
        assert!(!std::fs::read_to_string(&without)
            .unwrap()
            .contains("Reversões"));
    }

    #[test]
    fn write_v2_body_emits_format_2_frontmatter() {
        let d = dir("fmt2");
        let p = write(
            &d.join("handoffs"),
            BODY_V2,
            "z",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("format: 2"));
    }

    #[test]
    fn write_v1_body_is_upgraded_to_v2_with_verify() {
        let d = dir("fmt1");
        let p = write(
            &d.join("handoffs"),
            BODY,
            "z",
            &st("2026-10-18-0905"),
            "",
            now_epoch(),
        )
        .unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("format: 2"));
        assert!(text.contains("## Verify"));
        assert!(text.contains(&format!("- file: {}", d.join("handoffs").display())));
    }
}
