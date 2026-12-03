use crate::frontmatter::parse;
use crate::gates::parse_gates;
use crate::pytext::{splitlines, strip};
use crate::sp_list::{collect, Sp};
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;

const MAX_LINES: usize = 30;
const MAX_FILES: usize = 8;
const MAX_PROGRESS: usize = 3;
const FRAGMENT_MIN: usize = 6;

pub fn section(text: &str, prefix: &str) -> String {
    let head = Regex::new(&format!(r"(?m)^##\s+{}[^\n]*\n", regex::escape(prefix))).unwrap();
    let Some(found) = head.find(text) else { return String::new() };
    let next = Regex::new(r"(?m)^##\s").unwrap();
    let end = next.find_at(text, found.end()).map_or(text.len(), |m| m.start());
    text[found.end()..end].to_string()
}

fn project_ok(sp: &Sp, project: Option<&str>) -> bool {
    let Some(project) = project.filter(|p| !p.is_empty()) else { return true };
    let project = project.replace('\\', "/");
    let project = project.trim_matches('/');
    let posix = sp.path.to_string_lossy().replace('\\', "/");
    sp.project == project || format!("/{posix}").contains(&format!("/{project}/sp/"))
}

fn without_date(slug: &str) -> String {
    Regex::new(r"-\d{4}-\d{2}-\d{2}$").unwrap().replace(slug, "").into_owned()
}

fn fragment<'a>(sps: &[&'a Sp], reference: &str) -> Vec<&'a Sp> {
    let has_date = Regex::new(r"\d{4}-\d{2}-\d{2}").unwrap().is_match(reference);
    if reference.chars().count() < FRAGMENT_MIN || reference.contains('/') || has_date {
        return Vec::new();
    }
    sps.iter().copied().filter(|sp| sp.slug.contains(reference)).collect()
}

fn find<'a>(sps: &'a [Sp], reference: &str, project: Option<&str>) -> Vec<&'a Sp> {
    let name = Path::new(reference).file_name().map_or(reference.to_string(), |n| n.to_string_lossy().into_owned());
    let base = name.strip_suffix(".md").unwrap_or(&name).to_string();
    let ok: Vec<&Sp> = sps.iter().filter(|sp| project_ok(sp, project)).collect();
    let exact: Vec<&Sp> = ok.iter().copied().filter(|sp| sp.slug == reference || sp.slug == base).collect();
    if !exact.is_empty() {
        return exact;
    }
    let undated = without_date(&base);
    let matched: Vec<&Sp> = ok.iter().copied().filter(|sp| sp.slug == undated || (undated == base && without_date(&sp.slug) == base)).collect();
    if !matched.is_empty() {
        return matched;
    }
    fragment(&ok, &base)
}

pub fn estado(root: &Path, reference: &str, project: Option<&str>, git_lines: &[String], behind: u32) -> String {
    let mut warnings = String::new();
    let sps = collect(root, true, &mut warnings);
    let by_path: Vec<&Sp> = if reference.ends_with(".md") {
        let wanted = std::fs::canonicalize(reference).ok();
        sps.iter().filter(|sp| wanted.is_some() && std::fs::canonicalize(&sp.path).ok() == wanted).collect()
    } else {
        Vec::new()
    };
    let found = if by_path.is_empty() { find(&sps, reference, project) } else { by_path };
    if found.len() > 1 {
        let names: Vec<String> = found.iter().map(|s| format!("{} [{}]", s.slug, s.project)).collect();
        return format!("SP ambíguo: {reference} ({}); usar o slug completo ou --project", names.join(", "));
    }
    let Some(target) = found.first().copied() else { return format!("SP não encontrado: {reference}") };
    let text = crate::pytext::universal_newlines(&String::from_utf8_lossy(&std::fs::read(&target.path).unwrap_or_default()));
    let fm = parse(&text).unwrap_or_default();
    let done: HashSet<&str> = sps.iter().filter(|s| s.status == "Done").map(|s| s.slug.as_str()).collect();
    let unmet: Vec<&str> = target.depends_on.iter().map(String::as_str).filter(|d| !done.contains(d)).collect();

    let criteria = Regex::new(r"(?m)^- \[([ xX])\]").unwrap();
    let checked = criteria.captures_iter(&section(&text, "4.")).filter(|c| c[1].eq_ignore_ascii_case("x")).count();
    let total = criteria.captures_iter(&section(&text, "4.")).count();
    let step_re = Regex::new(r"(?m)^\d+\.\s+(.*)").unwrap();
    let steps: Vec<String> = step_re.captures_iter(&section(&text, "7.")).map(|c| c[1].to_string()).collect();
    let progress_all: Vec<String> = splitlines(&section(&text, "Progresso")).into_iter().filter(|l| !strip(l).is_empty()).map(str::to_string).collect();
    let progress = &progress_all[progress_all.len().saturating_sub(MAX_PROGRESS)..];
    let branch = git_lines.first().map_or("?", String::as_str);
    let files: &[String] = if git_lines.is_empty() { &[] } else { &git_lines[1..] };

    let children = sps.iter().filter(|s| s.parent == target.slug && s.project == target.project).count();
    let deps = if unmet.is_empty() {
        (if target.depends_on.is_empty() { "-" } else { "ok" }).to_string()
    } else {
        format!("por cumprir {}", unmet.join(", "))
    };
    let mut out = vec![
        format!("{} · {} · {} · {} · modo {}", target.slug, target.status, target.priority, target.project, fm.get("modo").unwrap_or("-")),
        format!("parent: {} · dependências: {deps}", if target.parent.is_empty() { "-" } else { &target.parent }),
        format!(
            "critérios: {checked}/{total} · gates: {} · michi: {}",
            parse_gates(&text).len(),
            Some(fm.texto("michi_modelo")).filter(|m| !m.is_empty()).unwrap_or("default")
        ),
        format!("passos ({}): {}", steps.len(), steps.iter().take(6).map(|s| s.trim_end_matches('.')).collect::<Vec<_>>().join(" | ")),
    ];
    if strip(fm.texto("spike")) == "incerto" {
        out.push(format!("spike: incerto · max_requests {} · fase 2b antes do DP", fm.get("max_requests").unwrap_or("15")));
    }
    if children > 0 {
        out.push(format!("filhos: {children} filhos"));
    }
    if fm.texto("kind") == "program" {
        let exec = fm.texto("execucao");
        out.push(if exec.is_empty() { "execução: por escolher · perguntar sequencial/paralelo".to_string() } else { format!("execução: {exec}") });
    }
    if !progress.is_empty() {
        out.push("progresso:".to_string());
        out.extend(progress.iter().map(|l| format!("  {}", strip(l))));
    }
    if behind > 0 {
        out.push(format!("⚠ ramo {behind} commits atrás de master: git merge master antes de criar SP"));
    }
    out.push(format!("git: {branch} · {} alterados", files.len()));
    out.extend(files.iter().take(MAX_FILES).map(|l| format!("  {l}")));
    if files.len() > MAX_FILES {
        out.push(format!("  … +{}", files.len() - MAX_FILES));
    }
    out.truncate(MAX_LINES);
    out.join("\n")
}
