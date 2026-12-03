//! `kf sp-escalao`: porte de `core/scripts/sp-escalao.py` (escalão de uma tarefa e comando `sp-new`).

use crate::pyargs::{parse, py_float, py_int, Opt, AJUDA};

const ESCALOES: [&str; 3] = ["pequena", "media", "grande"];
const RISCOS: [&str; 3] = ["baixo", "medio", "alto"];

pub fn classificar(ficheiros: i64, risco: &str, horas: f64) -> &'static str {
    if ficheiros > 15 || horas > 8.0 || (risco == "alto" && ficheiros > 5) {
        "grande"
    } else if ficheiros > 3 || horas > 2.0 || risco == "alto" {
        "media"
    } else {
        "pequena"
    }
}

pub fn comando(escalao: &str, project: &str, slug: &str, priority: &str) -> String {
    let base = format!("python -I scripts/sp-new.py --project {project} --priority {priority}");
    match escalao {
        "pequena" => format!("{base} --slug {slug}"),
        "media" => format!("{base} --program {slug} --children {slug}-a,{slug}-b:{slug}-a"),
        _ => format!("{base} --program {slug} --children {slug}-a,{slug}-b:{slug}-a,{slug}-c:{slug}-a+{slug}-b"),
    }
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
    let out = format!(
        "escalão: {escalao}{nota}\n{}\n",
        comando(
            escalao,
            a.get("project").unwrap_or(""),
            a.get("slug").unwrap_or(""),
            a.get("priority").unwrap_or("P2")
        )
    );
    (out, String::new(), 0)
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
