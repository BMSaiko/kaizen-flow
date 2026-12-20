use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const AMOSTRA_MINIMA: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Amostra {
    pub slug: String,
    pub escopo: usize,
    pub passos: usize,
}

pub fn contar_passos(texto: &str) -> usize {
    crate::sp_report::section(texto, "7")
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            let digitos = t.chars().take_while(char::is_ascii_digit).count();
            digitos > 0 && t[digitos..].starts_with(['.', ')'])
        })
        .count()
}

pub fn contar_escopo(texto: &str) -> usize {
    let Ok(fm) = crate::frontmatter::parse(texto) else {
        return 0;
    };
    crate::frontmatter::parse_list(fm.get("escopo")).len()
}

pub fn slugs_citados<'a>(handoffs: &[String], slugs: &'a [String]) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for s in slugs {
        if handoffs.iter().any(|h| h.contains(s.as_str())) && !out.contains(&s.as_str()) {
            out.push(s);
        }
    }
    out
}

fn percentil(valores: &mut [usize], p: f64) -> usize {
    valores.sort_unstable();
    let i = ((valores.len() as f64 - 1.0) * p).round() as usize;
    valores[i.min(valores.len() - 1)]
}

pub fn limiares(amostra: &[Amostra]) -> Option<Value> {
    if amostra.len() < AMOSTRA_MINIMA {
        return None;
    }
    let mut escopo: Vec<usize> = amostra.iter().map(|a| a.escopo).collect();
    let mut passos: Vec<usize> = amostra.iter().map(|a| a.passos).collect();
    Some(json!({
        "ficheirosMedia": percentil(&mut escopo.clone(), 0.25).max(1),
        "ficheirosGrande": percentil(&mut escopo, 0.5).max(2),
        "passosGrande": percentil(&mut passos, 0.5).max(2),
    }))
}

fn ler_handoffs(dirs: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".md") || n.ends_with(".md.claimed") {
                if let Ok(t) = std::fs::read_to_string(e.path()) {
                    out.push(t);
                }
            }
        }
    }
    out
}

pub fn medir(handoffs: &[String], sps: &[(String, String)]) -> Vec<Amostra> {
    let slugs: Vec<String> = sps.iter().map(|(s, _)| s.clone()).collect();
    slugs_citados(handoffs, &slugs)
        .into_iter()
        .filter_map(|s| {
            let (_, texto) = sps.iter().find(|(x, _)| x == s)?;
            Some(Amostra {
                slug: s.to_string(),
                escopo: contar_escopo(texto),
                passos: contar_passos(texto),
            })
        })
        .collect()
}

