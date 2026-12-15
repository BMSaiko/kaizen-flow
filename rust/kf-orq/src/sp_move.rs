use crate::hooks;
use kf_engine::{frontmatter_lines, rewrite_fields, splitlines_keep};
use kf_sp::encadeamento::{civil_de_dias, relocate};
use kf_sp::pyargs::{parse as parse_args, Opt, AJUDA};
use kf_sp::sp_list::{build_tree, Sp};
use kf_sp::sp_report::{common_dir, find, git_line, git_out, repo_root, sp_root_of};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const USAGE: &str = "usage: kf sp-move [-h] [--slug SLUG_OPT] [--project PROJECT] [--next] [--start] [--tipo {sp,dr,dp}] [slug] [dest]\n";

type Res<T> = Result<T, String>;

pub struct Env {
    pub root: PathBuf,
    pub repo: PathBuf,
}

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed regex is valid")
}

fn dest_folder(dest: &str) -> Option<&'static str> {
    match dest.to_lowercase().as_str() {
        "todo" => Some("TODO"),
        "doing" => Some("Doing"),
        "done" => Some("Done"),
        _ => None,
    }
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_de_dias(secs.div_euclid(86400));
    let rest = secs.rem_euclid(86400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub fn all_sps(root: &Path) -> Vec<Sp> {
    kf_sp::sp_find::collect_with_central(root)
}

fn agent_enabled(repo: &Path) -> bool {
    repo.join("scripts").join("sb-agent.py").is_file()
}

fn same_path(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf())
        == std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf())
}

fn main_root(cwd: &Path) -> Option<PathBuf> {
    common_dir(cwd).and_then(|d| d.parent().map(Path::to_path_buf))
}

pub fn current_agent(cwd: &Path) -> Option<String> {
    let branch = git_line(cwd, &["symbolic-ref", "--short", "-q", "HEAD"]);
    let name = branch.strip_prefix("agent/")?.to_string();
    let top = PathBuf::from(git_line(cwd, &["rev-parse", "--show-toplevel"]));
    let main = main_root(cwd)?;
    if same_path(&top, &main) {
        return None;
    }
    Some(name)
}

fn claim_path(cwd: &Path, slug: &str) -> Res<PathBuf> {
    if !rx(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").is_match(slug) {
        return Err(format!("slug inválido '{slug}'"));
    }
    let dir = common_dir(cwd)
        .ok_or("git: sem repositório")?
        .join("sb-claims");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{slug}.lock")))
}

fn claim_owner(path: &Path) -> Res<String> {
    let owner = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .trim()
        .to_string();
    if owner.is_empty() {
        return Err(format!(
            "claim corrompido (vazio): apagar {} à mão",
            path.display()
        ));
    }
    Ok(owner)
}

