use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::cmd::wt_curator::{self, Linha};
use crate::time;

use super::checks::{links_partidos, verificar};
use super::report::linha;
use super::{CACHE_TTL, DIAS, R, SPAWN_FALSO};

fn substituir_todos(dados: &mut Vec<u8>, de: &[u8], para: &[u8]) {
    if de.is_empty() || de.len() > dados.len() {
        return;
    }
    let mut i = 0;
    while i + de.len() <= dados.len() {
        if &dados[i..i + de.len()] == de {
            dados.splice(i..i + de.len(), para.iter().copied());
            i += para.len();
        } else {
            i += 1;
        }
    }
}

fn rewrite_links(path: &Path, pairs: &[(String, String)]) -> R<()> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut data = fs::read(path).map_err(fail)?;
    for (old, new) in pairs {
        let from = format!("[[{old}").into_bytes();
        let to = format!("[[{new}").into_bytes();
        substituir_todos(&mut data, &from, &to);
    }
    fs::write(path, data).map_err(fail)
}

pub(super) fn corrigir(raiz: &Path, aplicar: bool) -> R<Vec<String>> {
    let mut out = Vec::new();
    let alvo: Vec<Linha> = match wt_curator::inventario(raiz, None, DIAS) {
        Ok(linhas) => linhas.into_iter().filter(|l| l.acao == "limpar").collect(),
        Err(_) => Vec::new(),
    };
    for l in &alvo {
        out.push(format!(
            "worktree {}: {} ({})",
            l.slug,
            if aplicar { "limpar" } else { "limparia" },
            l.classe
        ));
    }
    if aplicar && !alvo.is_empty() {
        out.extend(wt_curator::aplicar(raiz, &alvo)?);
    }
    let mut por_ficheiro: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (f, a, c) in links_partidos(raiz) {
        if let Some(c) = c {
            match por_ficheiro.iter_mut().find(|(pf, _)| *pf == f) {
                Some((_, pares)) => pares.push((a, c)),
                None => por_ficheiro.push((f.clone(), vec![(a, c)])),
            }
        }
    }
    for (f, pares) in &por_ficheiro {
        out.push(format!(
            "links {f}: {} {}",
            pares.len(),
            if aplicar { "corrigidos" } else { "a corrigir" }
        ));
        if aplicar {
            rewrite_links(&raiz.join(f), pares)?;
        }
    }
    if out.is_empty() {
        out.push("nada a corrigir".into());
    }
    Ok(out)
}

fn cache(repo: &Path) -> R<PathBuf> {
    Ok(wt_curator::common_dir(repo)?.join("health-hook.txt"))
}

pub(super) fn refresh(repo: &Path, dias: i64) -> i32 {
    if let Ok(c) = cache(repo) {
        let _ = fs::write(c, linha(&verificar(repo, dias)));
    }
    0
}

fn lanc_refresh(repo: &Path, dias: i64) {
    if SPAWN_FALSO.with(|s| s.borrow().is_some()) {
        SPAWN_FALSO.with(|s| {
            if let Some(v) = s.borrow_mut().as_mut() {
                v.push((repo.to_path_buf(), dias));
            }
        });
        return;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let args = [
        "health".to_string(),
        "--refresh".to_string(),
        "--repo".to_string(),
        repo.to_string_lossy().into_owned(),
        "--dias".to_string(),
        dias.to_string(),
    ];
    let base = || {
        let mut c = Command::new(&exe);
        c.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    #[cfg(not(windows))]
    {
        if Command::new("setsid")
            .arg(&exe)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_err()
        {
            let _ = base().spawn();
        }
    }
    #[cfg(windows)]
    {
        let _ = base().spawn();
    }
}

pub(super) fn hook(repo: &Path, dias: i64) -> (String, i32) {
    let Ok(c) = cache(repo) else {
        return (String::new(), 0);
    };
    let mut out = String::new();
    if let Ok(texto) = fs::read_to_string(&c) {
        let t = texto.trim();
        if !t.is_empty() {
            out = format!("{t}\n");
        }
    }
    let velho = match fs::metadata(&c).and_then(|m| m.modified()) {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => time::agora() - d.as_secs() as i64 > CACHE_TTL,
            Err(_) => true,
        },
        Err(_) => true,
    };
    if velho {
        lanc_refresh(repo, dias);
    }
    (out, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::health::executar;
    use crate::cmd::health::testutil::*;

    fn git_cmd(repo: &Path, a: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(a)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {}: {}",
            a.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
    }

    #[test]
    fn fix_links_dry_run_e_aplicar() {
        let v = vault();
        kf_ausente();
        let b = v.path().join("knowledge/infra/b.md");
        fs::write(&b, b"[[velho/caminho/nota]]\r\n").unwrap();
        let out = corrigir(v.path(), false).unwrap();
        assert!(out.iter().any(|l| l.contains("a corrigir")));
        assert_eq!(fs::read(&b).unwrap(), b"[[velho/caminho/nota]]\r\n");
        corrigir(v.path(), true).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"[[knowledge/infra/real/nota]]\r\n");
    }

    #[test]
    fn hook_nunca_falha_e_le_cache() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_cmd(&repo, &["init", "-b", "main"]);
        fs::write(repo.join(".git/health-hook.txt"), "health aviso: x\n").unwrap();
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        assert_eq!(rc, 0);
        assert!(out.contains("health aviso: x"));
        let (out, _, rc) = executar(&args(&["--repo", "/nao/existe/xyz", "--hook"]));
        assert_eq!((rc, out.as_str()), (0, ""));
    }

    #[test]
    fn hook_sem_cache_lanca_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_cmd(&repo, &["init", "-b", "main"]);
        SPAWN_FALSO.with(|s| *s.borrow_mut() = Some(Vec::new()));
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        let lancados = SPAWN_FALSO.with(|s| s.borrow().clone().unwrap_or_default());
        assert_eq!((rc, out.as_str()), (0, ""));
        assert!(!lancados.is_empty());
    }
}

#[cfg(test)]
mod rewrite_tests {
    use super::*;

    #[test]
    fn a_failed_link_rewrite_is_an_error() {
        let missing = Path::new("/nonexistent-kf-dir/note.md");
        let err = rewrite_links(missing, &[]).unwrap_err();
        assert!(err.contains("note.md"), "{err}");
    }
}
