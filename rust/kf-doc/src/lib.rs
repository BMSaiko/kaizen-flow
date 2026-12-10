//! Listar e mover DRs/DPs entre TODO/Doing/Done (`kf doc-list`, `kf doc-move`).
//! Sem `--root`, a raiz vem de `kf_wt::root::repo_root` (`KF_ROOT`, git toplevel, marcador do repo).

pub mod skill_cut;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod organize;

const TYPES: [&str; 2] = ["dr", "dp"];
const ORDER: [&str; 3] = ["Doing", "TODO", "Done"];

fn dest(d: &str) -> Option<&'static str> {
    match d {
        "todo" => Some("TODO"),
        "doing" => Some("Doing"),
        "done" => Some("Done"),
        _ => None,
    }
}

fn norm(p: &Path) -> PathBuf {
    p.components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect()
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}

fn rglob(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    }) else {
        return;
    };
    for e in rd.flatten() {
        let p = dir.join(e.file_name());
        out.push(p.clone());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            rglob(&p, out);
        }
    }
}

fn partes(root: &Path, path: &Path) -> Vec<String> {
    path.strip_prefix(root)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// `(ordem, slug, estado, caminho)` ordenado.
pub fn collect(
    root: &Path,
    kind: &str,
    include_done: bool,
) -> Vec<(usize, String, String, PathBuf)> {
    let folders = if include_done {
        &ORDER[..]
    } else {
        &ORDER[..2]
    };
    let mut todos = Vec::new();
    rglob(root, &mut todos);
    let mut rows = Vec::new();
    for path in todos {
        if path.extension().and_then(|e| e.to_str()) != Some("md") || path.file_stem().is_none() {
            continue;
        }
        let p = partes(root, &path);
        let n = p.len();
        if n < 3
            || p[n - 3] != kind
            || !folders.contains(&p[n - 2].as_str())
            || p.iter().any(|x| x == "arquivo")
        {
            continue;
        }
        let idx = ORDER.iter().position(|f| *f == p[n - 2]).unwrap_or(0);
        rows.push((
            idx,
            path.file_stem().unwrap().to_string_lossy().into_owned(),
            p[n - 2].clone(),
            path,
        ));
    }
    rows.sort();
    rows
}

fn agora() -> f64 {
    if let Some(n) = std::env::var("KF_NOW")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
    {
        return n as f64;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

pub fn listar(root: &Path, kind: &str, include_done: bool) -> String {
    let mut out = String::from("# Estado Slug (idade)\n");
    for (i, (_, slug, status, path)) in collect(root, kind, include_done).iter().enumerate() {
        let m = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0.0, |d| d.as_secs_f64());
        let days = ((agora() - m) / 86400.0).floor() as i64;
        out.push_str(&format!("{} {status} {slug} ({days}d)\n", i + 1));
    }
    out
}

pub fn find(root: &Path, kind: &str, slug: &str) -> Vec<PathBuf> {
    let nome = format!("{slug}.md");
    let mut todos = Vec::new();
    rglob(root, &mut todos);
    todos
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == nome))
        .filter(|p| {
            let q = partes(root, p);
            let n = q.len();
            n >= 3
                && q[n - 3] == kind
                && ["TODO", "Doing", "Done"].contains(&q[n - 2].as_str())
                && !q.iter().any(|x| x == "arquivo")
        })
        .collect()
}

