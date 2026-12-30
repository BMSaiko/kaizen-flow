use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cli;
use crate::root::vault_root;

const MAX_NAME: usize = 31;
const TENTATIVAS_REMOVER: usize = 4;
const ERROS_TRANSITORIOS: &[&str] = &["Invalid argument", "Permission denied"];
const ROOT_ONLY: &[&str] = &[
    "knowledge/periodic/daily/*",
    "*/index.md",
    "index.md",
    "*/dashboard-*.md",
    "dashboard-*.md",
];
const ROOT_ONLY_EXCEPT: &[&str] = &["scripts/index.md"];

#[derive(Debug)]
pub struct SbError(pub String);

impl std::fmt::Display for SbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl SbError {
    fn novo(m: impl Into<String>) -> SbError {
        SbError(m.into())
    }
}

type R<T> = Result<T, SbError>;

fn erro<T>(m: impl Into<String>) -> R<T> {
    Err(SbError::novo(m))
}

pub(crate) fn git(repo: &Path, args: &[&str]) -> R<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| SbError::novo(e.to_string()))?;
    if !out.status.success() {
        let s = String::from_utf8_lossy(&out.stderr);
        let o = String::from_utf8_lossy(&out.stdout);
        let msg = if !s.trim().is_empty() { s } else { o };
        return erro(format!("git {}: {}", args.join(" "), msg.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git_raw(repo: &Path, args: &[&str]) -> (i32, String, String) {
    match Command::new("git").arg("-C").arg(repo).args(args).output() {
        Ok(o) => (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        ),
        Err(e) => (-1, String::new(), e.to_string()),
    }
}

fn common_dir(repo: &Path) -> R<PathBuf> {
    Ok(PathBuf::from(git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?))
}

pub(crate) fn main_root(repo: &Path) -> R<PathBuf> {
    Ok(common_dir(repo)?
        .parent()
        .unwrap_or(Path::new("/"))
        .to_path_buf())
}

fn check_name(name: &str) -> R<()> {
    let ok = name
        .bytes()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && name.len() <= 31;
    if ok {
        Ok(())
    } else {
        erro(format!(
            "nome inválido '{name}' (a-z, 0-9, '-'; até 31 caracteres)"
        ))
    }
}

fn slug_valido(slug: &str) -> bool {
    let mut chars = slug.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn claims_dir(repo: &Path) -> R<PathBuf> {
    let d = common_dir(repo)?.join("sb-claims");
    std::fs::create_dir_all(&d).map_err(|e| SbError::novo(e.to_string()))?;
    Ok(d)
}

fn claim_path(repo: &Path, slug: &str) -> R<PathBuf> {
    if !slug_valido(slug) {
        return erro(format!("slug inválido '{slug}'"));
    }
    Ok(claims_dir(repo)?.join(format!("{slug}.lock")))
}

fn owner(p: &Path) -> R<String> {
    let o = std::fs::read_to_string(p)
        .map_err(|e| SbError::novo(e.to_string()))?
        .trim()
        .to_string();
    if o.is_empty() {
        return erro(format!(
            "claim corrompido (vazio): apagar {} à mão",
            p.display()
        ));
    }
    Ok(o)
}

fn claim(repo: &Path, slug: &str, agent: &str) -> R<String> {
    let p = claim_path(repo, slug)?;
    let tmp = p.with_file_name(format!(
        "{}.{}.{}.tmp",
        p.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&tmp, format!("{agent}\n")).map_err(|e| SbError::novo(e.to_string()))?;
    match std::fs::hard_link(&tmp, &p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&tmp);
            let dono = owner(&p)?;
            if dono == agent {
                return Ok(format!("{slug}: já reclamado por '{agent}'"));
            }
            return erro(format!("SP '{slug}' já reclamado por '{dono}'"));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return erro(e.to_string());
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Ok(format!("{slug}: reclamado por '{agent}'"))
}

fn release(repo: &Path, slug: &str, agent: &str) -> R<String> {
    let p = claim_path(repo, slug)?;
    if !p.exists() {
        return Ok(format!("{slug}: sem claim"));
    }
    let dono = owner(&p)?;
    if dono != agent {
        return erro(format!("SP '{slug}' pertence a '{dono}', não a '{agent}'"));
    }
    std::fs::remove_file(&p).map_err(|e| SbError::novo(e.to_string()))?;
    Ok(format!("{slug}: libertado"))
}

fn claims_of(repo: &Path, agent: &str) -> R<Vec<String>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(claims_dir(repo)?)
        .map_err(|e| SbError::novo(e.to_string()))?
        .flatten()
    {
        let p = e.path();
        if p.extension().map(|x| x == "lock").unwrap_or(false)
            && std::fs::read_to_string(&p).unwrap_or_default().trim() == agent
        {
            {
                out.push(
                    p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    out.sort();
    Ok(out)
}

fn worktrees(repo: &Path) -> R<Vec<(PathBuf, Option<String>)>> {
    let out = git(repo, &["worktree", "list", "--porcelain"])?;
    let mut items: Vec<(PathBuf, Option<String>)> = Vec::new();
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("worktree ") {
            items.push((PathBuf::from(rest), None));
        } else if let Some(rest) = line.strip_prefix("branch ") {
            if let Some(last) = items.last_mut() {
                last.1 = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_string());
            }
        }
    }
    Ok(items)
}

fn wt_of(repo: &Path, name: &str) -> R<PathBuf> {
    for (path, branch) in worktrees(repo)? {
        if branch.as_deref() == Some(&format!("agent/{name}")) {
            return Ok(path);
        }
    }
    erro(format!("worktree do agente '{name}' não encontrado"))
}

pub fn worktrees_home(repo: &Path) -> PathBuf {
    let parent = repo.parent().unwrap_or(Path::new("/"));
    let base = match parent.file_name() {
        Some(dir) if dir == "code" => parent.parent().unwrap_or(parent),
        _ => parent,
    };
    base.join("code-wt")
}

fn new_worktree(repo: &Path, name: &str, sp: Option<&str>) -> R<String> {
    check_name(name)?;
    let root = main_root(repo)?;
    let wt = worktrees_home(&root).join(format!("sb-{name}"));
    if wt.exists() {
        return erro(format!("já existe {}", wt.display()));
    }
    if let Some(sp) = sp {
        claim(repo, sp, name)?;
    }
    let add = (|| -> R<()> {
        std::fs::create_dir_all(wt.parent().unwrap_or(&wt))
            .map_err(|e| SbError::novo(e.to_string()))?;
        git(
            &root,
            &[
                "worktree",
                "add",
                "-b",
                &format!("agent/{name}"),
                &wt.to_string_lossy(),
                "master",
            ],
        )?;
        Ok(())
    })();
    if let Err(e) = add {
        if let Some(slug) = sp {
            let _ = release(repo, slug, name);
        }
        return Err(e);
    }
    let extra = sp.map(|s| format!("  (SP {s})")).unwrap_or_default();
    Ok(format!(
        "worktree pronto: {}\ncd \"{}\"\nclaude",
        wt.display(),
        wt.display(),
    )
    .replace(
        "claude",
        &format!("claude{extra}").replace("claude", "claude"),
    ))
}

fn is_foreign_commit_note(base: &str, name: &str) -> bool {
    base.starts_with("commit_") && base.ends_with(".md") && !base.ends_with(&format!("__{name}.md"))
}

fn check_shared(repo: &Path, name: &str) -> R<()> {
    let (_, out, _) = git_raw(
        repo,
        &[
            "-c",
            "core.quotepath=off",
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=d",
            "-z",
            &format!("master...agent/{name}"),
        ],
    );
    let mut bad: Vec<String> = Vec::new();
    for f in out.split('\0').filter(|s| !s.is_empty()) {
        let base = f.rsplit('/').next().unwrap_or(f).to_lowercase();
        if ROOT_ONLY_EXCEPT.contains(&f.to_lowercase().as_str()) {
            continue;
        }
        if ROOT_ONLY
            .iter()
            .any(|pat| glob_match(pat, &f.to_lowercase()))
        {
            bad.push(format!("{f} (só o root/BMS edita)"));
        } else if is_foreign_commit_note(&base, name) {
            bad.push(format!("{f} (usar COMMIT_<tema>__{name}.md)"));
        }
    }
    if !bad.is_empty() {
        return erro("ficheiros partilhados fora da regra:\n  ".to_string() + &bad.join("\n  "));
    }
    Ok(())
}

struct MergeLock {
    path: PathBuf,
}

impl Drop for MergeLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn merge_lock(repo: &Path, timeout: u64) -> R<MergeLock> {
    let path = common_dir(repo)?.join("sb-merge.lock");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
    loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(MergeLock { path }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::time::Instant::now() > end {
                    return erro(format!(
                        "outro merge em curso (lock {}); apagar se estiver obsoleto",
                        path.display()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return erro(e.to_string()),
        }
    }
}

fn rebase_robusto(wt: &Path, base: &str) -> R<&'static str> {
    let orig = git(wt, &["rev-parse", "HEAD"])?;
    if git_raw(wt, &["rebase", base]).0 == 0 {
        return Ok("rebase");
    }
    let _ = git_raw(wt, &["rebase", "--abort"]);
    let mb = git(wt, &["merge-base", &orig, base])?;
    let msg = git(wt, &["log", "-1", "--format=%B", &orig])?;
    let _ = git(wt, &["reset", "--soft", &mb]);
    if git_raw(wt, &["diff", "--cached", "--quiet"]).0 == 0 {
        let _ = git(wt, &["reset", "--hard", &orig]);
        let _ = git_raw(wt, &["rebase", base]);
        return Ok("rebase");
    }
    let _ = git(wt, &["commit", "-q", "-m", &msg]);
    if git_raw(wt, &["rebase", base]).0 == 0 {
        return Ok("squash");
    }
    let files = git(wt, &["diff", "--name-only", "--diff-filter=U"])?;
    let _ = git_raw(wt, &["rebase", "--abort"]);
    let _ = git(wt, &["reset", "--hard", &orig]);
    let lista = if files.trim().is_empty() {
        "(desconhecidos)".to_string()
    } else {
        files
    };
    erro("conflito no rebase; abortado, nada alterado. Ficheiros:\n  ".to_string() + &lista)
}

fn registada(root: &Path, wt: &Path) -> bool {
    let out = git_raw(root, &["worktree", "list", "--porcelain"]).1;
    let alvo = std::fs::canonicalize(wt).unwrap_or_else(|_| wt.to_path_buf());
    out.lines().any(|l| {
        l.strip_prefix("worktree ")
            .map(|p| {
                std::fs::canonicalize(p.trim()).unwrap_or_else(|_| PathBuf::from(p.trim())) == alvo
            })
            .unwrap_or(false)
    })
}

fn remove_worktree(root: &Path, wt: &Path) -> R<()> {
    let mut last = String::new();
    for i in 0..TENTATIVAS_REMOVER {
        let (rc, so, se) = git_raw(root, &["worktree", "remove", &wt.to_string_lossy()]);
        if rc == 0 {
            return Ok(());
        }
        let msg = format!("{se}{so}");
        last = msg.clone();
        if !registada(root, wt) {
            break;
        }
        if !ERROS_TRANSITORIOS.iter().any(|e| msg.contains(e)) {
            return erro(msg.trim().to_string());
        }
        if i < TENTATIVAS_REMOVER - 1 {
            std::thread::sleep(std::time::Duration::from_secs(2 * (i as u64 + 1)));
        }
    }
    if registada(root, wt) {
        return erro(format!(
            "worktree em uso (painel ou processo ainda dentro de {}); fechar e repetir clean (falhou {TENTATIVAS_REMOVER} vezes)",
            wt.display()
        ));
    }
    let _ = last;
    for i in 0..TENTATIVAS_REMOVER {
        let _ = std::fs::remove_dir_all(wt);
        if !wt.exists() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(2 * (i as u64 + 1)));
    }
    erro(format!(
        "worktree em uso (painel ou processo ainda dentro de {}); fechar e repetir clean",
        wt.display()
    ))
}

fn merge_agent(repo: &Path, name: &str, check: Option<&GateCheck>) -> R<String> {
    check_name(name)?;
    let root = main_root(repo)?;
    let wt = wt_of(repo, name)?;
    if !git(&wt, &["status", "--porcelain"])?.is_empty() {
        return erro(format!(
            "worktree sujo: {}; fazer commit ou limpar antes do merge",
            wt.display()
        ));
    }
    if git(&root, &["rev-parse", "--abbrev-ref", "HEAD"])? != "master" {
        return erro("o root não está em master; git checkout master primeiro");
    }
    let _lock = merge_lock(&root, 120)?;
    check_shared(&root, name)?;
    rebase_robusto(&wt, "master")?;
    if let Some(cb) = check {
        cb(&wt)?;
    }
    git(&root, &["merge", "--ff-only", &format!("agent/{name}")])?;
    Ok(format!("agent/{name} integrado em master (fast-forward)"))
}

fn integrado(root: &Path, branch: &str, base: &str) -> bool {
    if git_raw(root, &["merge-base", "--is-ancestor", branch, base]).0 == 0 {
        return true;
    }
    let (rc, out, _) = git_raw(root, &["merge-tree", "--write-tree", base, branch]);
    if rc != 0 {
        return false;
    }
    let merged = out.lines().next().unwrap_or("").trim().to_string();
    let base_tree = git(root, &["rev-parse", &format!("{base}^{{tree}}")]).unwrap_or_default();
    !merged.is_empty() && merged == base_tree
}

fn done(repo: &Path, name: &str) -> R<String> {
    check_name(name)?;
    let root = main_root(repo)?;
    let wt = wt_of(repo, name)?;
    if !integrado(&root, &format!("agent/{name}"), "master") {
        return erro(format!(
            "branch agent/{name} não está fundida em master; correr merge primeiro"
        ));
    }
    remove_worktree(&root, &wt)?;
    git(&root, &["branch", "-D", &format!("agent/{name}")])?;
    let freed = claims_of(&root, name)?;
    for slug in &freed {
        release(&root, slug, name)?;
    }
    let extra = if freed.is_empty() {
        String::new()
    } else {
        format!("; claims libertados: {}", freed.join(", "))
    };
    Ok(format!("agente '{name}' removido{extra}"))
}

fn toplevel(cwd: &Path) -> R<PathBuf> {
    Ok(PathBuf::from(git(cwd, &["rev-parse", "--show-toplevel"])?))
}

pub(crate) fn name_of(slug: &str) -> R<String> {
    let mut n = String::new();
    let mut prev_dash = false;
    for c in slug.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            n.push(c);
            prev_dash = false;
        } else if !prev_dash {
            n.push('-');
            prev_dash = true;
        }
    }
    let n = n.trim_matches('-').to_string();
    let n: String = n.chars().take(MAX_NAME).collect();
    let n = n.trim_end_matches('-').to_string();
    if !name_valido(&n) {
        return erro(format!("slug inválido '{slug}'"));
    }
    Ok(n)
}

fn name_valido(n: &str) -> bool {
    let b = n.as_bytes();
    !b.is_empty()
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && n.len() <= 31
}

pub(crate) fn is_vault(root: &Path) -> bool {
    root.join("scripts").join("sb.py").exists()
}

pub(crate) fn find(root: &Path, name: &str) -> R<Option<PathBuf>> {
    for (path, branch) in worktrees(root)? {
        if branch.as_deref() == Some(&format!("agent/{name}")) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub fn worktree_for_slug(root: &Path, slug: &str) -> R<Option<PathBuf>> {
    if git(root, &["rev-parse", "--git-dir"]).is_err() {
        return Ok(None);
    }
    let name = resolve_name(root, slug)?;
    find(root, &name)
}

pub fn worktree_in_folder(root: &Path, slug: &str) -> Option<(PathBuf, Option<String>)> {
    let all = worktrees(root).ok()?;
    let main = all.first()?.0.file_name()?.to_string_lossy().into_owned();
    let stem = slug_in_date(slug);
    let mut names = vec![stem.clone(), slug.to_string()];
    for name in [name_of(slug), name_of(&stem), resolve_name(root, slug)]
        .into_iter()
        .flatten()
    {
        let owner =
            git(root, &["config", "--get", &format!("sbwt.{name}.slug")]).unwrap_or_default();
        if owner.is_empty() || owner == slug || owner == stem {
            names.push(name);
        }
    }
    let path = all.into_iter().skip(1).map(|(p, _)| p).find(|p| {
        let folder = p.file_name().unwrap_or_default().to_string_lossy();
        p.is_dir()
            && names.iter().any(|n| {
                folder == *n || folder == format!("sb-{n}") || folder == format!("{main}-{n}")
            })
    })?;
    let branch = names.into_iter().map(|n| format!("agent/{n}")).find(|b| {
        git(
            root,
            &["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")],
        )
        .is_ok()
    });
    Some((path, branch))
}

pub fn main_worktree(root: &Path) -> Option<PathBuf> {
    let out = git(root, &["worktree", "list", "--porcelain"]).ok()?;
    out.lines()
        .find_map(|l| l.strip_prefix("worktree "))
        .map(PathBuf::from)
}

fn registar_slug(root: &Path, name: &str, slug: &str) -> R<()> {
    let key = format!("sbwt.{name}.slug");
    let dono = git(root, &["config", "--get", &key]).unwrap_or_default();
    if !dono.is_empty() && dono != slug {
        return erro(format!(
            "colisão de nome '{name}': já pertence a '{dono}' (slug '{slug}' cortado a {MAX_NAME})"
        ));
    }
    if dono.is_empty() {
        git(root, &["config", &key, slug])?;
    }
    Ok(())
}

fn owner_maps_to(owner: &str, name: &str) -> bool {
    let Ok(base) = name_of(owner) else {
        return false;
    };
    base == name
        || name_of(&slug_in_date(owner)).is_ok_and(|n| n == name)
        || hashed_prefix(name).is_some_and(|prefix| base.starts_with(prefix))
}

fn hashed_prefix(name: &str) -> Option<&str> {
    let cut = name.len().checked_sub(7)?;
    let (prefix, tail) = name.split_at_checked(cut)?;
    let hex = tail.strip_prefix('-')?;
    (hex.len() == 6
        && hex
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))
    .then_some(prefix)
}

fn existing_name(root: &Path, id: &str) -> R<Option<String>> {
    if !name_valido(id) || find(root, id)?.is_none() {
        return Ok(None);
    }
    let owner = git(root, &["config", "--get", &format!("sbwt.{id}.slug")]).unwrap_or_default();
    if owner.is_empty() || owner == id || owner_maps_to(&owner, id) {
        return Ok(Some(id.to_string()));
    }
    Ok(None)
}

pub(crate) fn resolve_name(root: &Path, slug: &str) -> R<String> {
    if !slug_dated(slug) {
        if let Some(name) = existing_name(root, slug)? {
            return Ok(name);
        }
    }
    let base = name_of(slug)?;
    let mut candidates: Vec<String> = Vec::new();
    let mapped = git(root, &["config", "--get-regexp", "^sbwt\\..*\\.slug$"]).unwrap_or_default();
    for line in mapped.lines() {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        let Some(name) = key
            .strip_prefix("sbwt.")
            .and_then(|k| k.strip_suffix(".slug"))
        else {
            continue;
        };
        if value.trim() == slug {
            candidates.push(name.to_string());
        }
    }
    candidates.push(base.clone());
    candidates.push(slug.to_string());
    if slug_dated(slug) {
        candidates.push(slug_in_date(slug));
        if let Ok(undated) = name_of(&slug_in_date(slug)) {
            candidates.push(undated);
        }
    }
    let mut existing: Vec<(String, PathBuf)> = Vec::new();
    for name in candidates {
        if existing.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let owner =
            git(root, &["config", "--get", &format!("sbwt.{name}.slug")]).unwrap_or_default();
        if !owner.is_empty() && owner != slug && owner != slug_in_date(slug) {
            continue;
        }
        if let Some(path) = find(root, &name)? {
            existing.push((name, path));
        }
    }
    if let Some((name, _)) = existing
        .iter()
        .find(|(_, wt)| matches!(sp_by_slug(wt, slug), Some((status, _)) if status == "Done"))
    {
        return Ok(name.clone());
    }
    if let Some((n, _)) = existing.into_iter().next() {
        return Ok(n);
    }
    let owner = git(root, &["config", "--get", &format!("sbwt.{base}.slug")]).unwrap_or_default();
    if !owner.is_empty() && owner != slug {
        return Ok(hashed_name(&base, slug));
    }
    Ok(base)
}

fn hashed_name(base: &str, slug: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in slug.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    let suffix = format!("{:06x}", h & 0xff_ffff);
    let head: String = base.chars().take(MAX_NAME - 7).collect();
    format!("{}-{}", head.trim_end_matches('-'), suffix)
}

pub(crate) fn ensure(repo: &Path, slug: &str) -> R<PathBuf> {
    let root = main_root(repo)?;
    let name = resolve_name(&root, slug)?;
    if let Some(found) = find(&root, &name)? {
        let key = format!("sbwt.{name}.slug");
        if git(&root, &["config", "--get", &key])
            .unwrap_or_default()
            .is_empty()
        {
            registar_slug(&root, &name, slug)?;
        }
        return Ok(found);
    }
    if is_vault(&root) {
        new_worktree(&root, &name, Some(slug))?;
        registar_slug(&root, &name, slug)?;
        return find(&root, &name)?
            .ok_or_else(|| SbError::novo("worktree não encontrada após new"));
    }
    if git(&root, &["rev-list", "-n1", "--all"])?.is_empty() {
        return erro(format!(
            "{} ainda não tem commits: faz o primeiro commit no checkout principal e repete",
            root.display()
        ));
    }
    let base = git(&root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let wt = worktrees_home(&root).join(format!(
        "{}-{}",
        root.file_name().unwrap_or_default().to_string_lossy(),
        name
    ));
    if wt.exists() {
        return erro(format!("já existe {} sem worktree registada", wt.display()));
    }
    std::fs::create_dir_all(wt.parent().unwrap_or(&wt))
        .map_err(|e| SbError::novo(e.to_string()))?;
    git(
        &root,
        &[
            "worktree",
            "add",
            "-b",
            &format!("agent/{name}"),
            &wt.to_string_lossy(),
            &base,
        ],
    )?;
    git(&root, &["config", &format!("sbwt.{name}.base"), &base])?;
    registar_slug(&root, &name, slug)?;
    Ok(wt)
}

fn require_wt(repo: &Path, name: &str) -> R<PathBuf> {
    let wt = find(&main_root(repo)?, name)?;
    wt.ok_or_else(|| {
        SbError::novo(format!(
            "worktree '{name}' não encontrada; correr ensure primeiro"
        ))
    })
}

fn sp_root(repo: &Path) -> PathBuf {
    let cfg = std::fs::read_to_string(repo.join("kaizen.config.json")).unwrap_or_default();
    let root = json_str(&cfg, "spRoot").unwrap_or_else(|| "knowledge/projects".to_string());
    repo.join(root)
}

fn json_str(text: &str, chave: &str) -> Option<String> {
    let i = text.find(&format!("\"{chave}\""))? + chave.len() + 2;
    let j = text[i..].find('"')? + i;
    let k = text[j + 1..].find('"')? + j + 1;
    Some(text[j + 1..k].to_string())
}

fn stub_target(path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(path).ok()?;
    let fm = text.split("---").nth(1)?;
    let mut has_repo = false;
    let mut target = None;
    for l in fm.lines() {
        let t = l.trim_start();
        if let Some(v) = t.strip_prefix("repo:") {
            has_repo = !v.trim().is_empty();
        } else if let Some(v) = t.strip_prefix("path:") {
            let v = v.trim().trim_matches('"').trim_matches('\'');
            if !v.is_empty() {
                target = Some(PathBuf::from(v));
            }
        }
    }
    if has_repo {
        target
    } else {
        None
    }
}

fn central_state(path: &Path) -> Option<String> {
    let target = stub_target(path)?;
    if !target.is_file() {
        return None;
    }
    let folder = target.parent()?.file_name()?.to_str()?.to_string();
    matches!(folder.as_str(), "TODO" | "Doing" | "Done").then_some(folder)
}

fn sp_aberto(wt: &Path, slug: &str) -> Option<(String, PathBuf)> {
    let (status, path) = sp_by_slug(wt, slug)?;
    let status = central_state(&path).unwrap_or(status);
    if status != "Done" {
        Some((status, path))
    } else {
        None
    }
}

pub(crate) fn sp_by_slug(root: &Path, slug: &str) -> Option<(String, PathBuf)> {
    let base = sp_root(root);
    let mut pilha = vec![base.clone()];
    while let Some(dir) = pilha.pop() {
        for e in std::fs::read_dir(&dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                pilha.push(p);
            } else if p.extension().map(|x| x == "md").unwrap_or(false) {
                let rel = p.strip_prefix(&base).ok()?;
                let parts: Vec<&str> = rel
                    .components()
                    .map(|c| c.as_os_str().to_str().unwrap_or(""))
                    .collect();
                if parts.len() < 3 || parts[parts.len() - 3] != "sp" {
                    continue;
                }
                let folder = parts[parts.len() - 2];
                if !matches!(folder, "TODO" | "Doing" | "Done")
                    || p.file_name().unwrap() == "MOC.md"
                {
                    continue;
                }
                let sp_slug = fm_slug(&p).unwrap_or_else(|| {
                    p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                if sp_slug == slug {
                    return Some((folder.to_string(), p));
                }
            }
        }
    }
    None
}

fn gates_command(sp: &Path, wt: &Path) -> Command {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let mut c = Command::new(exe);
    let text = std::fs::read_to_string(sp).unwrap_or_default();
    let dir = crate::gates_repo::gates_repo(
        &crate::gates_repo::front_value(&text, "project"),
        &crate::gates_repo::front_value(&text, "repo"),
    )
    .unwrap_or_else(|| wt.to_path_buf());
    c.arg("sp-gates").arg(sp).arg("--full").current_dir(dir);
    c
}

fn gates_check<'a>(wt: &'a Path, slug: &'a str) -> Box<GateCheck<'a>> {
    Box::new(move |_wt: &Path| {
        let sp = sp_by_slug(wt, slug);
        let Some((_, path)) = sp else { return Ok(()) };
        let out = gates_command(&path, wt)
            .output()
            .map_err(|e| SbError::novo(e.to_string()))?;
        if !out.status.success() {
            let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&out.stderr));
            let tail: String = s
                .chars()
                .rev()
                .take(1500)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            return erro(
                "gates falhados após o rebase; ff-merge não feito:\n".to_string() + tail.trim(),
            );
        }
        Ok(())
    })
}

fn limpa_doing(root: &Path, slug: &str) -> R<Vec<String>> {
    let mut removidos = Vec::new();
    let mut pilha = vec![root.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        for e in std::fs::read_dir(&dir)
            .map_err(|e| SbError::novo(e.to_string()))?
            .flatten()
        {
            let p = e.path();
            if p.is_dir() {
                pilha.push(p);
            } else if p.parent().map(|x| x.ends_with("Done")).unwrap_or(false)
                && p.extension().map(|x| x == "md").unwrap_or(false)
            {
                let nome = p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if slug_in_date(&nome) == slug && slug_dated(&nome) {
                    let doing = p
                        .parent()
                        .unwrap()
                        .parent()
                        .unwrap()
                        .join("Doing")
                        .join(&nome);
                    if doing.exists() {
                        let rel = doing
                            .strip_prefix(root)
                            .unwrap_or(&doing)
                            .to_string_lossy()
                            .replace('\\', "/");
                        let _ = git_raw(
                            root,
                            &["rm", "-f", "-q", "--cached", "--ignore-unmatch", "--", &rel],
                        );
                        let _ = std::fs::remove_file(&doing);
                        removidos.push(rel);
                    }
                }
            }
        }
    }
    Ok(removidos)
}

type GateCheck<'a> = dyn Fn(&Path) -> R<()> + 'a;
type ReportRow = (String, String, String, bool, i32, String);

fn slug_in_date(nome: &str) -> String {
    let stem = nome.strip_suffix(".md").unwrap_or(nome);
    strip_date(stem)
}

fn strip_date(stem: &str) -> String {
    let chars: Vec<char> = stem.chars().collect();
    let n = chars.len();
    if n >= 11 {
        let tail: String = chars[n - 10..].iter().collect();
        let parts: Vec<&str> = tail.split('-').collect();
        if parts.len() == 3
            && parts[0].chars().count() == 4
            && parts[1].chars().count() == 2
            && parts[2].chars().count() == 2
            && chars[n - 11] == '-'
            && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
        {
            return chars[..n - 11].iter().collect();
        }
    }
    stem.to_string()
}

fn slug_dated(nome: &str) -> bool {
    let stem = nome.strip_suffix(".md").unwrap_or(nome);
    slug_in_date(nome) != stem
}

fn merge(repo: &Path, slug: &str, force: bool) -> R<String> {
    let root = main_root(repo)?;
    let name = resolve_name(&root, slug)?;
    let wt = require_wt(&root, &name)?;
    let marca = common_dir(&root)?
        .join("sb-merge-falhas")
        .join(format!("{slug}.txt"));
    let res = _merge(&root, &wt, &name, slug, force);
    match res {
        Ok(out) => {
            if sp_aberto(&wt, slug).is_none() {
                limpa_doing(&root, slug)?;
            }
            let _ = std::fs::remove_file(&marca);
            Ok(out)
        }
        Err(e) => {
            if let Some(parent) = marca.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&marca, e.0.clone());
            Err(e)
        }
    }
}

fn so_sp_novos_em_todo(root: &Path, wt: &Path) -> bool {
    let base = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let out = git(
        wt,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--name-status",
            &format!("{base}...HEAD"),
        ],
    )
    .unwrap_or_default();
    let linhas: Vec<&str> = out.lines().collect();
    if linhas.is_empty() {
        return false;
    }
    for linha in linhas {
        let mut parts = linha.splitn(2, '\t');
        let estado = parts.next().unwrap_or("");
        let caminho = parts.next().unwrap_or("");
        if estado != "A"
            || !format!("/{caminho}").contains("/sp/TODO/")
            || !caminho.ends_with(".md")
        {
            return false;
        }
    }
    true
}

fn so_knowledge(root: &Path, wt: &Path) -> bool {
    let base = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let out = git(
        wt,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--name-only",
            "--no-renames",
            &format!("{base}...HEAD"),
        ],
    )
    .unwrap_or_default();
    let caminhos: Vec<String> = out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    !caminhos.is_empty()
        && caminhos
            .iter()
            .all(|c| c.starts_with("knowledge/") || c.starts_with(".kaizen/estado/"))
}

fn sp_de_outro_repo(wt: &Path, slug: &str) -> bool {
    let Some((status, path)) = sp_by_slug(wt, slug) else {
        return false;
    };
    let status = central_state(&path).unwrap_or(status);
    if status != "Done" {
        return false;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let fm = text.split("---").nth(1).unwrap_or("");
    fm.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("repo:")
            && t["repo:".len()..]
                .trim()
                .chars()
                .next()
                .map(|c| !c.is_whitespace())
                .unwrap_or(false)
    })
}

