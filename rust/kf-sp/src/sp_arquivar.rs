//! `kf sp-arquivar`: move SPs Done nomeados da pasta central para `_archive/sps/` do vault.

use crate::encadeamento::relocate;
use crate::sp_resolve;
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: kf sp-arquivar SP [SP...] [--project P] [--root VAULT] [--apply] [-h]\nmove SPs Done nomeados (slug ou ficheiro, com ou sem .md) da central (KF_SP_ROOT) para <vault>/_archive/sps/<projeto>/<ficheiro>.md.\ndefault é dry-run; --apply move. --project estreita a procura a um projeto. Destino existente salta com aviso.\n";

#[derive(Debug)]
struct Opcoes {
    nomes: Vec<String>,
    projeto: Option<String>,
    root: PathBuf,
    apply: bool,
}

fn stem(nome: &str) -> &str {
    nome.strip_suffix(".md").unwrap_or(nome)
}

/// Resolve cada nome para `<central>/<projeto>/Done/<stem>.md`; erros listam ausentes e ambíguos.
pub fn resolve(
    central: &Path,
    nomes: &[String],
    projeto: Option<&str>,
) -> Result<Vec<(PathBuf, String)>, String> {
    let projs: Vec<String> = match projeto {
        Some(p) => vec![p.to_string()],
        None => std::fs::read_dir(central)
            .map(|rd| {
                let mut nomes: Vec<String> = rd
                    .flatten()
                    .filter_map(|e| {
                        let nome = e.file_name().to_string_lossy().into_owned();
                        if e.path().is_dir() && !nome.starts_with('_') {
                            Some(nome)
                        } else {
                            None
                        }
                    })
                    .collect();
                nomes.sort();
                nomes
            })
            .unwrap_or_default(),
    };
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut erros: Vec<String> = Vec::new();
    for nome in nomes {
        let s = stem(nome);
        let mut alvos: Vec<(PathBuf, String)> = Vec::new();
        for p in &projs {
            let cand = central.join(p).join("Done").join(format!("{s}.md"));
            if cand.is_file() {
                alvos.push((cand, p.clone()));
            }
        }
        match alvos.len() {
            0 => erros.push(format!("não encontrado: {nome}")),
            1 => {
                let alvo = alvos.pop().unwrap();
                if !out.contains(&alvo) {
                    out.push(alvo);
                }
            }
            _ => {
                let projs: Vec<&str> = alvos.iter().map(|(_, p)| p.as_str()).collect();
                erros.push(format!("ambíguo: {nome} ({})", projs.join(", ")));
            }
        }
    }
    if !erros.is_empty() {
        return Err(erros.join("\n"));
    }
    Ok(out)
}

fn destino(root: &Path, projeto: &str, path: &Path) -> PathBuf {
    let nome = path.file_name().unwrap_or_default();
    root.join("_archive").join("sps").join(projeto).join(nome)
}

fn parse(args: &[String]) -> Result<Opcoes, (String, i32)> {
    let mut nomes: Vec<String> = Vec::new();
    let mut projeto: Option<String> = None;
    let mut root: Option<PathBuf> = None;
    let mut apply = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err((format!("erro: --project exige valor\n{USAGE}"), 1));
                };
                projeto = Some(v.to_string());
            }
            "--root" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err((format!("erro: --root exige valor\n{USAGE}"), 1));
                };
                root = Some(PathBuf::from(v));
            }
            "--apply" => apply = true,
            "-h" | "--help" => return Err((USAGE.to_string(), 0)),
            s if s.starts_with("--") => {
                return Err((format!("erro: flag desconhecida {s}\n{USAGE}"), 1));
            }
            s => nomes.push(s.to_string()),
        }
        i += 1;
    }
    if nomes.is_empty() {
        return Err((format!("erro: exige pelo menos um SP\n{USAGE}"), 1));
    }
    let root = root
        .unwrap_or_else(|| kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")));
    Ok(Opcoes {
        nomes,
        projeto,
        root,
        apply,
    })
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = match parse(args) {
        Ok(o) => o,
        Err((e, rc)) => return (e, String::new(), rc),
    };
    let central = sp_resolve::sp_root();
    run_com(&central, &opts)
}

