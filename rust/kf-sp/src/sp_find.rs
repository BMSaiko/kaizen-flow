use crate::sp_list::Sp;
use regex::Regex;
use std::path::{Path, PathBuf};

const FRAGMENT_MIN: usize = 6;

fn file_name(r: &str) -> &str {
    r.split('/')
        .rfind(|p| !p.is_empty() && *p != ".")
        .unwrap_or("")
}

fn strip_date(s: &str) -> String {
    Regex::new(r"-\d{4}-\d{2}-\d{2}$")
        .expect("valid regex")
        .replace(s, "")
        .into_owned()
}

fn project_ok(sp: &Sp, project: &str) -> bool {
    if project.is_empty() {
        return true;
    }
    let p = project.replace('\\', "/");
    let p = p.trim_matches('/');
    sp.project == p
        || format!("/{}", sp.path.to_string_lossy().replace('\\', "/"))
            .contains(&format!("/{p}/sp/"))
}

fn fragment<'a>(sps: &[&'a Sp], base: &str) -> Vec<&'a Sp> {
    let dated = Regex::new(r"\d{4}-\d{2}-\d{2}").expect("valid regex");
    if base.chars().count() < FRAGMENT_MIN || base.contains('/') || dated.is_match(base) {
        return Vec::new();
    }
    sps.iter()
        .copied()
        .filter(|s| s.slug.contains(base))
        .collect()
}

pub fn find<'a>(sps: &'a [Sp], r: &str, project: &str) -> Vec<&'a Sp> {
    let name = file_name(r);
    let base = name.strip_suffix(".md").unwrap_or(name);
    let ok: Vec<&Sp> = sps.iter().filter(|s| project_ok(s, project)).collect();
    let exact: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|s| s.slug == r || s.slug == base)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let bare = strip_date(base);
    let matched: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|s| s.slug == bare || (bare == base && strip_date(&s.slug) == base))
        .collect();
    if matched.is_empty() {
        fragment(&ok, base)
    } else {
        matched
    }
}

pub struct Located {
    pub sps: Vec<Sp>,
    pub slug: String,
}

fn resolve_stubs(sps: &mut [Sp]) {
    for sp in sps.iter_mut() {
        if let Some(real) = crate::sp_resolve::stub_real(&sp.path, &sp.status, &sp.slug) {
            if let Some(fresh) =
                crate::sp_resolve::sp_from_file(&real, &sp.slug, &sp.status, &sp.project)
            {
                *sp = fresh;
            } else {
                sp.path = real;
            }
        }
    }
}

fn mtime(path: &Path) -> std::time::SystemTime {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
}

fn merge_central(sps: &mut Vec<Sp>, central: Vec<Sp>) {
    for c in central {
        match sps
            .iter()
            .position(|s| s.slug == c.slug && (s.project == c.project || s.path == c.path))
        {
            None => sps.push(c),
            Some(i) => {
                let existing = &sps[i];
                let ramo_do_slug = !existing.origin.is_empty()
                    && crate::sp_preflight::branch_of_sp(
                        &existing.slug,
                        Some(existing.origin.trim_start_matches('@')),
                    );
                if !ramo_do_slug && mtime(&c.path) > mtime(&existing.path) {
                    sps[i] = c;
                }
            }
        }
    }
}

fn stubs_and_central(mut sps: Vec<Sp>) -> Vec<Sp> {
    resolve_stubs(&mut sps);
    merge_central(&mut sps, crate::sp_resolve::central_sps());
    sps
}

pub fn collect_with_central_avisos(base: &Path, avisos: &mut String) -> Vec<Sp> {
    let sps = crate::sp_locations::list_all(base, avisos);
    stubs_and_central(sps)
}

pub fn collect_local(base: &Path) -> Vec<Sp> {
    let mut avisos = String::new();
    let sps = crate::sp_list::collect(base, true, &mut avisos);
    stubs_and_central(sps)
}

pub fn collect_with_central(base: &Path) -> Vec<Sp> {
    let mut avisos = String::new();
    collect_with_central_avisos(base, &mut avisos)
}

pub fn collect_with_central_cached(base: &Path, cache: &Path) -> Vec<Sp> {
    let mut avisos = String::new();
    let mut sps = crate::sp_locations::list_all(base, &mut avisos);
    resolve_stubs(&mut sps);
    merge_central(&mut sps, crate::sp_resolve::central_sps_cached(cache));
    sps
}

pub fn locate(root: &Path, r: &str) -> Located {
    let sps = collect_with_central(root);
    let slug = crate::sp_resumo::normalize_ref(&sps, r);
    Located { sps, slug }
}

pub fn default_root() -> PathBuf {
    let repo = kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from("."));
    crate::sp_report::sp_root_of(&repo)
}