fn _merge(root: &Path, wt: &Path, name: &str, slug: &str, force: bool) -> R<String> {
    let estado = sp_aberto(wt, slug);
    if let Some((estado, _)) = &estado {
        if !force && !so_sp_novos_em_todo(root, wt) {
            return erro(format!(
                "SP '{slug}' não está em Done (está em {estado}); fechar com kf sp-fechar ou usar --force"
            ));
        }
    }
    if is_vault(root) {
        let check = if so_knowledge(root, wt) || sp_de_outro_repo(wt, slug) {
            None
        } else {
            Some(gates_check(wt, slug))
        };
        return merge_agent(root, name, check.as_deref());
    }
    let base = git(root, &["config", "--get", &format!("sbwt.{name}.base")])?;
    if !git(wt, &["status", "--porcelain"])?.is_empty() {
        return erro(format!(
            "worktree sujo: {}; fazer commit antes do merge",
            wt.display()
        ));
    }
    if git(root, &["rev-parse", "--abbrev-ref", "HEAD"])? != base {
        return erro(format!("o checkout principal não está em {base}"));
    }
    let _lock = merge_lock(root, 120)?;
    rebase_robusto(wt, &base)?;
    if let Some(check) = gates_check_opt(wt, slug) {
        check(wt)?;
    }
    git(root, &["merge", "--ff-only", &format!("agent/{name}")])?;
    Ok(format!("agent/{name} integrado em {base} (fast-forward)"))
}

