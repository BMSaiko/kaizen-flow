//! `kf sp-arquivar`: move SPs Done com mais de N dias da pasta central para `_archive/sps/` do vault.

use crate::encadeamento::relocate;
use crate::frontmatter;
use crate::sp_list::{parse_date, Data};
use crate::sp_resolve;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: kf sp-arquivar [--dias N] [--project P] [--root VAULT] [--apply] [-h]\nmove SPs Done com idade >= N dias (default 30) da central (KF_SP_ROOT) para <vault>/_archive/sps/<projeto>/<ficheiro>.md.\ndefault é dry-run; --apply move. Idade: frontmatter `updated`, senão `created`, senão mtime.\n";

const DIAS_DEFAULT: i64 = 30;

#[derive(Debug)]
struct Opcoes {
    dias: i64,
    projeto: Option<String>,
    root: PathBuf,
    apply: bool,
}

fn hoje() -> Data {
    let seg = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    Data::de_epoca(seg)
}

/// Idade em dias de um SP Done: `updated`, senão `created`, senão mtime do ficheiro.
pub fn idade_dias(path: &Path, hoje: Data) -> Option<i64> {
    let d = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| frontmatter::parse(&t).ok())
        .and_then(|fm| {
            fm.get("updated")
                .and_then(parse_date)
                .or_else(|| fm.get("created").and_then(parse_date))
        });
    let d = d.or_else(|| {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|dur| Data::de_epoca(dur.as_secs()))
    })?;
    Some(hoje.dias() - d.dias())
}

