//! `kf sp-resumo`: porte de `core/scripts/sp-resumo.py` (resumo de 1 ecrã de um SP, só leitura).

use crate::frontmatter::parse;
use crate::gates::parse_gates;
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::pytext::{is_space, splitlines, strip};
use crate::schema::{extra, sections};
use crate::sp_list::{collect, Sp};
use regex::Regex;
use std::path::Path;

const LARGURA: usize = 100;
const MAX_LINHAS: usize = 40;
const FRAGMENTO_MIN: usize = 6;

fn corta(linha: &str) -> String {
    let l = linha.trim_end_matches(is_space);
    if l.chars().count() <= LARGURA {
        l.to_string()
    } else {
        format!("{}…", l.chars().take(LARGURA - 1).collect::<String>())
    }
}

fn itens(corpo: &str, maximo: usize) -> Vec<String> {
    splitlines(corpo)
        .into_iter()
        .filter(|x| !strip(x).is_empty())
        .map(corta)
        .take(maximo)
        .collect()
}

fn nome_ficheiro(r: &str) -> &str {
    r.split('/')
        .rfind(|p| !p.is_empty() && *p != ".")
        .unwrap_or("")
}

fn tem_data(s: &str) -> bool {
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")
        .expect("regex fixa válida")
        .is_match(s)
}

/// `sp_list.normalize_ref`: slug, nome de ficheiro (com `.md` e/ou data) ou fragmento único.
pub fn normalize_ref(sps: &[Sp], r: &str) -> String {
    if sps.iter().any(|s| s.slug == r) {
        return r.to_string();
    }
    let nome = nome_ficheiro(r);
    let base = nome.strip_suffix(".md").unwrap_or(nome);
    let sem_data = Regex::new(r"-[0-9]{4}-[0-9]{2}-[0-9]{2}$")
        .expect("regex fixa válida")
        .replace(base, "")
        .into_owned();
    for cand in [base, sem_data.as_str()] {
        if sps.iter().any(|s| s.slug == cand) {
            return cand.to_string();
        }
    }
    if base.chars().count() < FRAGMENTO_MIN || base.contains('/') || tem_data(base) {
        return r.to_string();
    }
    let achados: Vec<&Sp> = sps.iter().filter(|s| s.slug.contains(base)).collect();
    if achados.len() == 1 {
        achados[0].slug.clone()
    } else {
        r.to_string()
    }
}

fn filhos(sps: &[Sp], sp: &Sp) -> Vec<String> {
    let mut kids: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.project == sp.project && s.parent == sp.slug)
        .collect();
    kids.sort_by(|a, b| (a.depends_on.len(), &a.slug).cmp(&(b.depends_on.len(), &b.slug)));
    kids.iter()
        .map(|k| {
            let dep = if k.depends_on.is_empty() {
                "sem dependências".to_string()
            } else {
                format!("depende de {}", k.depends_on.join(", "))
            };
            corta(&format!("  {} [{}] {dep}", k.slug, k.status))
        })
        .collect()
}

type Parte = (String, Vec<String>);

fn render(slug: &str, partes: Vec<Parte>) -> (i32, String) {
    let mut saida = vec![format!("RESUMO · {slug}")];
    let mut faltas: Vec<String> = Vec::new();
    for (titulo, linhas) in partes {
        let linhas = if linhas.is_empty() {
            faltas.push(titulo.split(" (").next().unwrap_or("").to_string());
            vec!["(em falta)".to_string()]
        } else {
            linhas
        };
        saida.push(format!("{titulo}:"));
        for x in linhas {
            saida.push(if x.is_empty() || x.starts_with([' ', '-']) {
                x
            } else {
                format!("  {x}")
            });
        }
    }
    let falta = corta(&format!("FALTA matéria: {}", faltas.join(", ")));
    if !faltas.is_empty() {
        saida.push(falta.clone());
    }
    if saida.len() > MAX_LINHAS {
        saida.truncate(MAX_LINHAS - 1);
        saida.push(if faltas.is_empty() {
            "…".to_string()
        } else {
            falta
        });
    }
    (i32::from(!faltas.is_empty()), saida.join("\n"))
}