fn gates_check_opt<'a>(wt: &'a Path, slug: &'a str) -> Option<Box<GateCheck<'a>>> {
    Some(gates_check(wt, slug))
}

fn clean(repo: &Path, slug: &str) -> R<String> {
    let root = main_root(repo)?;
    let name = resolve_name(&root, slug)?;
    clean_name(&root, &name)
}

fn clean_name(root: &Path, name: &str) -> R<String> {
    let root = root.to_path_buf();
    let name = name.to_string();
    let Some(wt) = find(&main_root(&root)?, &name)? else {
        return Ok(format!("worktree '{name}' já não existe; nada a limpar"));
    };
    if !git(&wt, &["status", "--porcelain"])?.is_empty() {
        return erro(format!("worktree sujo: {}; nada removido", wt.display()));
    }
    if is_vault(&root) {
        return done(&root, &name);
    }
    let base_cfg =
        git(&root, &["config", "--get", &format!("sbwt.{name}.base")]).unwrap_or_default();
    let base = base_valida(&root, &base_cfg)?;
    if !integrado(&root, &format!("agent/{name}"), &base) {
        return erro(format!(
            "agent/{name} não está fundida em {base}; correr merge primeiro"
        ));
    }
    remove_worktree(&root, &wt)?;
    git(&root, &["branch", "-D", &format!("agent/{name}")])?;
    let _ = git_raw(&root, &["config", "--unset", &format!("sbwt.{name}.base")]);
    Ok(format!("worktree '{name}' removida"))
}