fn splitlines(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        cur.push(c);
        let fim = match c {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    cur.push(it.next().unwrap());
                }
                true
            }
            '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
            | '\u{2029}' => true,
            _ => false,
        };
        if fim {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Reescreve `status`/`updated` no frontmatter (acrescenta o que falta; cria o frontmatter se não houver).
pub fn rewrite(raw: &[u8], status: &str, updated: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    let mut lines = splitlines(text);
    let eol = if lines.first().is_some_and(|l| l.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    if lines.first().is_none_or(|l| py_strip(l) != "---") {
        return Ok(
            format!("---{eol}status: {status}{eol}updated: {updated}{eol}---{eol}{text}")
                .into_bytes(),
        );
    }
    let Some(end) = (1..lines.len()).find(|&i| py_strip(&lines[i]) == "---") else {
        return Err("frontmatter sem fecho".into());
    };
    let (mut vs, mut vu) = (false, false);
    for l in lines.iter_mut().take(end).skip(1) {
        let key = py_strip(l.split(':').next().unwrap_or("")).to_string();
        if key == "status" {
            *l = format!("status: {status}{eol}");
            vs = true;
        } else if key == "updated" {
            *l = format!("updated: {updated}{eol}");
            vu = true;
        }
    }
    let mut extra = Vec::new();
    if !vs {
        extra.push(format!("status: {status}{eol}"));
    }
    if !vu {
        extra.push(format!("updated: {updated}{eol}"));
    }
    lines.splice(end..end, extra);
    Ok(lines.concat().into_bytes())
}

fn utc_iso() -> String {
    let s = agora() as i64;
    let (d, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

fn relocate(src: &Path, dst: &Path) -> Result<(), String> {
    let pai = src.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dst.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let nome = src.file_name().unwrap_or_default();
    let tracked = Command::new("git")
        .arg("-C")
        .arg(pai)
        .args(["ls-files", "--error-unmatch"])
        .arg(nome)
        .output()
        .is_ok_and(|o| o.status.success());
    if tracked {
        let o = Command::new("git")
            .arg("-C")
            .arg(pai)
            .arg("mv")
            .arg(src)
            .arg(dst)
            .output()
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).into_owned());
        }
        Ok(())
    } else {
        std::fs::rename(src, dst).map_err(|e| e.to_string())
    }
}

pub fn move_doc(root: &Path, kind: &str, slug: &str, dst_name: &str) -> Result<String, String> {
    if !TYPES.contains(&kind) {
        return Err(format!("tipo inválido '{kind}' (dr|dp)"));
    }
    let Some(target) = dest(&dst_name.to_lowercase()) else {
        return Err(format!("destino inválido '{dst_name}' (todo|doing|done)"));
    };
    let matches = find(root, kind, slug);
    let k = kind.to_uppercase();
    if matches.is_empty() {
        return Err(format!("{k} '{slug}' não encontrado"));
    }
    if matches.len() > 1 {
        return Err(format!(
            "{k} '{slug}' ambíguo: {}",
            matches
                .iter()
                .map(|m| m.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let src = &matches[0];
    let pai = src.parent().unwrap_or(Path::new("."));
    let atual = pai
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if atual == target {
        return Ok(format!("{slug}: já está em {target} ({})", src.display()));
    }
    let dst = pai
        .parent()
        .unwrap_or(Path::new("."))
        .join(target)
        .join(src.file_name().unwrap_or_default());
    let novo = rewrite(
        &std::fs::read(src).map_err(|e| e.to_string())?,
        target,
        &utc_iso(),
    )?;
    relocate(src, &dst)?;
    std::fs::write(&dst, novo).map_err(|e| e.to_string())?;
    Ok(format!("{slug}: {atual} → {target} ({})", dst.display()))
}

struct Args {
    pos: Vec<String>,
    all: bool,
    root: Option<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut pos, mut all, mut root) = (Vec::new(), false, None);
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--all" {
            all = true;
        } else if a == "--root" {
            i += 1;
            root = Some(
                args.get(i)
                    .ok_or("argument --root: expected one argument")?
                    .clone(),
            );
        } else if let Some(v) = a.strip_prefix("--root=") {
            root = Some(v.to_string());
        } else if a.starts_with("--") && a.len() > 2 {
            return Err(format!("unrecognized arguments: {a}"));
        } else {
            pos.push(a.clone());
        }
        i += 1;
    }
    Ok(Args { pos, all, root })
}

fn uso(msg: &str) -> (String, String, i32) {
    (String::new(), format!("kf doc: {msg}\n"), 2)
}

fn raiz(a: &Args, resolver: impl FnOnce() -> Option<PathBuf>) -> Result<PathBuf, String> {
    match &a.root {
        Some(r) => Ok(norm(Path::new(r))),
        None => resolver()
            .map(|p| norm(&p))
            .ok_or_else(|| "sem --root e fora de um repositório".to_string()),
    }
}

/// Raiz por omissão: raiz do repo + `docsRoot` de `kaizen.config.json` (defeito `knowledge/projects`).
fn raiz_default() -> Option<PathBuf> {
    kf_wt::root::repo_root().map(|r| {
        let docs = kf_config::docs_root(&kf_config::ler(&r));
        r.join(docs)
    })
}

/// `kf doc-list <dr|dp> [--all] [--root R]`.
pub fn run_list(args: &[String]) -> (String, String, i32) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => return uso(&e),
    };
    if a.pos.len() != 1 || !TYPES.contains(&a.pos[0].as_str()) {
        return uso("uso: doc-list <dr|dp> [--all] [--root R]");
    }
    let root = match raiz(&a, raiz_default) {
        Ok(r) => r,
        Err(e) => return uso(&e),
    };
    (listar(&root, &a.pos[0], a.all), String::new(), 0)
}