fn gravar(repo: &Path, novos: &Value) -> Result<PathBuf, String> {
    let path = repo.join("kaizen.config.json");
    let mut cfg: Map<String, Value> = match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("config inválida: {e}"))?,
        Err(_) => Map::new(),
    };
    let mut j = cfg
        .get("janela")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(o) = novos.as_object() {
        for (k, v) in o {
            j.insert(k.clone(), v.clone());
        }
    }
    cfg.insert("janela".into(), Value::Object(j));
    let texto = serde_json::to_string_pretty(&Value::Object(cfg)).map_err(|e| e.to_string())?;
    std::fs::write(&path, texto + "\n").map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut medir_flag = false;
    let mut gravar_flag = false;
    let mut repo: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--medir" => medir_flag = true,
            "--gravar" => gravar_flag = true,
            "--handoffs" | "--repo" => {
                let Some(v) = args.get(i + 1) else {
                    return (
                        String::new(),
                        format!("kf sp-janela: {} sem valor\n", args[i]),
                        2,
                    );
                };
                if args[i] == "--repo" {
                    repo = Some(PathBuf::from(v));
                } else {
                    dirs.push(PathBuf::from(v));
                }
                i += 1;
            }
            o => {
                return (
                    String::new(),
                    format!("kf sp-janela: argumento desconhecido {o}\n"),
                    2,
                )
            }
        }
        i += 1;
    }
    if !medir_flag {
        return (
            String::new(),
            "usage: kf sp-janela --medir [--handoffs DIR]... [--repo DIR] [--gravar]\n".into(),
            2,
        );
    }
    let repo = repo
        .or_else(kf_wt::root::git_toplevel_cwd)
        .unwrap_or_else(|| PathBuf::from("."));
    if dirs.is_empty() {
        let raiz = kf_config::sp_root(&kf_config::ler(&repo));
        dirs.push(repo.join(raiz).join("handoffs"));
    }
    let handoffs = ler_handoffs(&dirs);
    let sps: Vec<(String, String)> = crate::sp_resolve::central_sps()
        .into_iter()
        .filter_map(|s| Some((s.slug, std::fs::read_to_string(&s.path).ok()?)))
        .collect();
    let amostra = medir(&handoffs, &sps);
    let mut out = format!(
        "handoffs lidos: {} · SPs citados: {} (mínimo {AMOSTRA_MINIMA})\n",
        handoffs.len(),
        amostra.len()
    );
    for a in &amostra {
        out.push_str(&format!(
            "  {} escopo={} passos={}\n",
            a.slug, a.escopo, a.passos
        ));
    }
    match limiares(&amostra) {
        None => out.push_str(
            "amostra insuficiente: limiares de kaizen.config.json (janela) ficam nos defeitos\n",
        ),
        Some(l) => {
            out.push_str(&format!("limiares medidos: {l}\n"));
            if gravar_flag {
                match gravar(&repo, &l) {
                    Ok(p) => out.push_str(&format!("gravado em {}\n", p.display())),
                    Err(e) => return (out, format!("erro: {e}\n"), 1),
                }
            }
        }
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amostra(n: usize) -> Vec<Amostra> {
        (1..=n)
            .map(|i| Amostra {
                slug: format!("s{i}"),
                escopo: i * 2,
                passos: i + 4,
            })
            .collect()
    }

    #[test]
    fn passos_contados_so_na_seccao_7() {
        let t = "## 6. Seams\n1. nao\n## 7. Steps\n1. a\n2) b\ntexto\n10. c\n## 8. Done\n1. nao\n";
        assert_eq!(contar_passos(t), 3);
    }

    #[test]
    fn escopo_contado_do_frontmatter() {
        let t = "---\nslug: x\nescopo: [a/**, b.rs]\n---\n# x\n";
        assert_eq!(contar_escopo(t), 2);
        assert_eq!(contar_escopo("sem frontmatter"), 0);
    }

    #[test]
    fn amostra_pequena_nao_gera_limiares() {
        assert!(limiares(&amostra(AMOSTRA_MINIMA - 1)).is_none());
        assert!(limiares(&amostra(AMOSTRA_MINIMA)).is_some());
    }

    #[test]
    fn limiares_na_fronteira_da_amostra() {
        let l = limiares(&amostra(5)).unwrap();
        assert_eq!(l["ficheirosGrande"], 6);
        assert_eq!(l["ficheirosMedia"], 4);
        assert_eq!(l["passosGrande"], 7);
    }

    #[test]
    fn slugs_citados_sem_duplicados() {
        let hs = vec![
            "trabalho em alpha-1 e alpha-1".to_string(),
            "beta".to_string(),
        ];
        let slugs = vec![
            "alpha-1".to_string(),
            "gama".to_string(),
            "beta".to_string(),
        ];
        assert_eq!(slugs_citados(&hs, &slugs), vec!["alpha-1", "beta"]);
    }

    #[test]
    fn gravar_preserva_outras_chaves() {
        let d = std::env::temp_dir().join(format!("kf-janela-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("kaizen.config.json"), r#"{"userName":"x"}"#).unwrap();
        gravar(&d, &json!({"ficheirosGrande": 9})).unwrap();
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(d.join("kaizen.config.json")).unwrap())
                .unwrap();
        assert_eq!(v["userName"], "x");
        assert_eq!(v["janela"]["ficheirosGrande"], 9);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn run_sem_medir_devolve_uso() {
        assert_eq!(run(&[]).2, 2);
        assert_eq!(run(&["--x".into()]).2, 2);
    }
}