fn finish(repo: &Path, slug: &str, force: bool) -> R<String> {
    let out = merge(repo, slug, force)?;
    Ok(format!("{out}\n{}", clean(repo, slug)?))
}

fn base_valida(root: &Path, base: &str) -> R<String> {
    for cand in [base, "origin/HEAD", "main", "master"] {
        if git_raw(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{cand}^{{commit}}"),
            ],
        )
        .0 == 0
        {
            return Ok(cand.to_string());
        }
    }
    erro(format!(
        "base '{base}' inexistente e sem origin/HEAD, main ou master"
    ))
}

fn report_row(
    root: &Path,
    path: &Path,
    branch: &str,
    atual: Option<&Path>,
) -> R<(String, String, String, bool, i32, String)> {
    let name = branch.strip_prefix("agent/").unwrap_or(branch);
    let base_cfg =
        git(root, &["config", "--get", &format!("sbwt.{name}.base")]).unwrap_or_default();
    let base_raw = if base_cfg.is_empty() {
        git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default()
    } else {
        base_cfg
    };
    let dirty = !git(path, &["status", "--porcelain"])
        .unwrap_or_default()
        .is_empty();
    let base = base_valida(root, &base_raw)?;
    let ahead = if integrado(root, branch, &base) {
        0
    } else {
        git(root, &["rev-list", "--count", &format!("{base}..{branch}")])
            .unwrap_or_else(|_| "0".to_string())
            .parse::<i32>()
            .unwrap_or(0)
    };
    let (dec, why) = if atual
        .map(|a| path_canon(path) == path_canon(a))
        .unwrap_or(false)
    {
        ("ficar", "worktree da sessão atual".to_string())
    } else if dirty {
        ("ficar", "suja (alterações por commitar)".to_string())
    } else if ahead > 0 {
        (
            "ficar",
            format!("{ahead} commit(s) por integrar em {base}; correr merge {name}"),
        )
    } else {
        ("apagar", format!("integrada em {base} e limpa"))
    };
    Ok((
        name.to_string(),
        path.to_string_lossy().into_owned(),
        dec.to_string(),
        dirty,
        ahead,
        why,
    ))
}