/// `kf doc-move <dr|dp> <slug> <todo|doing|done> [--root R]`.
pub fn run_move(args: &[String]) -> (String, String, i32) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => return uso(&e),
    };
    if a.pos.len() != 3 || a.all {
        return uso("uso: doc-move <dr|dp> <slug> <todo|doing|done> [--root R]");
    }
    let root = match raiz(&a, raiz_default) {
        Ok(r) => r,
        Err(e) => return uso(&e),
    };
    match move_doc(
        &root,
        &a.pos[0].to_lowercase(),
        &a.pos[1],
        &a.pos[2],
    ) {
        Ok(m) => (format!("{m}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn trava() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    struct KfRootFake;

    impl KfRootFake {
        fn new(path: &Path) -> Self {
            std::env::set_var("KF_ROOT", path);
            KfRootFake
        }
    }

    impl Drop for KfRootFake {
        fn drop(&mut self) {
            std::env::remove_var("KF_ROOT");
        }
    }

    fn arvore(base: &Path) {
        let doc = base.join("knowledge/projects/p/dr/TODO/a.md");
        std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
        std::fs::write(&doc, "---\nstatus: TODO\n---\nc\n").unwrap();
    }

    fn escreve_doc(base: &Path, rel: &str) {
        let doc = base.join(rel);
        std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
        std::fs::write(&doc, "---\nstatus: TODO\n---\nc\n").unwrap();
    }

    fn init_git(base: &Path) {
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(base)
            .status()
            .unwrap();
    }

    fn sem_kf_root() {
        std::env::remove_var("KF_ROOT");
    }

    fn dentro_repo_git(base: &Path) -> bool {
        kf_wt::root::git_toplevel(base).is_some()
    }

    #[test]
    fn raiz_sem_root_e_sem_repo_da_erro() {
        let a = Args { pos: vec![], all: false, root: None };
        assert!(raiz(&a, || None).is_err());
    }

    #[test]
    fn raiz_explicita_tem_precedencia() {
        let a = Args { pos: vec![], all: false, root: Some("/tmp/raiz-x".into()) };
        assert_eq!(
            raiz(&a, || Some(PathBuf::from("/tmp/outra"))).unwrap(),
            PathBuf::from("/tmp/raiz-x")
        );
    }

    #[test]
    fn run_list_sem_root_default_da_mesma_saida_que_root_explicita() {
        let _g = trava();
        let base = tempfile::tempdir().unwrap();
        arvore(base.path());
        std::env::set_var("KF_ROOT", base.path());
        let sem = run_list(&["dr".to_string()]);
        let com = run_list(&[
            "dr".to_string(),
            "--root".to_string(),
            base.path().to_string_lossy().into_owned(),
        ]);
        std::env::remove_var("KF_ROOT");
        assert_eq!(sem.2, 0);
        assert_eq!(sem.0, com.0);
        assert!(sem.0.contains("1 TODO a ("));
    }

    #[test]
    fn run_list_de_subdir_do_repo_git_igual_root_explicita() {
        let _g = trava();
        sem_kf_root();
        let repo = tempfile::tempdir().unwrap();
        arvore(repo.path());
        init_git(repo.path());
        let sub = repo.path().join("x").join("y");
        std::fs::create_dir_all(&sub).unwrap();
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(&sub).unwrap();
        let sem = run_list(&["dr".to_string()]);
        std::env::set_current_dir(&cwd).unwrap();
        let com = run_list(&[
            "dr".to_string(),
            "--root".to_string(),
            repo.path().to_string_lossy().into_owned(),
        ]);
        assert_eq!(sem.2, 0, "stderr: {}", sem.1);
        assert_eq!(sem, com);
        assert!(sem.0.contains("1 TODO a ("));
    }

    #[test]
    fn run_list_de_subdir_pelo_marcador_igual_root_explicita() {
        let _g = trava();
        sem_kf_root();
        let base = tempfile::tempdir().unwrap();
        if dentro_repo_git(base.path()) {
            return;
        }
        std::fs::write(base.path().join("AGENTS.md"), "x").unwrap();
        std::fs::create_dir(base.path().join(".claude")).unwrap();
        arvore(base.path());
        let sub = base.path().join("x").join("y");
        std::fs::create_dir_all(&sub).unwrap();
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(&sub).unwrap();
        let sem = run_list(&["dr".to_string()]);
        std::env::set_current_dir(&cwd).unwrap();
        let com = run_list(&[
            "dr".to_string(),
            "--root".to_string(),
            base.path().to_string_lossy().into_owned(),
        ]);
        assert_eq!(sem.2, 0, "stderr: {}", sem.1);
        assert_eq!(sem, com);
    }

    #[test]
    fn run_move_de_subdir_do_repo_git_move_na_raiz_resolvida() {
        let _g = trava();
        sem_kf_root();
        let repo = tempfile::tempdir().unwrap();
        arvore(repo.path());
        init_git(repo.path());
        let sub = repo.path().join("x");
        std::fs::create_dir_all(&sub).unwrap();
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(&sub).unwrap();
        let r = run_move(&["dr".to_string(), "a".to_string(), "doing".to_string()]);
        std::env::set_current_dir(&cwd).unwrap();
        assert_eq!(r.2, 0, "stderr: {}", r.1);
        assert!(repo
            .path()
            .join("knowledge/projects/p/dr/Doing/a.md")
            .is_file());
    }

    #[test]
    fn raiz_default_respeita_docs_root_do_config() {
        let _g = trava();
        let base = tempfile::tempdir().unwrap();
        std::fs::write(
            base.path().join("kaizen.config.json"),
            "{\"docsRoot\": \"sub\"}",
        )
        .unwrap();
        escreve_doc(base.path(), "sub/p/dr/TODO/dentro.md");
        escreve_doc(base.path(), "p/dr/TODO/fora.md");
        let _kf = KfRootFake::new(base.path());
        let r = run_list(&["dr".to_string()]);
        assert_eq!(r.2, 0, "stderr: {}", r.1);
        assert!(r.0.contains("1 TODO dentro ("));
        assert!(!r.0.contains("fora"));
    }

    #[test]
    fn run_move_sem_root_default_move_na_raiz_resolvida() {
        let _g = trava();
        let base = tempfile::tempdir().unwrap();
        arvore(base.path());
        std::env::set_var("KF_ROOT", base.path());
        let r = run_move(&[
            "dr".to_string(),
            "a".to_string(),
            "doing".to_string(),
        ]);
        std::env::remove_var("KF_ROOT");
        assert_eq!(r.2, 0, "stderr: {}", r.1);
        assert!(base.path().join("knowledge/projects/p/dr/Doing/a.md").is_file());
    }

    #[test]
    fn rewrite_cria_frontmatter() {
        let r = rewrite(b"corpo\n", "Done", "T").unwrap();
        assert_eq!(
            String::from_utf8(r).unwrap(),
            "---\nstatus: Done\nupdated: T\n---\ncorpo\n"
        );
    }

    #[test]
    fn rewrite_atualiza_e_acrescenta() {
        let r = rewrite(b"---\nstatus: TODO\nx: 1\n---\nc\n", "Doing", "T").unwrap();
        assert_eq!(
            String::from_utf8(r).unwrap(),
            "---\nstatus: Doing\nx: 1\nupdated: T\n---\nc\n"
        );
    }

    #[test]
    fn rewrite_sem_fecho_falha_e_crlf_mantem() {
        assert!(rewrite(b"---\na: 1\n", "x", "T").is_err());
        let r = rewrite(b"---\r\nstatus: a\r\n---\r\n", "b", "T").unwrap();
        assert_eq!(
            String::from_utf8(r).unwrap(),
            "---\r\nstatus: b\r\nupdated: T\r\n---\r\n"
        );
    }

    #[test]
    fn data_utc_formato() {
        let s = utc_iso();
        assert_eq!(s.len(), 20);
        assert!(s.ends_with('Z') && &s[10..11] == "T");
    }
}
