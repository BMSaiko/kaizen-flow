//! Operações sobre DRs/DPs (listar e mover entre TODO/Doing/Done).
//! Porta do `doc_ops.py` apagado (ADR 0013).

use std::path::{Path, PathBuf};

use crate::root::{full, vault_root};
use crate::tempo;

pub const TYPES: &[&str] = &["dr", "dp"];
pub const ORDER: &[&str] = &["Doing", "TODO", "Done"];
pub const DESTS: &[(&str, &str)] = &[("todo", "TODO"), ("doing", "Doing"), ("done", "Done")];

/// Raiz dos documentos: `docsRoot` de `kaizen.config.json` (defeito `knowledge/projects`).
pub fn default_root() -> PathBuf {
    let repo = vault_root();
    let docs = std::fs::read(repo.join("kaizen.config.json"))
        .ok()
        .and_then(|r| json_str(&String::from_utf8_lossy(&r), "docsRoot"))
        .unwrap_or_else(|| "knowledge/projects".to_string());
    repo.join(docs)
}

fn json_str(text: &str, chave: &str) -> Option<String> {
    let i = text.find(&format!("\"{chave}\""))? + chave.len() + 2;
    let j = text[i..].find('"')? + i;
    let k = text[j + 1..].find('"')? + j + 1;
    Some(text[j + 1..k].to_string())
}

/// `rglob("*.md")` em ordem relata ao `root` (como o pathlib: sem `./`).
fn rglob_md(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut pilha = vec![String::new()];
    while let Some(rel) = pilha.pop() {
        let dir = if rel.is_empty() {
            root.to_path_buf()
        } else {
            full(root, &rel)
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let nome = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() {
                nome.clone()
            } else {
                format!("{rel}/{nome}")
            };
            let p = e.path();
            if p.is_dir() {
                pilha.push(r);
            } else if p.is_file() && nome.ends_with(".md") {
                out.push(r);
            }
        }
    }
    out
}

fn partes(rel: &str) -> Vec<&str> {
    rel.split('/').collect()
}

pub fn collect(
    root: &Path,
    kind: &str,
    include_done: bool,
) -> Vec<(usize, String, String, String)> {
    let folders: Vec<&str> = if include_done {
        ORDER.to_vec()
    } else {
        ORDER[..2].to_vec()
    };
    let mut rows: Vec<(usize, String, String, String)> = Vec::new();
    for rel in rglob_md(root) {
        let parts = partes(&rel);
        if parts.len() < 3
            || parts[parts.len() - 3] != kind
            || !folders.contains(&parts[parts.len() - 2])
            || parts.contains(&"arquivo")
        {
            continue;
        }
        let slug = Path::new(parts[parts.len() - 1])
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        rows.push((
            folders
                .iter()
                .position(|f| *f == parts[parts.len() - 2])
                .unwrap(),
            slug,
            parts[parts.len() - 2].to_string(),
            rel,
        ));
    }
    rows.sort();
    rows
}

pub fn listar(root: &Path, kind: &str, include_done: bool) -> u8 {
    println!("# Estado Slug (idade)");
    for (i, (_, slug, status, rel)) in collect(root, kind, include_done).iter().enumerate() {
        let dias = tempo::dias_desde(mtime(&full(root, rel)));
        println!("{} {status} {slug} ({dias}d)", i + 1);
    }
    0
}

fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn find(root: &Path, kind: &str, slug: &str) -> Vec<String> {
    let alvo = format!("{slug}.md");
    let dests: Vec<&str> = DESTS.iter().map(|(_, d)| *d).collect();
    rglob_md(root)
        .into_iter()
        .filter(|rel| {
            let parts = partes(rel);
            parts.len() >= 3
                && parts[parts.len() - 1] == alvo
                && parts[parts.len() - 3] == kind
                && dests.contains(&parts[parts.len() - 2])
                && !parts.contains(&"arquivo")
        })
        .collect()
}