fn path_canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn report(repo: &Path, atual: Option<&Path>) -> R<Vec<ReportRow>> {
    let root = main_root(repo)?;
    let atual = atual.map(path_canon);
    let alvo: Vec<(PathBuf, String)> = worktrees(&root)?
        .into_iter()
        .filter(|(p, b)| {
            b.as_ref()
                .map(|b| b.starts_with("agent/") && path_canon(p) != path_canon(&root))
                .unwrap_or(false)
        })
        .map(|(p, b)| (p, b.unwrap()))
        .collect();
    let root_ref = &root;
    let atual_ref = atual.as_deref();
    let rows: Vec<R<ReportRow>> = std::thread::scope(|scope| {
        let handles: Vec<_> = alvo
            .iter()
            .map(|(p, b)| scope.spawn(move || report_row(root_ref, p, b, atual_ref)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| erro("thread do report falhou".to_string()))
            })
            .collect()
    });
    rows.into_iter().collect()
}

fn list_worktrees(repo: &Path) -> R<Vec<String>> {
    let root = main_root(repo)?;
    let mut out: Vec<String> = Vec::new();
    for (path, branch) in worktrees(&root)? {
        let Some(branch) = branch else { continue };
        if !branch.starts_with("agent/") {
            continue;
        }
        if path_canon(&path) == path_canon(&root) {
            continue;
        }
        let name = branch.strip_prefix("agent/").unwrap_or(branch.as_str());
        let slug =
            git(&root, &["config", "--get", &format!("sbwt.{name}.slug")]).unwrap_or_default();
        let slug = if slug.trim().is_empty() {
            name.to_string()
        } else {
            slug.trim().to_string()
        };
        out.push(format!("{slug}\t{}", path.to_string_lossy()));
    }
    if out.is_empty() {
        out.push("sem worktrees agent/*".to_string());
    }
    Ok(out)
}