fn claim_publish(path: &Path, slug: &str, agent: &str) -> Res<()> {
    let tmp = path.with_file_name(format!(
        "{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&tmp, format!("{agent}\n")).map_err(|e| e.to_string())?;
    let linked = std::fs::hard_link(&tmp, path);
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let owner = claim_owner(path)?;
            if owner == agent {
                Ok(())
            } else {
                Err(format!("SP '{slug}' já reclamado por '{owner}'"))
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

fn require_claim(cwd: &Path, slug: &str) -> Res<()> {
    let Some(agent) = current_agent(cwd) else {
        return Ok(());
    };
    let path = claim_path(cwd, slug)?;
    if !path.exists() {
        return claim_publish(&path, slug, &agent);
    }
    let owner = claim_owner(&path)?;
    if owner != agent {
        return Err(format!("SP '{slug}' já reclamado por '{owner}'"));
    }
    Ok(())
}

fn release_claim(cwd: &Path, slug: &str, agent: &str) -> Res<()> {
    let path = claim_path(cwd, slug)?;
    if !path.exists() {
        return Ok(());
    }
    let owner = claim_owner(&path)?;
    if owner != agent {
        return Err(format!("SP '{slug}' pertence a '{owner}', não a '{agent}'"));
    }
    std::fs::remove_file(&path).map_err(|e| e.to_string())
}

fn agent_claim(env: &Env, slug: &str, target: &str) -> Res<()> {
    if !agent_enabled(&env.repo) {
        return Ok(());
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    match (current_agent(&cwd), target) {
        (Some(_), "Doing") => require_claim(&cwd, slug),
        (Some(agent), "Done") => {
            let _ = release_claim(&cwd, slug, &agent);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn resolve(root: &Path, slug: &str, target: &str, project: Option<&str>) -> Res<(Sp, Vec<Sp>)> {
    let mut matches: Vec<Sp> = all_sps(root)
        .into_iter()
        .filter(|s| s.slug == slug)
        .collect();
    if let Some(p) = project.filter(|p| !p.is_empty()) {
        matches.retain(|s| s.project == p);
    }
    if matches.is_empty() {
        return Err(format!(
            "SP '{slug}' não encontrado; ver scripts/sp-list.py"
        ));
    }
    let mut dups = Vec::new();
    let mut projects: Vec<&str> = matches.iter().map(|s| s.project.as_str()).collect();
    projects.sort_unstable();
    projects.dedup();
    if target == "Done" && projects.len() == 1 && matches.len() > 1 {
        dups = matches
            .iter()
            .filter(|s| s.status == "TODO")
            .cloned()
            .collect();
        if dups.len() < matches.len() {
            matches.retain(|s| s.status != "TODO");
        }
    }
    if matches.len() > 1 {
        let opts: Vec<String> = matches
            .iter()
            .map(|s| format!("{} ({})", s.project, s.status))
            .collect();
        return Err(format!(
            "SP '{slug}' ambíguo: {}; usar --project",
            opts.join(", ")
        ));
    }
    Ok((matches.remove(0), dups))
}

fn remove_dups(sp: &Sp, dups: &[Sp]) -> Res<()> {
    for d in dups {
        if d.path != sp.path && d.path.exists() {
            let dup = PathBuf::from(format!("{}.dup", d.path.display()));
            relocate(&d.path, &dup)?;
            std::fs::remove_file(&dup).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn move_proofs(sp: &Sp, dst: &Path) -> Res<usize> {
    let src_dir = sp.path.parent().unwrap_or(Path::new(".")).join("proofs");
    if !src_dir.is_dir() {
        return Ok(0);
    }
    let prefix = format!("{}-", sp.slug);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&src_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&prefix))
        })
        .collect();
    files.sort();
    let out_dir = dst.parent().unwrap_or(Path::new(".")).join("proofs");
    for f in &files {
        relocate(f, &out_dir.join(f.file_name().unwrap_or_default()))?;
    }
    if std::fs::read_dir(&src_dir)
        .map_err(|e| e.to_string())?
        .next()
        .is_none()
    {
        let _ = std::fs::remove_dir(&src_dir);
    }
    Ok(files.len())
}

fn record_metrics(env: &Env, dst: &Path) -> String {
    match Command::new(kf_bin())
        .arg("sp-metricas")
        .arg(dst)
        .current_dir(&env.repo)
        .output()
    {
        Ok(o) if o.status.success() => {
            if String::from_utf8_lossy(&o.stdout).contains("ignorado") {
                String::new()
            } else {
                " (+métricas)".to_string()
            }
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            format!(
                " (métricas falharam: {})",
                err.trim().lines().last().unwrap_or("")
            )
        }
        Err(e) => format!(" (métricas falharam: {e})"),
    }
}

pub fn sync_program_ready(root: &Path, child_path: &Path) -> Res<Option<(Option<Sp>, String)>> {
    let child_path = std::fs::canonicalize(child_path).unwrap_or_else(|_| child_path.to_path_buf());
    let sps = all_sps(root);
    let Some(child) = sps
        .iter()
        .find(|s| std::fs::canonicalize(&s.path).unwrap_or_else(|_| s.path.clone()) == child_path)
    else {
        return Ok(None);
    };
    if child.parent.is_empty() {
        return Ok(None);
    }
    let Some(mother_idx) = sps
        .iter()
        .position(|s| s.project == child.project && s.slug == child.parent)
    else {
        return Err(format!(
            "SP-mãe '{}' não encontrado em {}",
            child.parent, child.project
        ));
    };
    let mother = &sps[mother_idx];
    let raw = String::from_utf8(std::fs::read(&mother.path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = splitlines_keep(&raw)
        .into_iter()
        .map(String::from)
        .collect();
    let marker = format!("- slug: {}", child.slug);
    let item = lines
        .iter()
        .position(|l| l.trim_end_matches(['\r', '\n']).trim() == marker);
    if let Some(item) = item {
        for line in lines.iter_mut().skip(item + 1) {
            if line.trim_start().starts_with("- ") || !line.starts_with(' ') {
                break;
            }
            if line.trim().starts_with("state:") {
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                *line = format!("{indent}state: {}{eol}", child.status);
                break;
            }
        }
    }
    std::fs::write(&mother.path, lines.concat()).map_err(|e| e.to_string())?;
    let (groups, _) = build_tree(&sps);
    let kids = groups
        .iter()
        .find(|(m, _)| *m == mother_idx)
        .map(|(_, k)| k.clone())
        .unwrap_or_default();
    if !kids.is_empty()
        && kids.iter().all(|(i, _)| sps[*i].status == "Done")
        && mother.status != "Done"
    {
        return Ok(Some((
            None,
            format!(
                "programa completo: {}; fechar com: kf sp-move --project {} {} done",
                mother.slug, mother.project, mother.slug
            ),
        )));
    }
    let todo: Vec<&(usize, Vec<String>)> = kids
        .iter()
        .filter(|(i, _)| sps[*i].status == "TODO")
        .collect();
    if let Some((i, _)) = todo.iter().find(|(_, unmet)| unmet.is_empty()) {
        let ready = sps[*i].clone();
        let line = format!("próximo elegível: {}", ready.slug);
        return Ok(Some((Some(ready), line)));
    }
    let waiting: Vec<String> = todo
        .iter()
        .map(|(i, unmet)| format!("{} aguarda: {}", sps[*i].slug, unmet.join(", ")))
        .collect();
    let line = if waiting.is_empty() {
        "próximo elegível: nenhum".to_string()
    } else {
        format!("próximo elegível: nenhum ({})", waiting.join(", "))
    };
    Ok(Some((None, line)))
}

pub fn move_sp(env: &Env, slug: &str, dest: &str, project: Option<&str>) -> Res<String> {
    let Some(target) = dest_folder(dest) else {
        return Err(format!("destino inválido '{dest}' (todo|doing|done)"));
    };
    let (sp, dups) = resolve(&env.root, slug, target, project)?;
    remove_dups(&sp, &dups)?;
    if sp.status == target {
        return Ok(format!(
            "{slug}: já está em {target} ({})",
            sp.path.display()
        ));
    }
    if target == "Doing" {
        agent_claim(env, slug, target)?;
    }
    let sp_dir = sp
        .path
        .parent()
        .and_then(Path::parent)
        .ok_or("caminho do SP sem pasta 'sp'")?;
    let dst = sp_dir
        .join(target)
        .join(sp.path.file_name().unwrap_or_default());
    let mut fields = Map::new();
    fields.insert("status".into(), Value::String(target.into()));
    fields.insert("updated".into(), Value::String(now_iso()));
    let new_raw = rewrite_fields(
        &std::fs::read(&sp.path).map_err(|e| e.to_string())?,
        &fields,
    )?;
    if dst.exists() {
        return Err(format!(
            "destino já ocupado por outro ficheiro: {}",
            dst.display()
        ));
    }
    let mut ctx: Vec<(String, String)> = vec![
        ("slug".into(), slug.into()),
        ("project".into(), sp.project.clone()),
        ("de".into(), sp.status.clone()),
        ("para".into(), target.into()),
        ("path".into(), sp.path.display().to_string()),
    ];
    hooks::fire("sp.moved", &ctx, &env.repo, "pre").map_err(|b| b.0)?;
    relocate(&sp.path, &dst)?;
    std::fs::write(&dst, new_raw).map_err(|e| e.to_string())?;
    let proofs = move_proofs(&sp, &dst)?;
    if !sp.parent.is_empty() {
        let _ = sync_program_ready(&env.root, &dst);
    }
    if target == "Done" {
        agent_claim(env, slug, target)?;
    }
    let mut extra = if proofs > 0 {
        format!(" (+{proofs} provas)")
    } else {
        String::new()
    };
    if target == "Done" {
        extra.push_str(&record_metrics(env, &dst));
    }
    ctx[4].1 = dst.display().to_string();
    let warnings: String = hooks::fire("sp.moved", &ctx, &env.repo, "post")
        .unwrap_or_default()
        .iter()
        .map(|w| format!("\naviso: {w}"))
        .collect();
    Ok(format!(
        "{slug}: {} → {target} ({}){extra}{warnings}",
        sp.status,
        dst.display()
    ))
}

fn find_exact(root: &Path, slug: &str, project: &str) -> Res<Sp> {
    all_sps(root)
        .into_iter()
        .find(|s| s.slug == slug && s.project == project)
        .ok_or_else(|| format!("SP '{slug}' não encontrado"))
}

pub fn advance(env: &Env, slug: &str, project: Option<&str>) -> Res<String> {
    let proj = project.unwrap_or("");
    let matches = |s: &Sp| s.slug == slug && (proj.is_empty() || s.project == proj);
    let sps = all_sps(&env.root);
    if let Some(kid) = sps.iter().find(|s| matches(s)) {
        if !kid.parent.is_empty()
            && !sps
                .iter()
                .any(|s| s.project == kid.project && s.slug == kid.parent)
        {
            return Err(format!(
                "SP-mãe '{}' não encontrado em {}; nada foi movido",
                kid.parent, kid.project
            ));
        }
    }
    let mut out = vec![move_sp(env, slug, "done", project)?];
    let sps = all_sps(&env.root);
    let child = sps
        .iter()
        .find(|s| matches(s))
        .ok_or_else(|| format!("SP '{slug}' não encontrado"))?
        .clone();
    if child.parent.is_empty() {
        return Ok(out.join("\n"));
    }
    let (ready, line) = match sync_program_ready(&env.root, &child.path)? {
        Some(r) => r,
        None => return Ok(out.join("\n")),
    };
    let doing: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.project == child.project && s.parent == child.parent && s.status == "Doing")
        .collect();
    match (ready, doing.first()) {
        (Some(r), Some(d)) => out.push(format!(
            "próximo elegível: {}, não aberto: {} já está em Doing",
            r.slug, d.slug
        )),
        (Some(r), None) => {
            out.push(move_sp(env, &r.slug, "doing", Some(&child.project))?);
            let opened = find_exact(&env.root, &r.slug, &child.project)?;
            let _ = sync_program_ready(&env.root, &opened.path)?;
            out.push(format!("/michi {}", opened.path.display()));
        }
        (None, _) => out.push(line),
    }
    Ok(out.join("\n"))
}

fn chain_of(sps: &[Sp], kid: &Sp) -> Vec<Sp> {
    let mut chain = vec![kid.clone()];
    let mut seen = vec![kid.slug.clone()];
    let mut cur = kid.clone();
    while !cur.parent.is_empty() && !seen.contains(&cur.parent) {
        let Some(next) = sps
            .iter()
            .find(|s| s.project == kid.project && s.slug == cur.parent)
            .cloned()
        else {
            break;
        };
        seen.push(next.slug.clone());
        chain.push(next.clone());
        cur = next;
    }
    chain
}

pub fn start(env: &Env, slug: &str, project: Option<&str>) -> Res<String> {
    let proj = project.unwrap_or("");
    let sps = all_sps(&env.root);
    let Some(kid) = sps
        .iter()
        .find(|s| s.slug == slug && (proj.is_empty() || s.project == proj))
        .cloned()
    else {
        return move_sp(env, slug, "doing", project);
    };
    let chain = chain_of(&sps, &kid);
    let mut out = Vec::new();
    for sp in chain.iter().rev() {
        if sp.status == "TODO" || sp.slug == kid.slug && sp.project == kid.project {
            out.push(move_sp(env, &sp.slug, "doing", Some(&sp.project))?);
        }
    }
    if !kid.parent.is_empty() {
        let opened = find_exact(&env.root, slug, &kid.project)?;
        let _ = sync_program_ready(&env.root, &opened.path)?;
    }
    Ok(out.join("\n"))
}

pub fn close_warnings(root: &Path, slug: &str, project: &str) -> Vec<String> {
    let sps = all_sps(root);
    let found = find(&sps, slug, project);
    if found.len() != 1 {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(&found[0].path) else {
        return Vec::new();
    };
    let head = text.split("\n---").next().unwrap_or("");
    let block = rx(r"(?m)^gates:\s*$").is_match(head);
    let inline = frontmatter_lines(&text).iter().any(|l| {
        l.strip_prefix("gates:")
            .is_some_and(|r| !r.trim().is_empty())
    });
    let mut missing = Vec::new();
    if !block && !inline {
        missing.push("`gates:` executáveis no frontmatter");
    }
    if !rx(r"(?m)^## Decisões\s*$").is_match(&text) {
        missing.push("`## Decisões` (o grill registado)");
    }
    missing
        .into_iter()
        .map(|x| format!("aviso: o sp-fechar vai exigir {x}"))
        .collect()
}

pub fn diff_warning(root: &Path, slug: &str, project: &str) -> Vec<String> {
    let sps = all_sps(root);
    let found = find(&sps, slug, project);
    if found.len() != 1 {
        return Vec::new();
    }
    let path = found[0].path.clone();
    let parent = path.parent().unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if git_out(parent, &["rev-parse", "--is-inside-work-tree"]).is_none() {
        return Vec::new();
    }
    let status = Command::new("git")
        .arg("-C")
        .arg(parent)
        .args(["diff", "--quiet", "HEAD", "--", &name])
        .output();
    if status.ok().and_then(|o| o.status.code()) != Some(1) {
        return Vec::new();
    }
    let rel = path
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().into_owned());
    vec![format!(
        "aviso: o SP {rel} tem alterações por commitar; a worktree do michi nasce do HEAD e herda-o vazio: git add \"{rel}\" && git commit -m 'vault: SP {slug}'"
    )]
}

fn kf_bin() -> PathBuf {
    std::env::var("KF_BIN")
        .ok()
        .filter(|b| !b.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("kf"))
}

fn agent_name(slug: &str) -> Option<String> {
    let n = rx(r"[^a-z0-9-]+")
        .replace_all(&slug.to_lowercase(), "-")
        .trim_matches('-')
        .chars()
        .take(31)
        .collect::<String>();
    let n = n.trim_end_matches('-').to_string();
    rx(r"^[a-z0-9][a-z0-9-]{0,30}$").is_match(&n).then_some(n)
}

fn worktree_of(repo: &Path, slug: &str) -> (Option<PathBuf>, bool) {
    if !agent_enabled(repo) {
        return (None, false);
    }
    let Some(main) = main_root(repo) else {
        return (None, false);
    };
    if !same_path(&main, repo) {
        return (None, false);
    }
    let Some(name) = agent_name(slug) else {
        return (None, false);
    };
    let listing = git_out(repo, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let mut current: Option<String> = None;
    let want = format!("refs/heads/agent/{name}");
    for line in listing.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            current = Some(p.to_string());
        } else if line.strip_prefix("branch ") == Some(want.as_str()) {
            return (current.map(PathBuf::from), true);
        }
    }
    (None, true)
}

fn ensure_worktree(repo: &Path, slug: &str) -> Res<PathBuf> {
    let out = Command::new(kf_bin())
        .args(["sb-worktree", "ensure", slug, "--repo"])
        .arg(repo)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        };
        return Err(if msg.is_empty() {
            "kf sb-worktree ensure falhou".to_string()
        } else {
            msg
        });
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

fn carry_uncommitted(env: &Env, wt: &Path, slug: &str) {
    let sps = all_sps(&env.root);
    let Some(s) = sps.iter().find(|s| s.slug == slug) else {
        return;
    };
    let src = std::fs::canonicalize(&s.path).unwrap_or_else(|_| s.path.clone());
    let repo = std::fs::canonicalize(&env.repo).unwrap_or_else(|_| env.repo.clone());
    let Ok(rel) = src.strip_prefix(&repo) else {
        return;
    };
    let tracked = Command::new("git")
        .arg("-C")
        .arg(&env.repo)
        .args(["ls-files", "--error-unmatch"])
        .arg(rel)
        .output()
        .is_ok_and(|o| o.status.success());
    let dst = wt.join(rel);
    if tracked || dst.exists() {
        return;
    }
    if let Some(p) = dst.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if let Ok(data) = std::fs::read(&src) {
        if std::fs::write(&dst, &data).is_ok()
            && std::fs::read(&dst).ok().as_deref() == Some(&data[..])
        {
            let _ = std::fs::remove_file(&src);
        }
    }
}

fn redirect(env: &Env, slug: &str, args: &[String]) -> Option<i32> {
    let (mut wt, principal) = worktree_of(&env.repo, slug);
    if wt.is_none() && principal && all_sps(&env.root).iter().any(|s| s.slug == slug) {
        match ensure_worktree(&env.repo, slug) {
            Ok(p) => wt = Some(p),
            Err(e) => {
                eprintln!("erro: não foi possível criar a worktree de '{slug}': {e}");
                return Some(2);
            }
        }
    }
    let wt = wt?;
    if principal {
        carry_uncommitted(env, &wt, slug);
    }
    let status = Command::new(kf_bin())
        .arg("sp-move")
        .args(args)
        .current_dir(&wt)
        .status()
        .ok()?;
    Some(status.code().unwrap_or(1))
}

fn collect_local(root: &Path) -> Vec<Sp> {
    kf_sp::sp_find::collect_local(root)
}

fn state_map(root: &Path) -> HashMap<String, (PathBuf, String)> {
    collect_local(root)
        .into_iter()
        .map(|s| {
            (
                s.slug.clone(),
                (std::fs::canonicalize(&s.path).unwrap_or(s.path), s.status),
            )
        })
        .collect()
}

fn git_ok(repo: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

struct SpSnap {
    path: PathBuf,
    bytes: Vec<u8>,
    proofs: Vec<(PathBuf, Vec<u8>)>,
}

fn snapshot_chain(root: &Path, slug: &str) -> Vec<SpSnap> {
    let sps = collect_local(root);
    let Some(kid) = sps.iter().find(|s| s.slug == slug).cloned() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sp in chain_of(&sps, &kid) {
        let Ok(bytes) = std::fs::read(&sp.path) else {
            continue;
        };
        let path = std::fs::canonicalize(&sp.path).unwrap_or_else(|_| sp.path.clone());
        let mut proofs = Vec::new();
        if let Some(dir) = sp.path.parent() {
            let proofs_dir = dir.join("proofs");
            let prefix = format!("{}-", sp.slug);
            if let Ok(rd) = std::fs::read_dir(&proofs_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(&prefix))
                    {
                        if let Ok(b) = std::fs::read(&p) {
                            proofs.push((p, b));
                        }
                    }
                }
            }
        }
        out.push(SpSnap {
            path,
            bytes,
            proofs,
        });
    }
    out
}

fn rollback(snaps: &[SpSnap], moved: &[(&PathBuf, &PathBuf)]) {
    for s in snaps {
        if let Some((_, new)) = moved.iter().find(|(o, _)| *o == &s.path) {
            let _ = std::fs::remove_file(new);
            let dst_dir = new.parent().unwrap_or(Path::new(".")).join("proofs");
            for (old, _) in &s.proofs {
                let cur = dst_dir.join(old.file_name().unwrap_or_default());
                let _ = std::fs::remove_file(cur);
            }
        }
        if let Some(parent) = s.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&s.path, &s.bytes);
        for (old, bytes) in &s.proofs {
            if let Some(parent) = old.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(old, bytes);
        }
    }
}

fn unstage(repo: &Path, paths: &[String]) {
    if paths.is_empty() {
        return;
    }
    let mut args: Vec<&str> = vec!["reset", "-q", "--"];
    args.extend(paths.iter().map(String::as_str));
    let _ = Command::new("git").arg("-C").arg(repo).args(&args).output();
}

fn doing_in_master(env: &Env, slug: &str, args: &[String]) -> Option<i32> {
    if !args.iter().any(|a| a == "--start") || !worktree_of(&env.repo, slug).1 {
        return None;
    }
    let before = state_map(&env.root);
    if before.get(slug).map(|(_, s)| s.as_str()) != Some("TODO") {
        return None;
    }
    let snapshot = snapshot_chain(&env.root, slug);
    let moved_result = start(env, slug, None);
    let after = state_map(&env.root);
    let base = std::fs::canonicalize(&env.repo).unwrap_or_else(|_| env.repo.clone());
    let moved: Vec<(&PathBuf, &PathBuf)> = before
        .iter()
        .filter_map(|(k, (old, _))| {
            after
                .get(k)
                .filter(|(n, _)| n != old)
                .map(|(n, _)| (old, n))
        })
        .collect();
    if let Err(e) = moved_result {
        rollback(&snapshot, &moved);
        eprintln!(
            "erro: não foi possível mover '{slug}' para Doing em master: {e}; SP revertido para o estado anterior"
        );
        return Some(2);
    }
    let rel = |p: &Path| {
        p.strip_prefix(&base)
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
    };
    let mut news: Vec<String> = moved.iter().filter_map(|(_, n)| rel(n)).collect();
    news.sort();
    let mut all: Vec<String> = news
        .iter()
        .cloned()
        .chain(
            moved
                .iter()
                .filter_map(|(o, _)| rel(o))
                .filter(|p| git_ok(&env.repo, &["cat-file", "-e", &format!("HEAD:{p}")])),
        )
        .collect();
    all.sort();
    all.dedup();
    let mut committed = false;
    if !news.is_empty() {
        let msg = format!("vault: SP {slug} para Doing");
        let mut add: Vec<&str> = vec!["add", "-A", "--"];
        add.extend(news.iter().map(String::as_str));
        let mut commit: Vec<&str> = vec!["commit", "-q", "-m", &msg, "--"];
        commit.extend(all.iter().map(String::as_str));
        if !(git_ok(&env.repo, &add) && git_ok(&env.repo, &commit)) {
            unstage(&env.repo, &all);
            rollback(&snapshot, &moved);
            eprintln!(
                "erro: commit do SP '{slug}' em Doing falhou em master; SP revertido para TODO; worktree não criada. Passo seguinte: criar a worktree primeiro (kf sb-worktree ensure {slug}) ou mover o SP para lá"
            );
            return Some(2);
        }
        committed = true;
    }
    if !committed {
        return None;
    }
    let push = Command::new("git")
        .arg("-C")
        .arg(&env.repo)
        .args(["push", "-q"])
        .output();
    match push {
        Ok(o) if o.status.success() => None,
        Ok(o) => {
            let err: String = String::from_utf8_lossy(&o.stderr)
                .trim()
                .chars()
                .take(200)
                .collect();
            eprintln!("erro: push do SP '{slug}' em Doing falhou ({err}); commit local em master; worktree não criada");
            Some(2)
        }
        Err(e) => {
            eprintln!("erro: push do SP '{slug}' em Doing falhou ({e}); commit local em master; worktree não criada");
            Some(2)
        }
    }
}

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-move: error: {msg}\n"),
        2,
    )
}

fn normalize(sps: &[Sp], reference: &str) -> String {
    kf_sp::sp_resumo::normalize_ref(sps, reference)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "slug",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "next",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "start",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "tipo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug", "dest"], 0, 2) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return usage_error(&e),
    };
    let tipo = a.get("tipo").unwrap_or("sp");
    if !["sp", "dr", "dp"].contains(&tipo) {
        return usage_error(&format!(
            "argument --tipo: invalid choice: '{tipo}' (choose from 'sp', 'dr', 'dp')"
        ));
    }
    let (start_flag, next_flag) = (a.flag("start"), a.flag("next"));
    let mut slug = a.posicionais.first().cloned();
    let mut dest = a.posicionais.get(1).cloned();
    if tipo != "sp" {
        if slug.is_none() || dest.is_none() || start_flag || next_flag || a.get("project").is_some()
        {
            return usage_error("--tipo dr|dp exige <slug> <todo|doing|done> e não aceita --start, --next nem --project");
        }
        let mut doc_args = vec![
            tipo.to_string(),
            slug.unwrap_or_default(),
            dest.unwrap_or_default(),
        ];
        if let Some(r) = a.get("root") {
            doc_args.extend(["--root".to_string(), r.to_string()]);
        }
        return kf_doc::run_move(&doc_args);
    }
    let explicit_root = a.get("root").map(PathBuf::from);
    let repo = match &explicit_root {
        Some(r) => Some(PathBuf::from(git_line(
            r,
            &["rev-parse", "--show-toplevel"],
        )))
        .filter(|t| !t.as_os_str().is_empty())
        .unwrap_or_else(|| r.clone()),
        None => match repo_root() {
            Some(t) => t,
            None => {
                return (
                    "kf sp-move: not inside a git repository (use --root)\n".to_string(),
                    String::new(),
                    1,
                )
            }
        },
    };
    let root = explicit_root.clone().unwrap_or_else(|| sp_root_of(&repo));
    if let Some(opt) = a.get("slug") {
        dest = dest.or(slug);
        slug = Some(opt.to_string());
    }
    if start_flag && dest.is_none() {
        dest = Some("doing".to_string());
    }
    let (Some(slug), Some(dest)) = (slug, dest) else {
        return usage_error("falta o slug (posicional ou --slug); ver scripts/sp-list.py");
    };
    let slug = normalize(&all_sps(&root), &slug);
    let env = Env { root, repo };
    let project = a.get("project");
    if explicit_root.is_none() {
        if start_flag && !next_flag {
            if let Some(rc) = doing_in_master(&env, &slug, args) {
                return (String::new(), String::new(), rc);
            }
        }
        if let Some(rc) = redirect(&env, &slug, args) {
            return (String::new(), String::new(), rc);
        }
    }
    let fail = |m: String| (String::new(), format!("erro: {m}\n"), 1);
    if start_flag {
        if dest.to_lowercase() != "doing" || next_flag {
            return fail("--start não se combina com outro destino nem com --next".into());
        }
        let diff = diff_warning(&env.root, &slug, project.unwrap_or(""));
        return match start(&env, &slug, project) {
            Ok(out) => {
                let mut err: Vec<String> = diff;
                err.extend(close_warnings(&env.root, &slug, project.unwrap_or("")));
                (
                    format!("{out}\n"),
                    err.iter().map(|l| format!("{l}\n")).collect(),
                    0,
                )
            }
            Err(e) => fail(e),
        };
    }
    let result = if next_flag {
        if dest.to_lowercase() != "done" {
            return fail(format!(
                "--next só se usa com 'done'; corre kf sp-move {slug} done --next"
            ));
        }
        advance(&env, &slug, project)
    } else {
        move_sp(&env, &slug, &dest, project)
    };
    match result {
        Ok(out) => (format!("{out}\n"), String::new(), 0),
        Err(e) => fail(e),
    }
}
