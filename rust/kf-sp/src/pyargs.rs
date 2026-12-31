//! Subconjunto do `argparse` do Python que os scripts migrados usam: opções longas com valor ou flag,
//! `--opção=valor`, abreviações únicas, posicionais, `--`, números negativos como valor e erros com rc 2.

use std::collections::{HashMap, HashSet};

/// Uma opção longa (`--nome`); `valor` false = flag (`store_true`).
pub struct Opt {
    pub nome: &'static str,
    pub valor: bool,
    pub obrigatoria: bool,
}

impl Opt {
    pub const fn value(nome: &'static str) -> Self {
        Self {
            nome,
            valor: true,
            obrigatoria: false,
        }
    }

    pub const fn switch(nome: &'static str) -> Self {
        Self {
            nome,
            valor: false,
            obrigatoria: false,
        }
    }
}

/// Resultado de [`parse`].
#[derive(Default, Debug)]
pub struct Args {
    pub valores: HashMap<String, String>,
    pub flags: HashSet<String>,
    pub posicionais: Vec<String>,
}

impl Args {
    pub fn get(&self, nome: &str) -> Option<&str> {
        self.valores.get(nome).map(String::as_str)
    }
    pub fn flag(&self, nome: &str) -> bool {
        self.flags.contains(nome)
    }
}

/// `-h`/`--help` pedido (o texto de ajuda não é reproduzido byte a byte).
pub const AJUDA: &str = "\0ajuda";

pub(crate) fn numero_negativo(s: &str) -> bool {
    let Some(r) = s.strip_prefix('-') else {
        return false;
    };
    let (i, f) = r.split_once('.').map_or((r, None), |(a, b)| (a, Some(b)));
    let dig = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    match f {
        None => dig(i),
        Some(f) => (i.is_empty() || dig(i)) && dig(f),
    }
}

fn parece_opcao(s: &str) -> bool {
    s.starts_with('-') && s.len() > 1 && !numero_negativo(s) && !s.contains(' ')
}

/// Analisa `args`; `posicionais` = nomes (para a mensagem de obrigatórios) e `n_pos_obrig` quantos são obrigatórios.
/// Erro = texto depois de `<prog>: error: ` (rc 2).
pub fn parse(
    args: &[String],
    opts: &[Opt],
    posicionais: &[&str],
    n_pos_obrig: usize,
    max_pos: usize,
) -> Result<Args, String> {
    let mut r = Args::default();
    let mut i = 0;
    let mut so_pos = false;
    let mut sobras: Vec<String> = Vec::new();
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if so_pos {
            r.posicionais.push(a.clone());
            continue;
        }
        if a == "--" {
            so_pos = true;
            continue;
        }
        if a == "-h" || a == "--help" {
            return Err(AJUDA.to_string());
        }
        if !parece_opcao(a) {
            r.posicionais.push(a.clone());
            continue;
        }
        let (chave, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (a.clone(), None),
        };
        let exato: Vec<&Opt> = opts
            .iter()
            .filter(|o| format!("--{}", o.nome) == chave)
            .collect();
        let cand: Vec<&Opt> = if !exato.is_empty() {
            exato
        } else if chave.starts_with("--") {
            opts.iter()
                .filter(|o| format!("--{}", o.nome).starts_with(&chave))
                .collect()
        } else {
            Vec::new()
        };
        match cand.as_slice() {
            [o] => {
                if o.valor {
                    let v = match inline {
                        Some(v) => v,
                        None => match args.get(i) {
                            Some(n) if !parece_opcao(n) && n != "--" => {
                                i += 1;
                                n.clone()
                            }
                            _ => {
                                return Err(format!("argument --{}: expected one argument", o.nome))
                            }
                        },
                    };
                    r.valores.insert(o.nome.to_string(), v);
                } else if inline.is_some() {
                    return Err(format!(
                        "argument --{}: ignored explicit argument '{}'",
                        o.nome,
                        inline.unwrap_or_default()
                    ));
                } else {
                    r.flags.insert(o.nome.to_string());
                }
            }
            [] => sobras.push(a.clone()),
            varios => {
                let nomes: Vec<String> = varios.iter().map(|o| format!("--{}", o.nome)).collect();
                return Err(format!(
                    "ambiguous option: {chave} could match {}",
                    nomes.join(", ")
                ));
            }
        }
    }
    let mut em_falta: Vec<String> = posicionais
        .iter()
        .take(n_pos_obrig)
        .skip(r.posicionais.len())
        .map(|s| (*s).to_string())
        .collect();
    em_falta.extend(
        opts.iter()
            .filter(|o| o.obrigatoria && !r.valores.contains_key(o.nome))
            .map(|o| format!("--{}", o.nome)),
    );
    if !em_falta.is_empty() {
        return Err(format!(
            "the following arguments are required: {}",
            em_falta.join(", ")
        ));
    }
    if r.posicionais.len() > max_pos {
        sobras.extend(r.posicionais.split_off(max_pos));
    }
    if !sobras.is_empty() {
        return Err(format!("unrecognized arguments: {}", sobras.join(" ")));
    }
    Ok(r)
}