fn run_com(central: &Path, opts: &Opcoes) -> (String, String, i32) {
    let sel = match resolve(central, &opts.nomes, opts.projeto.as_deref()) {
        Ok(sel) => sel,
        Err(e) => return (format!("erro: {e}\n{USAGE}"), String::new(), 1),
    };
    let mut out = String::new();
    let mut arquivados = 0usize;
    let mut saltados = 0usize;
    for (path, projeto) in &sel {
        let dst = destino(&opts.root, projeto, path);
        let nome = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if dst.exists() {
            saltados += 1;
            out.push_str(&format!(
                "aviso: destino existe, salta {projeto}/{nome}: {}\n",
                dst.display()
            ));
            continue;
        }
        if opts.apply {
            match relocate(path, &dst) {
                Ok(()) => {
                    arquivados += 1;
                    out.push_str(&format!("arquivado {projeto}/{nome}\n"));
                }
                Err(e) => {
                    out.push_str(&format!("erro: {}: {e}\n", path.display()));
                    return (out, String::new(), 1);
                }
            }
        } else {
            out.push_str(&format!("arquivaria {projeto}/{nome}\n"));
        }
    }
    let escopo = opts
        .projeto
        .as_ref()
        .map(|p| format!(" do projeto {p}"))
        .unwrap_or_default();
    if opts.apply {
        out.push_str(&format!(
            "arquivados: {arquivados} de {} SP(s) selecionados{escopo}{}\n",
            sel.len(),
            if saltados > 0 {
                format!(", {saltados} saltado(s)")
            } else {
                String::new()
            },
        ));
    } else {
        out.push_str(&format!(
            "dry-run: {} SP(s) selecionados (--apply para mover){escopo}\n",
            sel.len(),
        ));
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn opts(root: &Path, apply: bool) -> Opcoes {
        Opcoes {
            nomes: vec![],
            projeto: None,
            root: root.to_path_buf(),
            apply,
        }
    }

    fn sp(dir: &Path, nome: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{nome}.md"));
        std::fs::write(&path, "---\nstatus: Done\n---\n\n# SP\n").unwrap();
        path
    }

    fn nomes(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn resolve_encontra_por_slug_e_por_ficheiro_com_md() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        sp(&base.join("alpha/Done"), "um");
        sp(&base.join("beta/Done"), "dois");

        let r = resolve(&base, &nomes(&["um", "dois.md"]), None).unwrap();
        let alvos: Vec<_> = r
            .iter()
            .map(|(p, proj)| {
                (
                    proj.clone(),
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(
            alvos,
            vec![
                ("alpha".to_string(), "um.md".to_string()),
                ("beta".to_string(), "dois.md".to_string()),
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_ausente_e_ambiguo_falham_e_project_estreita() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-amb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        sp(&base.join("alpha/Done"), "rep");
        sp(&base.join("beta/Done"), "rep");

        let e = resolve(&base, &nomes(&["desconhecido"]), None).unwrap_err();
        assert!(e.contains("não encontrado: desconhecido"), "{e}");

        let e = resolve(&base, &nomes(&["rep"]), None).unwrap_err();
        assert!(e.contains("ambíguo: rep (alpha, beta)"), "{e}");

        let r = resolve(&base, &nomes(&["rep"]), Some("beta")).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].1, "beta");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn run_dry_run_e_apply_movem_e_colisao_salta() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let central = base.join("central");
        let vault = base.join("vault");
        sp(&central.join("alpha/Done"), "alvo");
        sp(&central.join("alpha/Done"), "outro");

        let mut o = opts(&vault, false);
        o.nomes = nomes(&["alvo"]);
        let (out, _, rc) = run_com(&central, &o);
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("arquivaria alpha/alvo"), "{out}");
        assert!(!out.contains("outro"), "{out}");
        assert!(central.join("alpha/Done/alvo.md").is_file());

        let mut o = opts(&vault, true);
        o.nomes = nomes(&["alvo"]);
        let (out, _, rc) = run_com(&central, &o);
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("arquivado alpha/alvo"), "{out}");
        assert!(!central.join("alpha/Done/alvo.md").exists());
        assert!(vault.join("_archive/sps/alpha/alvo.md").is_file());
        assert!(central.join("alpha/Done/outro.md").is_file());

        sp(&central.join("alpha/Done"), "colide");
        std::fs::write(vault.join("_archive/sps/alpha/colide.md"), "# colisão").unwrap();
        let mut o = opts(&vault, true);
        o.nomes = nomes(&["colide"]);
        let (out, _, rc) = run_com(&central, &o);
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("salta alpha/colide"), "{out}");
        assert!(central.join("alpha/Done/colide.md").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_rejeita_flags_moreiras_e_sem_nomes() {
        let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
        assert_eq!(parse(&s(&[])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--project"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--root"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--extra"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--bogus"])).unwrap_err().1, 1);
        let ok = parse(&s(&[
            "um",
            "dois.md",
            "--project",
            "p",
            "--root",
            "/tmp",
            "--apply",
        ]))
        .unwrap();
        assert_eq!(ok.nomes, nomes(&["um", "dois.md"]));
        assert_eq!(ok.projeto.as_deref(), Some("p"));
        assert!(ok.apply);
        let help = parse(&s(&["-h"])).unwrap_err();
        assert_eq!(help.1, 0);
        assert!(help.0.contains("usage:"));
    }
}
