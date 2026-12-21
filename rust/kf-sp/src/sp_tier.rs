//! `kf sp-escalao`: porte de `core/scripts/sp-escalao.py` (escalão de uma tarefa e comando `sp-new`).

use crate::pyargs::{parse, py_float, py_int, Opt, AJUDA};

const ESCALOES: [&str; 3] = ["pequena", "media", "grande"];
const RISCOS: [&str; 3] = ["baixo", "medio", "alto"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limites {
    pub ficheiros_grande: f64,
    pub ficheiros_media: f64,
    pub horas_grande: f64,
    pub horas_media: f64,
    pub passos_grande: f64,
    pub risco_alto_ficheiros: f64,
}

impl Default for Limites {
    fn default() -> Self {
        Self::de_config(&kf_config::janela(&serde_json::Map::new()))
    }
}

impl Limites {
    pub fn de_config(j: &serde_json::Value) -> Self {
        let g = |k: &str| j.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        Self {
            ficheiros_grande: g("ficheirosGrande"),
            ficheiros_media: g("ficheirosMedia"),
            horas_grande: g("horasGrande"),
            horas_media: g("horasMedia"),
            passos_grande: g("passosGrande"),
            risco_alto_ficheiros: g("riscoAltoFicheiros"),
        }
    }

    pub fn carregar(repo: &std::path::Path) -> Self {
        Self::de_config(&kf_config::janela(&kf_config::ler(repo)))
    }
}

pub(crate) fn classificar(ficheiros: i64, risco: &str, horas: f64) -> &'static str {
    classificar_com(ficheiros, risco, horas, &Limites::default())
}

pub fn classificar_com(ficheiros: i64, risco: &str, horas: f64, l: &Limites) -> &'static str {
    let f = ficheiros as f64;
    if f > l.ficheiros_grande
        || horas > l.horas_grande
        || (risco == "alto" && f > l.risco_alto_ficheiros)
    {
        "grande"
    } else if f > l.ficheiros_media || horas > l.horas_media || risco == "alto" {
        "media"
    } else {
        "pequena"
    }
}

pub fn metrica_estourada(
    ficheiros: i64,
    risco: &str,
    horas: f64,
    passos: Option<usize>,
    l: &Limites,
) -> Option<String> {
    let f = ficheiros as f64;
    if f > l.ficheiros_grande {
        return Some(format!("{ficheiros} ficheiros > {}", l.ficheiros_grande));
    }
    if horas > l.horas_grande {
        return Some(format!("{horas} horas > {}", l.horas_grande));
    }
    if risco == "alto" && f > l.risco_alto_ficheiros {
        return Some(format!(
            "risco alto com {ficheiros} ficheiros > {}",
            l.risco_alto_ficheiros
        ));
    }
    match passos {
        Some(p) if (p as f64) > l.passos_grande => {
            Some(format!("{p} passos > {}", l.passos_grande))
        }
        _ => None,
    }
}

pub fn comando(escalao: &str, project: &str, slug: &str, priority: &str) -> String {
    let base = format!("kf sp-new --project {project} --priority {priority}");
    match escalao {
        "pequena" => format!("{base} --slug {slug}"),
        "media" => format!("{base} --program {slug} --children {slug}-a,{slug}-b:{slug}-a"),
        _ => format!("{base} --program {slug} --children {slug}-a,{slug}-b:{slug}-a,{slug}-c:{slug}-a+{slug}-b"),
    }
}

pub fn record_tier(path: &std::path::Path, tier: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rank = |t: &str| ESCALOES.iter().position(|e| *e == t);
    let started = crate::phases::front_field(&text, "status").as_deref() == Some("doing")
        || path
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "Doing");
    let current = if started {
        Some(crate::phases::escalao_de_texto(&text))
    } else {
        crate::phases::front_field(&text, "escalao")
    };
    let kept = current
        .filter(|c| rank(c) >= rank(tier))
        .unwrap_or_else(|| tier.to_string());
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(nl).map(String::from).collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return Err(format!("{}: sem frontmatter", path.display()));
    }
    let end = (1..lines.len())
        .find(|i| lines[*i].trim() == "---")
        .ok_or_else(|| format!("{}: frontmatter por fechar", path.display()))?;
    let line = format!("escalao: {kept}");
    match (1..end).find(|i| lines[*i].starts_with("escalao:")) {
        Some(i) => lines[i] = line,
        None => lines.insert(end, line),
    }
    let new = lines.join(nl);
    if new != text {
        std::fs::write(path, new).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(kept)
}

fn erro(msg: &str) -> (String, String, i32) {
    (String::new(), format!("usage: sp-escalao.py [-h] --project PROJECT --slug SLUG [--priority PRIORITY] --ficheiros FICHEIROS [--risco {{baixo,medio,alto}}] --horas HORAS [--escalao {{pequena,media,grande}}]\nsp-escalao.py: error: {msg}\n"), 2)
}

