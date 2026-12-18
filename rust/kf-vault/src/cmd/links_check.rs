//! `kf links-check [--root DIR] [--json]`: wikilinks partidos do vault (porte de `_links_partidos` de `scripts/health.py`).
//! Uma linha `ficheiro<TAB>alvo<TAB>correção` por link partido (correção vazia se não for trivial); `--json` devolve `[[ficheiro, alvo, correção|null], ...]`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use regex::Regex;

use crate::cli;
use crate::root::vault_root;

const IGNORAR: [&str; 10] = [
    ".git",
    ".claude",
    ".agents",
    "node_modules",
    "_reports",
    "_archive",
    "_templates",
    "arquivo",
    "__pycache__",
    "_oneshot",
];

pub type Partido = (String, String, Option<String>);

fn ficheiros_md(raiz: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pilha = vec![raiz.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        let Ok(entradas) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entradas.flatten() {
            let nome = e.file_name().to_string_lossy().into_owned();
            if IGNORAR.contains(&nome.as_str()) {
                continue;
            }
            let Ok(tipo) = e.file_type() else { continue };
            let p = e.path();
            if tipo.is_dir() {
                pilha.push(p);
            } else if nome.ends_with(".md")
                && (tipo.is_file() || (tipo.is_symlink() && p.is_file()))
            {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn rel_posix(base: &Path, p: &Path) -> String {
    let rel = p.strip_prefix(base).unwrap_or(p);
    let partes: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    partes.join("/")
}

fn sem_sufixo(rel: &str) -> &str {
    let (pasta, nome) = match rel.rfind('/') {
        Some(i) => (&rel[..=i], &rel[i + 1..]),
        None => ("", rel),
    };
    match nome.rfind('.') {
        Some(i) if i > 0 => &rel[..pasta.len() + i],
        _ => rel,
    }
}

fn stem(rel: &str) -> &str {
    let nome = rel.rsplit('/').next().unwrap_or(rel);
    match nome.rfind('.') {
        Some(i) if i > 0 => &nome[..i],
        _ => nome,
    }
}

fn normpath(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut pilha: Vec<&str> = Vec::new();
    for parte in p.split('/') {
        match parte {
            "" | "." => {}
            ".." => {
                if pilha.last().is_some_and(|u| *u != "..") {
                    pilha.pop();
                } else if !abs {
                    pilha.push("..");
                }
            }
            outro => pilha.push(outro),
        }
    }
    let juntos = pilha.join("/");
    if abs {
        format!("/{juntos}")
    } else if juntos.is_empty() {
        ".".to_string()
    } else {
        juntos
    }
}

fn juntar(pasta: &str, chave: &str) -> String {
    if chave.starts_with('/') {
        chave.to_string()
    } else {
        format!("{pasta}/{chave}")
    }
}

fn texto_lf(p: &Path) -> Option<String> {
    let bytes = fs::read(p).ok()?;
    let s = String::from_utf8_lossy(&bytes).into_owned();
    Some(s.replace("\r\n", "\n").replace('\r', "\n"))
}

type Entrada = (u64, u64, Vec<String>);

fn cache_dir_padrao() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("kf")
        .join("links")
}

fn cache_file_em(dir: &Path, raiz: &Path) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    raiz.to_string_lossy().hash(&mut h);
    dir.join(format!("links-{:016x}.json", h.finish()))
}

fn cache_load(file: &Path) -> HashMap<String, Entrada> {
    let Ok(texto) = fs::read_to_string(file) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&texto) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    if let Some(files) = v.get("files").and_then(|f| f.as_object()) {
        for (k, item) in files {
            let Some(a) = item.as_array() else { continue };
            let Some(mtime) = a.first().and_then(|x| x.as_u64()) else {
                continue;
            };
            let Some(size) = a.get(1).and_then(|x| x.as_u64()) else {
                continue;
            };
            let Some(alvos) = a.get(2).and_then(|x| x.as_array()) else {
                continue;
            };
            let alvos: Vec<String> = alvos
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect();
            out.insert(k.clone(), (mtime, size, alvos));
        }
    }
    out
}

fn cache_save(file: &Path, novos: &HashMap<String, Entrada>) {
    let mut obj = serde_json::Map::new();
    for (k, (mtime, size, alvos)) in novos {
        obj.insert(k.clone(), serde_json::json!([mtime, size, alvos]));
    }
    let payload = serde_json::json!({ "files": obj });
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = file.with_extension("tmp");
    if fs::write(&tmp, payload.to_string()).is_ok() {
        let _ = fs::rename(&tmp, file);
    }
}

fn alvos_do_ficheiro(p: &Path, wikilink: &Regex, codigo: &Regex) -> Option<Vec<String>> {
    let bruto = texto_lf(p)?;
    let texto = codigo.replace_all(&bruto, "");
    Some(
        wikilink
            .captures_iter(&texto)
            .map(|c| {
                let a = c[1].trim();
                a.strip_suffix('\\').unwrap_or(a).trim().to_string()
            })
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect(),
    )
}

pub(crate) fn links_partidos(raiz: &Path) -> Vec<Partido> {
    links_partidos_com_cache(raiz, None)
}

pub(crate) fn links_partidos_com_cache(raiz: &Path, cache_override: Option<&Path>) -> Vec<Partido> {
    let wikilink = Regex::new(r"\[\[([^\]\n|#]+)(?:#[^\]\n|]*)?(?:\|[^\]\n]*)?\]\]").unwrap();
    let codigo = Regex::new(r"(?s)```.*?```|`[^`\n]*`").unwrap();
    let ficheiros = ficheiros_md(raiz);
    let cache_file = match cache_override {
        Some(dir) => cache_file_em(dir, raiz),
        None => cache_file_em(&cache_dir_padrao(), raiz),
    };
    let cache = cache_load(&cache_file);
    let mut stems: HashMap<String, Vec<String>> = HashMap::new();
    let mut caminhos: BTreeSet<String> = BTreeSet::new();
    for p in &ficheiros {
        let rel = rel_posix(raiz, p);
        let sem = sem_sufixo(&rel).to_string();
        stems
            .entry(stem(&rel).to_lowercase())
            .or_default()
            .push(sem.clone());
        caminhos.insert(sem.to_lowercase());
    }
    let mut novos: HashMap<String, Entrada> = HashMap::new();
    let mut hits: Vec<(PathBuf, BTreeSet<String>)> = Vec::new();
    let mut misses: Vec<(PathBuf, String, u64, u64)> = Vec::new();
    for p in &ficheiros {
        let rel = rel_posix(raiz, p);
        let Ok(m) = fs::metadata(p) else { continue };
        let mtime = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let size = m.len();
        if let Some((hm, hs, ha)) = cache.get(&rel) {
            if *hm == mtime && *hs == size {
                hits.push((p.clone(), ha.iter().cloned().collect()));
                novos.insert(rel, (*hm, *hs, ha.clone()));
                continue;
            }
        }
        misses.push((p.clone(), rel, mtime, size));
    }
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);
    let tam = misses.len().div_ceil(n).max(1);
    let extra: Vec<(PathBuf, String, u64, u64, Vec<String>)> = {
        let wikilink = &wikilink;
        let codigo = &codigo;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            for chunk in misses.chunks(tam) {
                let tx = tx.clone();
                let chunk = chunk.to_vec();
                s.spawn(move || {
                    for (p, rel, mtime, size) in chunk {
                        if let Some(alvos) = alvos_do_ficheiro(&p, wikilink, codigo) {
                            let _ = tx.send((p, rel, mtime, size, alvos));
                        }
                    }
                });
            }
            drop(tx);
        });
        rx.into_iter().collect()
    };
    for (p, rel, mtime, size, alvos) in extra {
        hits.push((p, alvos.iter().cloned().collect()));
        novos.insert(rel, (mtime, size, alvos));
    }
    let tam2 = hits.len().div_ceil(n).max(1);
    let stems = &stems;
    let caminhos = &caminhos;
    let mut out: Vec<Partido> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in hits.chunks(tam2) {
            let chunk = chunk.to_vec();
            handles.push(s.spawn(move || {
                let mut local = Vec::new();
                for (p, alvos) in &chunk {
                    local.extend(partidos_de_alvos(raiz, p, alvos, stems, caminhos));
                }
                local
            }));
        }
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .flatten()
            .collect::<Vec<_>>()
    });
    out.sort();
    if !misses.is_empty() || novos.len() != cache.len() {
        cache_save(&cache_file, &novos);
    }
    out
}