/// SPs Done elegíveis (idade >= `dias`), ordenados por projeto e caminho.
pub fn elegiveis(
    central: &Path,
    dias: i64,
    projeto: Option<&str>,
    hoje: Data,
) -> Vec<(PathBuf, String, i64)> {
    let mut out = Vec::new();
    let Ok(projs) = std::fs::read_dir(central) else {
        return out;
    };
    for proj in projs.flatten() {
        let pdir = proj.path();
        let nome = proj.file_name().to_string_lossy().into_owned();
        if !pdir.is_dir() || nome.starts_with('_') {
            continue;
        }
        if projeto.is_some_and(|p| p != nome) {
            continue;
        }
        let done = pdir.join("Done");
        let Ok(files) = std::fs::read_dir(&done) else {
            continue;
        };
        for f in files.flatten() {
            let path = f.path();
            let fname = f.file_name().to_string_lossy().into_owned();
            if !fname.ends_with(".md") || fname == "MOC.md" {
                continue;
            }
            if let Some(idade) = idade_dias(&path, hoje) {
                if idade >= dias {
                    out.push((path, nome.clone(), idade));
                }
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    out
}

fn destino(root: &Path, projeto: &str, path: &Path) -> PathBuf {
    let nome = path.file_name().unwrap_or_default();
    root.join("_archive").join("sps").join(projeto).join(nome)
}

fn parse(args: &[String]) -> Result<Opcoes, (String, i32)> {
    let mut dias = DIAS_DEFAULT;
    let mut projeto: Option<String> = None;
    let mut root: Option<PathBuf> = None;
    let mut apply = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dias" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return Err((format!("erro: --dias exige valor\n{USAGE}"), 1));
                };
                dias = v
                    .parse::<i64>()
                    .map_err(|_| (format!("erro: --dias exige um número: {v}\n{USAGE}"), 1))?;
                if dias < 0 {
                    return Err((
                        format!("erro: --dias não pode ser negativo: {v}\n{USAGE}"),
                        1,
                    ));
                }
            }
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
            s => return Err((format!("erro: argumento a mais: {s}\n{USAGE}"), 1)),
        }
        i += 1;
    }
    let root = root
        .unwrap_or_else(|| kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")));
    Ok(Opcoes {
        dias,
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
    let sel = elegiveis(central, opts.dias, opts.projeto.as_deref(), hoje());
    let mut out = String::new();
    let mut arquivados = 0usize;
    let mut saltados = 0usize;
    for (path, projeto, idade) in &sel {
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
                    out.push_str(&format!("arquivado {projeto}/{nome} ({idade}d)\n"));
                }
                Err(e) => {
                    out.push_str(&format!("erro: {}: {e}\n", path.display()));
                    return (out, String::new(), 1);
                }
            }
        } else {
            out.push_str(&format!("arquivaria {projeto}/{nome} ({idade}d)\n"));
        }
    }
    if opts.apply {
        out.push_str(&format!(
            "arquivados: {arquivados} de {} SP(s) Done{}{}\n",
            sel.len(),
            opts.projeto
                .as_ref()
                .map(|p| format!(" do projeto {p}"))
                .unwrap_or_default(),
            if saltados > 0 {
                format!(", {saltados} saltado(s)")
            } else {
                String::new()
            },
        ));
    } else {
        out.push_str(&format!(
            "dry-run: {} SP(s) elegíveis (--apply para mover){}\n",
            sel.len(),
            opts.projeto
                .as_ref()
                .map(|p| format!(" do projeto {p}"))
                .unwrap_or_default(),
        ));
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn opts(root: &Path, apply: bool) -> Opcoes {
        Opcoes {
            dias: 30,
            projeto: None,
            root: root.to_path_buf(),
            apply,
        }
    }

    fn sp(dir: &Path, nome: &str, updated: Option<&str>, created: Option<&str>) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let mut fm = String::from("---\nstatus: Done\n");
        if let Some(c) = created {
            fm.push_str(&format!("created: {c}\n"));
        }
        if let Some(u) = updated {
            fm.push_str(&format!("updated: {u}\n"));
        }
        fm.push_str("---\n\n# SP\n");
        let path = dir.join(format!("{nome}.md"));
        std::fs::write(&path, fm).unwrap();
        path
    }

    fn hoje_fixo() -> Data {
        Data(2026, 12, 16)
    }

    #[test]
    fn idade_prefere_updated_senao_created_senao_mtime() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-idade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let done = base.join("proj/Done");
        let p1 = sp(
            &done,
            "p1",
            Some("2026-12-01T00:00:00Z"),
            Some("2026-11-01T00:00:00Z"),
        );
        let p2 = sp(&done, "p2", None, Some("2026-12-10T00:00:00Z"));
        let p3 = sp(&done, "p3", None, None);
        std::fs::write(&p3, "---\nstatus: Done\n---\n").unwrap();
        let h = hoje_fixo();
        assert_eq!(idade_dias(&p1, h), Some(15));
        assert_eq!(idade_dias(&p2, h), Some(6));
        let idade3 = idade_dias(&p3, h).expect("mtime como último recurso");
        assert!(idade3 <= 1, "mtime de agora: {idade3}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn elegiveis_filtra_por_idade_projeto_e_ignora_moc() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-eleg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let h = hoje_fixo();
        sp(
            &base.join("alpha/Done"),
            "velho",
            Some("2026-10-01T00:00:00Z"),
            None,
        );
        sp(
            &base.join("alpha/Done"),
            "novo",
            Some("2026-12-15T00:00:00Z"),
            None,
        );
        std::fs::write(base.join("alpha/Done/MOC.md"), "# MOC").unwrap();
        sp(
            &base.join("beta/Done"),
            "velho2",
            Some("2026-09-01T00:00:00Z"),
            None,
        );
        sp(
            &base.join("alpha/TODO"),
            "em_andamento",
            Some("2026-01-01T00:00:00Z"),
            None,
        );
        std::fs::create_dir_all(base.join("_backups/Done")).unwrap();
        sp(
            &base.join("_backups/Done"),
            "ignorado",
            Some("2026-01-01T00:00:00Z"),
            None,
        );

        let todos = elegiveis(&base, 30, None, h);
        let nomes: Vec<_> = todos.iter().map(|(_, p, _)| p.clone()).collect();
        assert_eq!(nomes, vec!["alpha", "beta"]);

        let so_beta = elegiveis(&base, 30, Some("beta"), h);
        assert_eq!(so_beta.len(), 1);
        assert_eq!(so_beta[0].1, "beta");

        let nenhum = elegiveis(&base, 9999, None, h);
        assert!(nenhum.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn run_dry_run_e_apply_movem_para_o_archivo() {
        let base = std::env::temp_dir().join(format!("kf-arquivar-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let central = base.join("central");
        let vault = base.join("vault");
        sp(
            &central.join("alpha/Done"),
            "velho",
            Some("2026-10-01T00:00:00Z"),
            None,
        );
        sp(
            &central.join("alpha/Done"),
            "novo",
            Some("2026-12-15T00:00:00Z"),
            None,
        );

        let (out, _, rc) = run_com(&central, &opts(&vault, false));
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("arquivaria alpha/velho"), "{out}");
        assert!(!out.contains("novo"), "{out}");
        assert!(central.join("alpha/Done/velho.md").is_file());

        let (out, _, rc) = run_com(&central, &opts(&vault, true));
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("arquivado alpha/velho"), "{out}");
        assert!(!central.join("alpha/Done/velho.md").exists());
        assert!(vault.join("_archive/sps/alpha/velho.md").is_file());
        assert!(central.join("alpha/Done/novo.md").is_file());

        sp(
            &central.join("alpha/Done"),
            "colide",
            Some("2026-10-01T00:00:00Z"),
            None,
        );
        std::fs::write(vault.join("_archive/sps/alpha/colide.md"), "# colisão").unwrap();
        let (out, _, rc) = run_com(&central, &opts(&vault, true));
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("salta alpha/colide"), "{out}");
        assert!(central.join("alpha/Done/colide.md").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_rejeita_flags_moreiras() {
        let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
        assert_eq!(parse(&s(&["--dias"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--dias", "x"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--dias", "-1"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--extra"])).unwrap_err().1, 1);
        assert_eq!(parse(&s(&["--bogus"])).unwrap_err().1, 1);
        let ok = parse(&s(&[
            "--dias",
            "7",
            "--project",
            "p",
            "--root",
            "/tmp",
            "--apply",
        ]))
        .unwrap();
        assert_eq!(ok.dias, 7);
        assert_eq!(ok.projeto.as_deref(), Some("p"));
        assert!(ok.apply);
        let help = parse(&s(&["-h"])).unwrap_err();
        assert_eq!(help.1, 0);
        assert!(help.0.contains("usage:"));
    }
}