fn escolha(valor: Option<&str>, nome: &str, validos: &[&str]) -> Result<(), String> {
    match valor {
        Some(v) if !validos.contains(&v) => Err(format!(
            "argument --{nome}: invalid choice: '{v}' (choose from {})",
            validos
                .iter()
                .map(|x| format!("'{x}'"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        _ => Ok(()),
    }
}

/// `kf sp-escalao ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "slug",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "priority",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "ficheiros",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "risco",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "horas",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "escalao",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse(args, &opts, &[], 0, 0) {
        Ok(a) => a,
        Err(e) if e == AJUDA => {
            return (
                "usage: sp-escalao.py [-h] --project PROJECT --slug SLUG ...\n".to_string(),
                String::new(),
                0,
            )
        }
        Err(e) => return erro(&e),
    };
    let (Some(ficheiros_s), Some(horas_s)) = (a.get("ficheiros"), a.get("horas")) else {
        return erro("argumentos em falta");
    };
    let ficheiros = match py_int(ficheiros_s) {
        Some(n) => n,
        None => {
            return erro(&format!(
                "argument --ficheiros: invalid int value: '{ficheiros_s}'"
            ))
        }
    };
    let horas = match py_float(horas_s) {
        Some(n) => n,
        None => {
            return erro(&format!(
                "argument --horas: invalid float value: '{horas_s}'"
            ))
        }
    };
    let risco = a.get("risco");
    if let Err(e) = escolha(risco, "risco", &RISCOS)
        .and_then(|()| escolha(a.get("escalao"), "escalao", &ESCALOES))
    {
        return erro(&e);
    }
    let proposto = classificar(ficheiros, risco.unwrap_or("baixo"), horas);
    let escalao = a.get("escalao").unwrap_or(proposto);
    let nota = if escalao == proposto {
        String::new()
    } else {
        format!(" (override; proposto: {proposto})")
    };
    let mut err = String::new();
    let given = a.get("slug").unwrap_or("");
    let central = crate::sp_resolve::central_sps();
    let slug = crate::sp_summary::normalize_ref(&central, given);
    let project = a.get("project").unwrap_or("");
    if let Some(sp) = central
        .iter()
        .find(|s| s.slug == slug && s.project == project && s.status != "Done")
    {
        match record_tier(&sp.path, escalao) {
            Ok(kept) => err.push_str(&format!(
                "escalao: {kept} gravado em {}\n",
                sp.path.display()
            )),
            Err(e) => return (String::new(), format!("{e}\n"), 1),
        }
    }
    let out = format!(
        "escalão: {escalao}{nota}\n{}\n",
        comando(
            escalao,
            a.get("project").unwrap_or(""),
            a.get("slug").unwrap_or(""),
            a.get("priority").unwrap_or("P2")
        )
    );
    (out, err, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: &[&str]) -> (String, String, i32) {
        run(&s.iter().map(|x| (*x).to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn classificar_como_o_py() {
        for (f, ri, h, e) in [
            (1, "baixo", 1.0, "pequena"),
            (3, "medio", 2.0, "pequena"),
            (4, "baixo", 1.0, "media"),
            (2, "alto", 1.0, "media"),
            (16, "baixo", 1.0, "grande"),
            (6, "alto", 1.0, "grande"),
            (2, "baixo", 9.0, "grande"),
        ] {
            assert_eq!(classificar(f, ri, h), e);
        }
    }

    #[test]
    fn fronteiras_com_limites_da_config() {
        let l = Limites {
            ficheiros_grande: 10.0,
            ficheiros_media: 2.0,
            horas_grande: 4.0,
            horas_media: 1.0,
            passos_grande: 6.0,
            risco_alto_ficheiros: 3.0,
        };
        assert_eq!(classificar_com(2, "baixo", 1.0, &l), "pequena");
        assert_eq!(classificar_com(3, "baixo", 1.0, &l), "media");
        assert_eq!(classificar_com(10, "baixo", 1.0, &l), "media");
        assert_eq!(classificar_com(11, "baixo", 1.0, &l), "grande");
        assert_eq!(classificar_com(1, "baixo", 4.0, &l), "media");
        assert_eq!(classificar_com(1, "baixo", 4.5, &l), "grande");
        assert_eq!(classificar_com(4, "alto", 1.0, &l), "grande");
        assert_eq!(metrica_estourada(1, "baixo", 1.0, Some(6), &l), None);
        assert_eq!(
            metrica_estourada(1, "baixo", 1.0, Some(7), &l).as_deref(),
            Some("7 passos > 6")
        );
    }

    #[test]
    fn limites_lidos_da_config() {
        let mut c = serde_json::Map::new();
        c.insert(
            "janela".into(),
            serde_json::json!({"ficheirosGrande": 7, "horasGrande": -1}),
        );
        let l = Limites::de_config(&kf_config::janela(&c));
        assert_eq!(l.ficheiros_grande, 7.0);
        assert_eq!(l.horas_grande, 8.0);
    }

    #[test]
    fn override_e_erros() {
        let (o, _, rc) = r(&[
            "--project",
            "p",
            "--slug",
            "x",
            "--ficheiros",
            "1",
            "--horas",
            "1",
            "--escalao",
            "grande",
        ]);
        assert_eq!(rc, 0);
        assert!(
            o.starts_with("escalão: grande (override; proposto: pequena)\n")
                && o.contains("x-c:x-a+x-b")
        );
        assert_eq!(r(&[]).2, 2);
        assert_eq!(
            r(&[
                "--project",
                "p",
                "--slug",
                "x",
                "--ficheiros",
                "a",
                "--horas",
                "1"
            ])
            .2,
            2
        );
    }
}
