use crate::sp_close::{changed_paths, front_value};
use kf_sp::sp_list::Sp;
use regex::Regex;
use std::path::Path;
use std::process::Command;

pub const REQUIRED_SINCE: &str = "2026-12-28";
const PR_FILE_PAGE: usize = 100;
const DOC_EXTENSIONS: [&str; 7] = ["md", "txt", "png", "jpg", "jpeg", "gif", "svg"];
const AGENT_FILES: [&str; 3] = ["AGENTS.md", "CLAUDE.md", "SKILL.md"];

fn is_doc(path: &str) -> bool {
    let p = Path::new(path);
    let agent_text = p.components().any(|c| c.as_os_str() == "skills")
        || p.file_name()
            .is_some_and(|n| AGENT_FILES.iter().any(|a| n == *a));
    !agent_text
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| DOC_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn git_lines(dir: &Path, args: &[&str]) -> Option<Vec<String>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    })
}

fn local_files(dir: &Path) -> Vec<String> {
    let mut files = changed_paths(dir);
    let branch = ["origin/HEAD", "main", "master"]
        .iter()
        .find_map(|base| git_lines(dir, &["diff", "--name-only", &format!("{base}...HEAD")]));
    files.extend(branch.unwrap_or_default());
    files
}

fn pr_files(json: &str) -> Vec<String> {
    let files: Vec<String> = serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("files").and_then(|f| f.as_array()).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|f| f.get("path").and_then(|p| p.as_str()).map(str::to_string))
        .collect();
    if files.len() >= PR_FILE_PAGE {
        Vec::new()
    } else {
        files
    }
}

pub fn docs_only(files: &[String]) -> bool {
    !files.is_empty() && files.iter().all(|f| is_doc(f))
}

pub fn has_verify_table(text: &str) -> bool {
    let table = Regex::new(r"(?m)^\|[ \t:|-]*---[ \t:|-]*\r?\n\|.*[^ \t|\r-].*$")
        .expect("fixed regex is valid");
    table.is_match(text) && text.to_lowercase().contains("dogfood")
}

pub fn has_e2e_gate(text: &str) -> bool {
    let head = text.split("\n---").next().unwrap_or_default();
    let marked = Regex::new(r"(?m)^[ \t]+e2e:[ \t]*true[ \t]*\r?$").expect("fixed regex is valid");
    let named = Regex::new(r"(?im)^[ \t]*-[ \t]*cmd:.*(\be2e\b|playwright|cypress)")
        .expect("fixed regex is valid");
    marked.is_match(head) || named.is_match(head)
}

fn recorded_table(sp: &Sp) -> bool {
    kf_sp::sp_proof::verify_path(&sp.path)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|t| has_verify_table(&t))
}

pub fn blockers(
    commit_dir: &Path,
    sp: &Sp,
    text: &str,
    view: impl Fn(&str) -> Result<String, String>,
) -> Vec<String> {
    if front_value(text, "kind") == "program" || front_value(text, "date").as_str() < REQUIRED_SINCE
    {
        return Vec::new();
    }
    let files = match crate::sp_close::pr_url(text) {
        Some(url) => view(&url).map(|j| pr_files(&j)).unwrap_or_default(),
        None => {
            let repo = kf_wt::gates_repo::gates_repo_for_sp(&sp.path);
            local_files(repo.as_deref().unwrap_or(commit_dir))
        }
    };
    if docs_only(&files) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if !recorded_table(sp) {
        out.push(format!(
            "FALTA: sem tabela de verify com dogfood; correr /verify e registar com: kf sp-prova {}-verify --arquivo <tabela.md>",
            sp.slug
        ));
    }
    let reason = front_value(text, "sem_e2e");
    if !has_e2e_gate(text) && reason.trim().is_empty() {
        out.push(
            "FALTA: sem gate e2e; marcar um gate com 'e2e: true' ou escrever 'sem_e2e: <motivo>' no frontmatter".to_string(),
        );
    }
    out
}