fn partidos_de_alvos(
    raiz: &Path,
    p: &Path,
    alvos: &BTreeSet<String>,
    stems: &HashMap<String, Vec<String>>,
    caminhos: &BTreeSet<String>,
) -> Vec<Partido> {
    let mut out: Vec<Partido> = Vec::new();
    let rel_ficheiro = rel_posix(raiz, p);
    let pasta = match rel_ficheiro.rfind('/') {
        Some(i) => rel_ficheiro[..i].to_lowercase(),
        None => ".".to_string(),
    };
    let pai = p.parent().unwrap_or(raiz);
    for alvo in alvos {
        let chave_base = alvo.split('#').next().unwrap_or("").trim().to_lowercase();
        let chave = chave_base
            .strip_suffix(".md")
            .unwrap_or(&chave_base)
            .to_string();
        if chave.is_empty()
            || caminhos.contains(&chave)
            || (!chave.contains('/') && stems.contains_key(&chave))
        {
            continue;
        }
        if caminhos.contains(&normpath(&juntar(&pasta, &chave))) {
            continue;
        }
        if chave.contains('/') {
            let sufixo = format!("/{chave}");
            if caminhos.iter().any(|c| c.ends_with(&sufixo)) {
                continue;
            }
        }
        let alvo_pre = alvo.split('#').next().unwrap_or("");
        let alvo_limpo = alvo_pre.trim();
        let com_md = format!(
            "{}.md",
            alvo_limpo.strip_suffix(".md").unwrap_or(alvo_limpo)
        );
        if raiz.join(alvo).exists()
            || raiz.join(&com_md).exists()
            || pai.join(alvo_pre).exists()
            || alvo.contains('{')
            || alvo.contains('<')
            || alvo.ends_with("...")
            || alvo.ends_with("nome")
        {
            continue;
        }
        let ultimo = chave.rsplit('/').next().unwrap_or(&chave);
        let correcao = match stems.get(ultimo) {
            Some(c) if c.len() == 1 && chave.contains('/') => Some(c[0].clone()),
            _ => None,
        };
        out.push((rel_ficheiro.clone(), alvo.clone(), correcao));
    }
    out
}