/// `int(s)` do Python (espaços, sinal, `_` entre dígitos).
pub fn py_int(s: &str) -> Option<i64> {
    let t = crate::pytext::strip(s);
    let (neg, d) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if d.is_empty()
        || d.starts_with('_')
        || d.ends_with('_')
        || d.contains("__")
        || !d.chars().all(|c| c.is_ascii_digit() || c == '_')
    {
        return None;
    }
    let n: i64 = d.replace('_', "").parse().ok()?;
    Some(if neg { -n } else { n })
}

/// `float(s)` do Python (espaços, `_` entre dígitos, `inf`/`nan`).
pub(crate) fn py_float(s: &str) -> Option<f64> {
    let t = crate::pytext::strip(s);
    if t.starts_with('_')
        || t.ends_with('_')
        || t.contains("__")
        || t.contains("_.")
        || t.contains("._")
    {
        return None;
    }
    let limpo = t.replace('_', "");
    let corpo = limpo.trim_start_matches(['+', '-']);
    let ok = corpo.eq_ignore_ascii_case("inf")
        || corpo.eq_ignore_ascii_case("infinity")
        || corpo.eq_ignore_ascii_case("nan")
        || corpo
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.');
    if !ok || limpo.len() - corpo.len() > 1 {
        return None;
    }
    limpo.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| (*x).to_string()).collect()
    }
    const OPTS: [Opt; 2] = [
        Opt {
            nome: "ficheiros",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "forcar",
            valor: false,
            obrigatoria: false,
        },
    ];

    #[test]
    fn valor_inline_abreviatura_e_negativo() {
        let a = parse(&v(&["--fich=3", "x", "--forc"]), &OPTS, &["nome"], 1, 1).unwrap();
        assert_eq!(
            (a.get("ficheiros"), a.flag("forcar"), a.posicionais.clone()),
            (Some("3"), true, v(&["x"]))
        );
        assert_eq!(
            parse(&v(&["--ficheiros", "-2", "x"]), &OPTS, &["nome"], 1, 1)
                .unwrap()
                .get("ficheiros"),
            Some("-2")
        );
    }

    #[test]
    fn erros() {
        assert_eq!(
            parse(&v(&[]), &OPTS, &["nome"], 1, 1).unwrap_err(),
            "the following arguments are required: nome, --ficheiros"
        );
        assert!(parse(&v(&["--ficheiros"]), &OPTS, &[], 0, 0)
            .unwrap_err()
            .contains("expected one argument"));
        assert_eq!(
            parse(&v(&["--ficheiros", "1", "--zz", "y"]), &OPTS, &[], 0, 0).unwrap_err(),
            "unrecognized arguments: --zz y"
        );
    }

    #[test]
    fn numeros_python() {
        assert_eq!(
            (py_int(" +1_0 "), py_int("1__0"), py_int("1.5"), py_int("")),
            (Some(10), None, None, None)
        );
        assert_eq!(
            (
                py_float("1e1"),
                py_float(".5"),
                py_float("abc"),
                py_float("-inf")
            ),
            (Some(10.0), Some(0.5), None, Some(f64::NEG_INFINITY))
        );
        assert!(py_float("nan").unwrap().is_nan());
    }
}