/// Reescreve `status`/`updated` no frontmatter (aspas e EOL do original preservados).
pub fn rewrite(raw: &[u8], status: &str, updated: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(raw).map_err(|_| "ficheiro não é UTF-8".to_string())?;
    let mut lines = splitlines_keeps(text);
    let eol = if lines.first().map(|l| l.ends_with("\r\n")).unwrap_or(false) {
        "\r\n"
    } else {
        "\n"
    };
    if lines.is_empty() || lines[0].trim() != "---" {
        let mut out = format!("---{eol}status: {status}{eol}updated: {updated}{eol}---{eol}");
        out.push_str(text);
        return Ok(out.into_bytes());
    }
    let end = (1..lines.len()).find(|i| lines[*i].trim() == "---");
    let Some(end) = end else {
        return Err("frontmatter sem fecho".to_string());
    };
    let mut seen: Vec<&str> = Vec::new();
    for line in lines.iter_mut().take(end).skip(1) {
        let key = line.split(':').next().unwrap_or("").trim().to_string();
        if key == "status" || key == "updated" {
            *line = format!(
                "{key}: {}{eol}",
                if key == "status" { status } else { updated }
            );
            seen.push(if key == "status" { "status" } else { "updated" });
        }
    }
    let extra: Vec<String> = [("status", status), ("updated", updated)]
        .iter()
        .filter(|(k, _)| !seen.contains(k))
        .map(|(k, v)| format!("{k}: {v}{eol}"))
        .collect();
    for (n, l) in extra.into_iter().enumerate() {
        lines.insert(end + n, l);
    }
    Ok(lines.concat().into_bytes())
}

/// `splitlines(keepends=True)` do Python (quebras `\n`, `\r\n`, `\r`).
fn splitlines_keeps(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        cur.push(c);
        if c == '\n' {
            out.push(std::mem::take(&mut cur));
        } else if c == '\r' {
            if it.peek() == Some(&'\n') {
                cur.push(it.next().unwrap());
            }
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn move_doc(root: &Path, kind: &str, slug: &str, dest: &str) -> Result<String, String> {
    if !TYPES.contains(&kind) {
        return Err(format!("tipo inválido '{kind}' (dr|dp)"));
    }
    let target = DESTS
        .iter()
        .find(|(d, _)| *d == dest.to_lowercase())
        .map(|(_, t)| *t);
    let Some(target) = target else {
        return Err(format!("destino inválido '{dest}' (todo|doing|done)"));
    };
    let matches = find(root, kind, slug);
    if matches.is_empty() {
        return Err(format!("{} '{slug}' não encontrado", kind.to_uppercase()));
    }
    if matches.len() > 1 {
        return Err(format!(
            "{} '{slug}' ambíguo: {}",
            kind.to_uppercase(),
            matches.join(", ")
        ));
    }
    let src_rel = &matches[0];
    let src = full(root, src_rel);
    let atual = partes(src_rel)[partes(src_rel).len() - 2];
    if atual == target {
        return Ok(format!("{slug}: já está em {target} ({src_rel})"));
    }
    let nome = src_rel.rsplit('/').next().unwrap_or(src_rel);
    let raiz_doc = &src_rel[..src_rel.len() - nome.len() - 1 - atual.len() - 1];
    let dst_rel = format!("{raiz_doc}/{target}/{nome}");
    let dst = full(root, &dst_rel);
    let updated = tempo::iso_z(tempo::agora());
    let raw = std::fs::read(&src).map_err(|e| e.to_string())?;
    let new_raw = rewrite(&raw, target, &updated)?;
    relocate(&src, &dst)?;
    std::fs::write(&dst, new_raw).map_err(|e| e.to_string())?;
    Ok(format!("{slug}: {atual} → {target} ({dst_rel})"))
}

/// Relocalizar um documento: `git mv` se rastreado, senão `rename`.
fn relocate(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let nome = src.file_name().unwrap_or_default();
    let tracked = std::process::Command::new("git")
        .arg("-C")
        .arg(src.parent().unwrap_or(src))
        .args(["ls-files", "--error-unmatch"])
        .arg(nome)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if tracked {
        let st = std::process::Command::new("git")
            .arg("-C")
            .arg(src.parent().unwrap_or(src))
            .args(["mv"])
            .arg(src)
            .arg(dst)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err("git mv falhou".to_string());
        }
    } else {
        std::fs::rename(src, dst).map_err(|e| e.to_string())?;
    }
    Ok(())
}