fn json_str(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

pub(crate) fn formatar(partidos: &[Partido], json: bool) -> String {
    if json {
        let itens: Vec<String> = partidos
            .iter()
            .map(|(f, a, c)| {
                let corr = c.as_deref().map_or("null".to_string(), json_str);
                format!("[{}, {}, {}]", json_str(f), json_str(a), corr)
            })
            .collect();
        return format!("[{}]\n", itens.join(", "));
    }
    partidos
        .iter()
        .map(|(f, a, c)| format!("{f}\t{a}\t{}\n", c.as_deref().unwrap_or("")))
        .collect()
}

pub fn run(args: &[String]) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    if let Some(a) = args
        .iter()
        .find(|a| a.starts_with("--") && *a != "--json" && !a.starts_with("--root"))
    {
        eprintln!("kf links-check: argumento inválido: {a}");
        eprintln!("uso: kf links-check [--root DIR] [--json]");
        return 2;
    }
    let raiz = cli::valor(args, "--root")
        .map(PathBuf::from)
        .unwrap_or_else(vault_root);
    if !raiz.is_dir() {
        eprintln!("kf links-check: raiz inexistente: {}", raiz.display());
        return 2;
    }
    print!("{}", formatar(&links_partidos(&raiz), json));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(ficheiros: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (rel, texto) in ficheiros {
            let p = d.path().join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, texto.replace("@(", "[[").replace(")@", "]]")).unwrap();
        }
        d
    }

    fn partidos(ficheiros: &[(&str, &str)]) -> Vec<Partido> {
        let d = vault(ficheiros);
        links_partidos(d.path())
    }

    #[test]
    fn link_valido_por_stem_nao_e_partido() {
        assert!(partidos(&[("a.md", "@(b)@"), ("x/b.md", "")]).is_empty());
    }

    #[test]
    fn link_inexistente_e_partido() {
        let r = partidos(&[("a.md", "@(nada)@")]);
        assert_eq!(r, vec![("a.md".into(), "nada".into(), None)]);
    }

    #[test]
    fn alias_e_ancora_ignorados() {
        assert!(partidos(&[("a.md", "@(b#sec|texto)@ @(b.md)@"), ("b.md", "")]).is_empty());
    }

    #[test]
    fn maiusculas_resolvem() {
        assert!(partidos(&[("a.md", "@(B)@"), ("b.md", "")]).is_empty());
    }

    #[test]
    fn codigo_e_ignorado() {
        let r = partidos(&[("a.md", "`@(x)@`\n```\n@(y)@\n```\n@(z)@")]);
        assert_eq!(r, vec![("a.md".into(), "z".into(), None)]);
    }

    #[test]
    fn caminho_relativo_ao_ficheiro() {
        assert!(partidos(&[("p/a.md", "@(../q/b)@"), ("q/b.md", "")]).is_empty());
    }

    #[test]
    fn caminho_parcial_por_sufixo() {
        assert!(partidos(&[("a.md", "@(q/b)@"), ("x/q/b.md", "")]).is_empty());
    }

    #[test]
    fn correcao_trivial_com_stem_unico() {
        let r = partidos(&[("a.md", "@(errado/b)@"), ("x/b.md", "")]);
        assert_eq!(
            r,
            vec![("a.md".into(), "errado/b".into(), Some("x/b".into()))]
        );
    }

    #[test]
    fn sem_correcao_com_stems_repetidos() {
        let r = partidos(&[("a.md", "@(errado/b)@"), ("x/b.md", ""), ("y/b.md", "")]);
        assert_eq!(r, vec![("a.md".into(), "errado/b".into(), None)]);
    }

    #[test]
    fn placeholders_ignorados() {
        assert!(partidos(&[("a.md", "@({x})@ @(<y>)@ @(etc...)@ @(o-nome)@")]).is_empty());
    }

    #[test]
    fn pastas_ignoradas_nao_contam() {
        assert!(partidos(&[(".claude/a.md", "@(nada)@"), ("arquivo/b.md", "@(nada)@")]).is_empty());
    }

    #[test]
    fn alvo_repetido_conta_uma_vez() {
        assert_eq!(partidos(&[("a.md", "@(n)@ @(n)@")]).len(), 1);
    }

    #[test]
    fn barra_final_do_alias_em_tabela() {
        assert!(partidos(&[("a.md", "@(b\\|x)@"), ("b.md", "")]).is_empty());
    }

    #[test]
    fn ficheiro_nao_md_existente_resolve() {
        assert!(partidos(&[("a.md", "@(img.png)@"), ("img.png", "")]).is_empty());
    }

    #[test]
    fn normpath_como_posixpath() {
        assert_eq!(normpath("./a"), "a");
        assert_eq!(normpath("p/../q/b"), "q/b");
        assert_eq!(normpath("../a"), "../a");
        assert_eq!(normpath("."), ".");
    }

    #[test]
    fn json_e_texto() {
        let p = vec![("a.md".to_string(), "x".to_string(), Some("y/x".to_string()))];
        assert_eq!(formatar(&p, true), "[[\"a.md\", \"x\", \"y/x\"]]\n");
        assert_eq!(formatar(&p, false), "a.md\tx\ty/x\n");
        assert_eq!(formatar(&[], true), "[]\n");
    }

    #[test]
    fn cache_hit_repetido_e_invalidacao_por_tamanho() {
        let d = vault(&[("a.md", "@(nada)@")]);
        let cache = tempfile::tempdir().unwrap();
        let r1 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r1, vec![("a.md".into(), "nada".into(), None)]);
        assert!(fs::read_dir(cache.path()).unwrap().count() > 0);
        let r2 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r1, r2);
        let file = cache_file_em(cache.path(), d.path());
        let mtime_antes = fs::metadata(&file).unwrap().modified().unwrap();
        let r3 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r1, r3);
        let mtime_depois = fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(mtime_antes, mtime_depois, "cache reescrito sem alterações");
        fs::write(d.path().join("a.md"), "[[nada]] [[outro]]").unwrap();
        let r4 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r4.len(), 2);
    }

    #[test]
    fn cache_invalidacao_por_mtime_com_tamanho_igual() {
        use std::time::{Duration, SystemTime};
        let d = vault(&[("a.md", "@(aaa)@")]);
        let cache = tempfile::tempdir().unwrap();
        let r1 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r1, vec![("a.md".into(), "aaa".into(), None)]);
        let p = d.path().join("a.md");
        fs::write(&p, "[[bbb]]").unwrap();
        let futuro = SystemTime::now() + Duration::from_secs(5);
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_times(fs::FileTimes::new().set_modified(futuro))
            .unwrap();
        let r2 = links_partidos_com_cache(d.path(), Some(cache.path()));
        assert_eq!(r2, vec![("a.md".into(), "bbb".into(), None)]);
    }

    #[test]
    fn argumento_invalido_e_raiz_inexistente_dao_rc_2() {
        assert_eq!(run(&["--x".to_string()]), 2);
        assert_eq!(
            run(&["--root".to_string(), "/nao/existe/xyz".to_string()]),
            2
        );
    }
}