fn clean_all(repo: &Path, yes: bool, atual: Option<&Path>) -> R<Vec<String>> {
    let rows = report(repo, atual)?;
    let mut out: Vec<String> = rows
        .iter()
        .map(|(slug, _path, dec, _d, _a, why)| format!("{slug}: {dec} — {why}"))
        .collect();
    if out.is_empty() {
        out.push("sem worktrees agent/*".to_string());
    }
    let alvo: Vec<String> = rows
        .iter()
        .filter(|(_, _, dec, _, _, _)| dec == "apagar")
        .map(|(slug, _, _, _, _, _)| slug.clone())
        .collect();
    if !alvo.is_empty() && !yes {
        out.push(format!(
            "dry-run: {} a apagar; repetir com --yes para confirmar",
            alvo.len()
        ));
    } else if yes {
        for slug in alvo {
            match main_root(repo).and_then(|root| clean_name(&root, &slug)) {
                Ok(s) => out.push(format!("{slug}: {s}")),
                Err(e) => out.push(format!("{slug}: erro: {}", e.0)),
            }
        }
    }
    Ok(out)
}

fn norm(p: &str) -> String {
    p.replace('\\', "/")
        .to_lowercase()
        .trim_end_matches('/')
        .to_string()
}

fn needs(paths: &[String]) -> Vec<String> {
    let here = vault_root();
    let vault = main_root(&here).unwrap_or_else(|_| here.clone());
    let roots_env = std::env::var("WORKTREE_GUARD_ROOTS").unwrap_or_else(|_| {
        home()
            .join("Documents")
            .join("code")
            .to_string_lossy()
            .into_owned()
    });
    let roots: Vec<String> = roots_env
        .split(';')
        .filter(|r| !r.is_empty())
        .map(norm)
        .collect();
    let excf = here
        .join(".claude")
        .join("hooks")
        .join("worktree-excecoes.json");
    let exc: String = std::fs::read_to_string(&excf).unwrap_or_default();
    let exc = json_array(&exc);
    let novo_pat = "knowledge/projects/*/*/sp/TODO/*.md";
    let mut out = Vec::new();
    for raw in paths {
        let f = PathBuf::from(raw);
        let f = if f.is_absolute() {
            f
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(f)
        };
        let f = match (f.parent(), f.file_name()) {
            (Some(parent), Some(name)) => path_canon(parent).join(name),
            _ => path_canon(&f),
        };
        let mut d = f
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| f.clone());
        while !d.exists() && d.parent().is_some() {
            d = d.parent().unwrap().to_path_buf();
        }
        let top = match toplevel(&d) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let main = match main_root(&d) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if norm(&top.to_string_lossy()) != norm(&main.to_string_lossy()) {
            continue;
        }
        let managed = norm(&main.to_string_lossy()) == norm(&vault.to_string_lossy())
            || roots
                .iter()
                .any(|r| norm(&main.to_string_lossy()).starts_with(&format!("{r}/")));
        if !managed {
            continue;
        }
        let rel = if f.starts_with(&top) {
            norm(&f.strip_prefix(&top).unwrap_or(&f).to_string_lossy())
        } else {
            String::new()
        };
        if exc.iter().any(|g| glob_match(g, &rel)) || (glob_match(novo_pat, &rel) && !f.exists()) {
            continue;
        }
        out.push(raw.clone());
    }
    out
}