fn resumo(root: &Path, slug: &str, project: &str) -> (i32, String) {
    let mut avisos = String::new();
    let sps = collect(root, true, &mut avisos);
    let found: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.slug == slug && (project.is_empty() || s.project == project))
        .collect();
    if found.len() != 1 {
        return (
            1,
            format!(
                "SP '{slug}' {}",
                if found.is_empty() {
                    "não encontrado"
                } else {
                    "ambíguo (usar --project)"
                }
            ),
        );
    }
    let sp = found[0];
    let Ok(texto) = std::fs::read(&sp.path)
        .map_err(|e| e.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
    else {
        return (1, format!("SP '{slug}' não legível"));
    };
    let fm = parse(&texto).unwrap_or_default();
    let sec = sections(&texto);
    let sec_txt = |n: usize| sec.get(&n).map_or("", String::as_str);
    let mae = fm.get("kind") == Some("program");
    let cmds: Vec<String> = parse_gates(&texto)
        .iter()
        .map(|g| corta(&format!("- {}", strip(&g.cmd))))
        .collect();

    let decisoes = extra(&texto, "Decisões");
    let fora: Vec<String> = splitlines(&decisoes)
        .into_iter()
        .filter(|x| {
            strip(x)
                .trim_start_matches(['-', ' '])
                .to_lowercase()
                .starts_with("fora de âmbito")
        })
        .map(|x| corta(strip(x)))
        .collect();
    let mut limites = itens(sec_txt(5), 4);
    limites.extend(
        fora.iter()
            .map(|x| x.trim_start_matches(is_space).to_string()),
    );
    if !fm.texto("fora_de_escopo").is_empty() {
        limites.push(corta(&format!(
            "- Fora de escopo: {}",
            fm.texto("fora_de_escopo")
        )));
    }
    let mut destino = ["commit", "push", "pr", "merge"]
        .iter()
        .filter(|k| !fm.texto(k).is_empty())
        .map(|k| format!("{k} {}", fm.texto(k)))
        .collect::<Vec<_>>()
        .join(" · ");
    if !fm.texto("modo").is_empty() {
        destino = if destino.is_empty() {
            format!("modo {}", fm.texto("modo"))
        } else {
            format!("modo {} · {destino}", fm.texto("modo"))
        };
    }
    let mut prova = cmds;
    prova.extend(itens(sec_txt(8), 1));
    prova.truncate(4);
    limites.truncate(5);
    let mut partes: Vec<Parte> = vec![
        ("Quê".into(), itens(sec_txt(3), 2)),
        ("Porquê".into(), itens(sec_txt(1), 2)),
        ("Forma".into(), itens(sec_txt(7), if mae { 3 } else { 5 })),
        ("Limites (fora de âmbito incluído)".into(), limites),
        ("Prova (gates)".into(), prova),
        (
            "Destino e autorizações".into(),
            if destino.is_empty() {
                vec![]
            } else {
                vec![corta(&destino)]
            },
        ),
    ];
    if fm.texto("ui") == "sim" {
        partes.push(("Esboço".into(), itens(&extra(&texto, "Esboço"), 10)));
    }
    if mae {
        let mut f = filhos(&sps, sp);
        f.truncate(8);
        partes.insert(3, ("Filhos (entrega, dependências)".into(), f));
    }
    render(slug, partes)
}

fn erro(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("usage: sp-resumo.py [-h] [--project PROJECT] slug\nsp-resumo.py: error: {msg}\n"),
        2,
    )
}

/// `kf sp-resumo <slug> [--project P] --root R` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => {
            return (
                "usage: sp-resumo.py [-h] [--project PROJECT] slug\n".to_string(),
                String::new(),
                0,
            )
        }
        Err(e) => return erro(&e),
    };
    let Some(root) = a.get("root") else {
        return (
            String::new(),
            "kf sp-resumo: sem --root (a raiz por omissão fica no Python)\n".to_string(),
            2,
        );
    };
    let root = Path::new(root);
    let mut avisos = String::new();
    let slug = normalize_ref(&collect(root, true, &mut avisos), &a.posicionais[0]);
    let (rc, texto) = resumo(root, &slug, a.get("project").unwrap_or(""));
    (format!("{texto}\n"), String::new(), rc)
}