fn json_array(text: &str) -> Vec<String> {
    let i = match text.find('[') {
        Some(i) => i,
        None => return Vec::new(),
    };
    let j = match text[i..].find(']') {
        Some(j) => i + j,
        None => return Vec::new(),
    };
    let inner = &text[i + 1..j];
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut esc = false;
    for c in inner.chars() {
        if esc {
            cur.push(c);
            esc = false;
            continue;
        }
        match c {
            '\\' if in_str => {
                cur.push(c);
                esc = true;
            }
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            ',' if !in_str => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter()
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

fn slug_of(path: &str) -> R<String> {
    let p = path.replace('\\', "/");
    let stem = p.rsplit('/').next().unwrap_or(&p);
    let stem = stem.strip_suffix(".md").unwrap_or(stem);
    if let Some(caps) = sp_path_parts(&p) {
        let (proj, _sp) = caps;
        if let Some(s) = fm_slug(Path::new(&p)) {
            return Ok(s);
        }
        if stem.starts_with(&format!("{proj}-")) {
            return name_of(stem);
        }
    }
    let sem = strip_date(stem);
    let kebab: String = sem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    name_of(&kebab)
}

fn sp_path_parts(p: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = p.split('/').collect();
    if parts.len() >= 4 && parts[parts.len() - 3] == "sp" {
        Some((parts[parts.len() - 4].to_string(), "sp".to_string()))
    } else {
        None
    }
}

fn fm_slug(p: &Path) -> Option<String> {
    let text = std::fs::read_to_string(p).ok()?;
    for line in text.lines().skip(1).take(11) {
        if let Some(v) = line.strip_prefix("slug:") {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
            return None;
        }
        if line == "---" {
            break;
        }
    }
    None
}

fn map_paths(repo: &Path, wt: &Path, paths: &[String]) -> Vec<String> {
    let root = main_root(repo).unwrap_or_else(|_| repo.to_path_buf());
    let canonical_root = path_canon(&root);
    paths
        .iter()
        .map(|raw| {
            let path = Path::new(raw);
            let absolute = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(path)
            };
            if let Ok(relative) = absolute
                .strip_prefix(&root)
                .or_else(|_| absolute.strip_prefix(&canonical_root))
            {
                return wt.join(relative).to_string_lossy().into_owned();
            }
            let canonical = path_canon(path);
            if canonical.starts_with(&canonical_root) {
                wt.join(
                    canonical
                        .strip_prefix(&canonical_root)
                        .unwrap_or(&canonical),
                )
                .to_string_lossy()
                .into_owned()
            } else {
                raw.clone()
            }
        })
        .collect()
}

fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    gm(&p, &t)
}

fn eqi(a: char, b: char) -> bool {
    a.eq_ignore_ascii_case(&b)
}

fn gm(p: &[char], t: &[char]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    if p[0] == '*' {
        if p.len() >= 2 && p[1] == '*' {
            let rest = if p.len() >= 3 && p[2] == '/' {
                &p[3..]
            } else {
                &p[2..]
            };
            return (0..=t.len()).any(|i| gm(rest, &t[i..]));
        }
        let mut i = 0;
        loop {
            if gm(&p[1..], &t[i..]) {
                return true;
            }
            if i >= t.len() || t[i] == '/' {
                return false;
            }
            i += 1;
        }
    }
    if p[0] == '?' {
        return !t.is_empty() && t[0] != '/' && gm(&p[1..], &t[1..]);
    }
    !t.is_empty() && eqi(p[0], t[0]) && gm(&p[1..], &t[1..])
}

fn erro_uso(msg: &str) -> u8 {
    eprintln!("erro: {msg}");
    1
}

pub fn run(args: &[String]) -> u8 {
    let Some(cmd) = args.first() else {
        eprintln!(
            "uso: kf sb-worktree <ensure|merge|finish|clean|clean-all|target-prune|tmp-prune|report|needs|slug-of|list> ..."
        );
        return 2;
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "target-prune" => {
            if let Some(root) = cli::valor(rest, "--all") {
                let days = cli::valor(rest, "--days")
                    .and_then(|d| d.parse::<u64>().ok())
                    .unwrap_or(3);
                let report =
                    crate::target_prune::prune_all(Path::new(&root), days, cli::tem(rest, "--yes"));
                println!("{}", report.lines.join("\n"));
                return 0;
            }
            let repo = match cli::valor(rest, "--repo") {
                Some(r) => PathBuf::from(r),
                None => {
                    match toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    {
                        Ok(r) => r,
                        Err(e) => return erro_uso(&e.0),
                    }
                }
            };
            let days = cli::valor(rest, "--days")
                .and_then(|d| d.parse::<u64>().ok())
                .unwrap_or(3);
            let report = crate::target_prune::prune(&repo, days, cli::tem(rest, "--yes"));
            println!("{}", report.lines.join("\n"));
            0
        }
        "tmp-prune" => {
            let dir = cli::valor(rest, "--dir")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let days = cli::valor(rest, "--days")
                .and_then(|d| d.parse::<u64>().ok())
                .unwrap_or(1);
            let report = crate::tmp_prune::prune(&dir, days, cli::tem(rest, "--yes"));
            println!("{}", report.lines.join("\n"));
            0
        }
        "needs" => {
            let falta = needs(&cli::posicionais(rest));
            println!("{}", falta.join("\n"));
            if falta.is_empty() {
                0
            } else {
                1
            }
        }
        "slug-of" => {
            for p in cli::posicionais(rest) {
                match slug_of(&p) {
                    Ok(s) => println!("{s}"),
                    Err(e) => return erro_uso(&e.0),
                }
            }
            0
        }
        "report" => {
            let repo = match cli::valor(rest, "--repo") {
                Some(r) => PathBuf::from(r),
                None => {
                    match toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    {
                        Ok(r) => r,
                        Err(e) => return erro_uso(&e.0),
                    }
                }
            };
            let atual =
                toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))).ok();
            match report(&repo, atual.as_deref()) {
                Ok(rows) => {
                    if cli::tem(rest, "--json") {
                        let arr: Vec<serde_json::Value> = rows
                            .iter()
                            .map(|(slug, path, dec, dirty, ahead, why)| {
                                serde_json::json!({
                                    "slug": slug,
                                    "path": path,
                                    "decisao": dec,
                                    "dirty": dirty,
                                    "ahead": ahead,
                                    "motivo": why,
                                })
                            })
                            .collect();
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::Value::Array(arr))
                                .unwrap_or_default()
                        );
                    } else {
                        for (slug, _path, dec, _d, _a, why) in &rows {
                            println!("{slug}: {dec} — {why}");
                        }
                    }
                    0
                }
                Err(e) => erro_uso(&e.0),
            }
        }
        "clean-all" => {
            let yes = cli::tem(rest, "--yes");
            let repo = match cli::valor(rest, "--repo") {
                Some(r) => PathBuf::from(r),
                None => {
                    match toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    {
                        Ok(r) => r,
                        Err(e) => return erro_uso(&e.0),
                    }
                }
            };
            let atual =
                toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))).ok();
            match clean_all(&repo, yes, atual.as_deref()) {
                Ok(lines) => {
                    println!("{}", lines.join("\n"));
                    0
                }
                Err(e) => erro_uso(&e.0),
            }
        }
        "list" => {
            let repo = match cli::valor(rest, "--repo") {
                Some(r) => PathBuf::from(r),
                None => {
                    match toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    {
                        Ok(r) => r,
                        Err(e) => return erro_uso(&e.0),
                    }
                }
            };
            match list_worktrees(&repo) {
                Ok(lines) => {
                    println!("{}", lines.join("\n"));
                    0
                }
                Err(e) => erro_uso(&e.0),
            }
        }
        _ => {
            let repo = match cli::valor(rest, "--repo") {
                Some(r) => PathBuf::from(r),
                None => {
                    match toplevel(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
                    {
                        Ok(r) => r,
                        Err(e) => return erro_uso(&e.0),
                    }
                }
            };
            let tem_map = cli::tem(rest, "--map");
            let (map_vals, rest_sem_map) = cli::extrair_multi(rest, "--map");
            let pos = cli::posicionais(&rest_sem_map);
            if pos.len() != 1 {
                eprintln!("erro: slug obrigatório");
                return 2;
            }
            let slug = &pos[0];
            let force = cli::tem(rest, "--force");
            let res: R<String> = match cmd.as_str() {
                "ensure" if tem_map => {
                    let mapvals: Vec<String> = map_vals
                        .iter()
                        .flat_map(|m| m.split_whitespace().map(|s| s.to_string()))
                        .collect();
                    ensure(&repo, slug).map(|wt| map_paths(&repo, &wt, &mapvals).join("\n"))
                }
                "ensure" => ensure(&repo, slug).map(|wt| wt.to_string_lossy().into_owned()),
                "merge" => merge(&repo, slug, force),
                "finish" => finish(&repo, slug, force),
                "clean" => clean(&repo, slug),
                _ => unreachable!(),
            };
            match res {
                Ok(s) => {
                    println!("{s}");
                    0
                }
                Err(e) => erro_uso(&e.0),
            }
        }
    }
}
#[cfg(test)]
mod hashed_name_tests {
    #[test]
    fn gates_command_uses_kf_sp_gates() {
        let c = gates_command(Path::new("/x/sp.md"), Path::new("/w"));
        let args: Vec<_> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["sp-gates", "/x/sp.md", "--full"]);
        assert_eq!(c.get_current_dir(), Some(Path::new("/w")));
    }

    use super::*;

    #[test]
    fn gates_command_runs_in_project_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let code = tmp.path().join("code");
        std::fs::create_dir_all(code.join("demo")).unwrap();
        let sp = tmp.path().join("sp.md");
        std::fs::write(&sp, "---\nproject: demo\n---\n# SP\n").unwrap();
        std::env::set_var("SB_CODE_ROOT", &code);
        let wt = tmp.path().join("wt");
        let c = gates_command(&sp, &wt);
        std::env::remove_var("SB_CODE_ROOT");
        assert_eq!(c.get_current_dir(), Some(code.join("demo").as_path()));
    }

    #[test]
    fn distinct_slugs_get_distinct_valid_names() {
        let base = "kaizenflow-port-rust-sp-estado";
        let a = hashed_name(base, "kaizenflow-port-rust-sp-estado-2026-12-03");
        let b = hashed_name(base, "kaizenflow-port-rust-sp-fechar-2026-12-03");
        assert_ne!(a, b);
        assert!(name_valido(&a) && a.len() <= MAX_NAME);
    }
}

#[cfg(test)]
mod strip_date_tests {
    use super::strip_date;

    #[test]
    fn strips_trailing_date_from_ascii_stem() {
        assert_eq!(strip_date("sp-fechar-2026-12-03"), "sp-fechar");
    }

    #[test]
    fn handles_non_ascii_stem_without_panic() {
        assert_eq!(strip_date("sedução-2026-11-06"), "sedução");
        assert_eq!(strip_date("sedução-2026-11"), "sedução-2026-11");
        assert_eq!(strip_date("sedução"), "sedução");
    }
}

#[cfg(test)]
mod commit_note_tests {
    use super::is_foreign_commit_note;

    #[test]
    fn only_markdown_commit_notes_of_other_agents_are_flagged() {
        assert!(is_foreign_commit_note("commit_x.md", "slug"));
        assert!(!is_foreign_commit_note("commit_x__slug.md", "slug"));
        assert!(!is_foreign_commit_note("commit_check.rs", "slug"));
    }

    fn git(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn deleting_a_foreign_commit_note_is_allowed_but_editing_is_not() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        git(d, &["init", "-q", "-b", "master"]);
        std::fs::write(d.join("COMMIT_old.md"), "a").unwrap();
        std::fs::write(d.join("COMMIT_keep.md"), "a").unwrap();
        git(d, &["add", "."]);
        git(d, &["commit", "-q", "-m", "base"]);
        git(d, &["checkout", "-q", "-b", "agent/x"]);
        git(d, &["rm", "-q", "COMMIT_old.md"]);
        git(d, &["commit", "-q", "-m", "del"]);
        assert!(super::check_shared(d, "x").is_ok());
        std::fs::write(d.join("COMMIT_keep.md"), "b").unwrap();
        git(d, &["commit", "-q", "-am", "edit"]);
        assert!(super::check_shared(d, "x").is_err());
    }
}

#[cfg(test)]
mod central_state_tests {
    use super::*;

    fn stub(dir: &Path, folder: &str, target: &Path) -> PathBuf {
        let d = dir.join("knowledge/projects/p/sp").join(folder);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("s-2026-01-01.md");
        std::fs::write(
            &f,
            format!(
                "---\nslug: s-2026-01-01\nrepo: p\npath: {}\n---\n# s\n",
                target.display()
            ),
        )
        .unwrap();
        f
    }

    #[test]
    fn stub_state_follows_the_central_file() {
        let tmp = tempfile::tempdir().unwrap();
        let done = tmp.path().join("central/p/Done");
        std::fs::create_dir_all(&done).unwrap();
        let target = done.join("s-2026-01-01.md");
        std::fs::write(&target, "---\nslug: s-2026-01-01\n---\n").unwrap();
        let f = stub(tmp.path(), "Doing", &target);
        assert_eq!(central_state(&f).as_deref(), Some("Done"));
        std::fs::remove_file(&target).unwrap();
        assert_eq!(central_state(&f), None);
    }

    #[test]
    fn plain_sp_has_no_central_state() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.md");
        std::fs::write(&f, "---\nslug: a\npath: /x/Done/a.md\n---\n").unwrap();
        assert_eq!(central_state(&f), None);
    }
}

#[cfg(test)]
mod worktrees_home_tests {
    use super::*;

    #[test]
    fn repos_inside_and_outside_code_share_one_dir() {
        let expected = PathBuf::from("/h/Documents/code-wt");
        assert_eq!(worktrees_home(Path::new("/h/Documents/code/app")), expected);
        assert_eq!(worktrees_home(Path::new("/h/Documents/vault")), expected);
    }
}

#[cfg(test)]
mod map_paths_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn maps_symlinked_vault_paths_to_the_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let wt = tmp.path().join("worktree");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(root.join("pi/extensions")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("kf-context.ts"), "").unwrap();
        std::os::unix::fs::symlink(
            outside.join("kf-context.ts"),
            root.join("pi/extensions/kf-context.ts"),
        )
        .unwrap();
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["init", "-q", "-b", "master"])
            .status()
            .unwrap();
        assert!(status.success());
        let raw = root
            .join("pi/extensions/kf-context.ts")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            map_paths(&root, &wt, &[raw]),
            vec![wt
                .join("pi/extensions/kf-context.ts")
                .to_string_lossy()
                .into_owned()]
        );
    }
}

#[cfg(test)]
mod map_paths_unix_tests {
    #[cfg(unix)]
    mod unix {
        use super::super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn maps_symlinked_paths_to_the_worktree(name in "[a-z]{1,8}") {
                let tmp = tempfile::tempdir().unwrap();
                let root = tmp.path().join("vault");
                let wt = tmp.path().join("worktree");
                let outside = tmp.path().join("outside");
                std::fs::create_dir_all(root.join("pi/extensions")).unwrap();
                std::fs::create_dir_all(&wt).unwrap();
                std::fs::create_dir_all(&outside).unwrap();
                let target = outside.join("target");
                std::fs::write(&target, "").unwrap();
                let raw_path = root.join("pi/extensions").join(&name);
                std::os::unix::fs::symlink(&target, &raw_path).unwrap();
                let status = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&root)
                    .args(["init", "-q", "-b", "master"])
                    .status()
                    .unwrap();
                assert!(status.success());
                let raw = raw_path.to_string_lossy().into_owned();
                prop_assert_eq!(
                    map_paths(&root, &wt, &[raw]),
                    vec![wt
                        .join("pi/extensions")
                        .join(&name)
                        .to_string_lossy()
                        .into_owned()]
                );
            }
        }
    }
}

#[cfg(test)]
mod needs_tests {
    use super::*;
    use kf_test::env_guard::{lock, CwdGuard, KfRootGuard};

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[cfg(unix)]
    #[test]
    fn ignores_a_symlinked_file_already_in_the_worktree() {
        let _guard = lock();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let wt = tmp.path().join("worktree");
        std::fs::create_dir_all(root.join("pi/extensions")).unwrap();
        std::fs::write(root.join("target.ts"), "").unwrap();
        std::os::unix::fs::symlink(
            root.join("target.ts"),
            root.join("pi/extensions/kf-context.ts"),
        )
        .unwrap();
        git(&root, &["init", "-q", "-b", "master"]);
        git(&root, &["add", "."]);
        git(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "-m",
                "base",
            ],
        );
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/test",
                wt.to_str().unwrap(),
            ],
        );
        let _cwd = CwdGuard::new(&root);
        let _kf_root = KfRootGuard::set(&root);
        let main_path = root
            .join("pi/extensions/kf-context.ts")
            .to_string_lossy()
            .into_owned();
        let worktree_path = wt
            .join("pi/extensions/kf-context.ts")
            .to_string_lossy()
            .into_owned();
        assert_eq!(needs(std::slice::from_ref(&main_path)), vec![main_path]);
        assert!(needs(&[worktree_path]).is_empty());
    }
}

#[cfg(test)]
mod full_slug_tests {
    use super::*;

    #[test]
    fn clean_finds_a_worktree_named_with_the_full_slug() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        git(&repo, &["config", "user.name", "t"]).unwrap();
        git(&repo, &["config", "user.email", "t"]).unwrap();
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]).unwrap();
        let slug = "kaizen-flow-close-requires-verify-2026-12-28";
        let wt = tmp.path().join("wt");
        let branch = format!("agent/{slug}");
        git(
            &repo,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", &branch],
        )
        .unwrap();
        let other = "kaizen-flow-close-requires-other-2026-12-28";
        assert_eq!(worktree_for_slug(&repo, other).unwrap(), None);
        assert!(clean(&repo, other).unwrap().contains("já não existe"));
        assert!(wt.exists());
        assert!(clean(&repo, slug).unwrap().contains("removida"));
        assert!(!wt.exists());
    }

    #[test]
    fn clean_finds_a_worktree_named_with_the_full_slug_without_its_date() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        git(&repo, &["config", "user.name", "t"]).unwrap();
        git(&repo, &["config", "user.email", "t"]).unwrap();
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]).unwrap();
        let wt = tmp.path().join("wt");
        let branch = "agent/fitness-combat-platform-gym-alerts";
        git(
            &repo,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", branch],
        )
        .unwrap();
        let slug = "fitness-combat-platform-gym-alerts-2026-12-29";
        assert!(clean(&repo, slug).unwrap().contains("removida"));
        assert!(!wt.exists());
    }
}

#[cfg(test)]
mod name_tests {
    use super::check_name;

    #[test]
    fn check_name_enforces_charset_and_length_on_every_name() {
        for name in ["a", "1", "amata-2", &"a".repeat(31)] {
            assert!(check_name(name).is_ok(), "{name:?}");
        }
        for name in [
            "",
            "-a",
            "aB",
            "a b",
            "a/../b",
            "a_b",
            "1B",
            &"a".repeat(32),
        ] {
            assert!(check_name(name).is_err(), "{name:?}");
        }
    }
}
