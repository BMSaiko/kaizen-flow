//! Porte de `ds_core.py`, `ds-validate.py`, `ds-lint.py`, `ds-export.py`, `ds-init.py` e `ds-verify.py`.

mod core;
mod lint;
mod pyfmt;
mod verify;

use pyfmt::{dumps, pypath};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub use core::{contraste, css, gerar, tailwind, validar};
pub use verify::run_verify;

type Saida = (String, String, i32);

const DESIGN_MD: &str = include_str!("design.md.tpl");

struct Args {
    pos: Vec<String>,
    opts: Vec<(String, Option<String>)>,
}

/// Mini `argparse`: `--opt v`, `--opt=v`, prefixos únicos; `Err` = uso inválido (rc 2).
fn parse(
    args: &[String],
    pos_max: usize,
    com_valor: &[&str],
    flags: &[&str],
) -> Result<Args, String> {
    let todas: Vec<&str> = com_valor.iter().chain(flags.iter()).copied().collect();
    let (mut pos, mut opts, mut i, mut fim) = (Vec::new(), Vec::new(), 0, false);
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if fim || !a.starts_with('-') || a == "-" {
            pos.push(a.clone());
            continue;
        }
        if a == "--" {
            fim = true;
            continue;
        }
        let (nome, val) = match a.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(v.to_string())),
            None => (a.clone(), None),
        };
        let cands: Vec<&&str> = todas
            .iter()
            .filter(|o| **o == nome || (nome.starts_with("--") && o.starts_with(nome.as_str())))
            .collect();
        let nome = match (cands.iter().find(|o| ***o == nome), cands.len()) {
            (Some(o), _) => **o,
            (None, 1) => *cands[0],
            _ => return Err(format!("argumento inválido: {a}")),
        };
        if flags.contains(&nome) {
            if val.is_some() {
                return Err(format!("{nome} não leva valor"));
            }
            opts.push((nome.to_string(), None));
        } else {
            let v = match val {
                Some(v) => v,
                None => {
                    let n = args
                        .get(i)
                        .ok_or_else(|| format!("{nome}: falta o valor"))?;
                    if n.starts_with('-') && n.len() > 1 && n.parse::<f64>().is_err() {
                        return Err(format!("{nome}: falta o valor"));
                    }
                    i += 1;
                    n.clone()
                }
            };
            opts.push((nome.to_string(), Some(v)));
        }
    }
    if pos.len() > pos_max {
        return Err("argumentos a mais".into());
    }
    Ok(Args { pos, opts })
}

impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .and_then(|(_, v)| v.as_deref())
    }
    fn flag(&self, k: &str) -> bool {
        self.opts.iter().any(|(n, _)| n == k)
    }
}

fn uso(e: String) -> Saida {
    (String::new(), format!("erro: {e}\n"), 2)
}

fn strerror(e: &std::io::Error) -> String {
    let s = e.to_string();
    s.split(" (os error").next().unwrap_or(&s).to_string()
}

fn ler_tokens(f: &Path) -> Result<Value, Saida> {
    let bytes = std::fs::read(f).map_err(|e| {
        (
            String::new(),
            format!("erro: não consegui ler {}: {}\n", pypath(f), strerror(&e)),
            2,
        )
    })?;
    serde_json::from_slice(&bytes).map_err(|e| {
        (
            String::new(),
            format!("erro: {} não é JSON válido: {e}\n", pypath(f)),
            2,
        )
    })
}

pub fn run_validate(args: &[String]) -> Saida {
    let a = match parse(args, 1, &["--dir"], &[]) {
        Ok(a) => a,
        Err(e) => return uso(e),
    };
    let f: PathBuf = match a.pos.first() {
        Some(p) => PathBuf::from(p),
        None => Path::new(a.get("--dir").unwrap_or("."))
            .join("design")
            .join("tokens.json"),
    };
    let raiz = match ler_tokens(&f) {
        Ok(r) => r,
        Err(s) => return s,
    };
    let falhas = validar(&raiz);
    if falhas.is_empty() {
        (format!("ok: {}\n", pypath(&f)), String::new(), 0)
    } else {
        (
            format!("{}\n{} falha(s)\n", falhas.join("\n"), falhas.len()),
            String::new(),
            1,
        )
    }
}

pub fn run_lint(args: &[String]) -> Saida {
    let a = match parse(args, 0, &["--dir"], &[]) {
        Ok(a) => a,
        Err(e) => return uso(e),
    };
    let achados = lint::lint(Path::new(a.get("--dir").unwrap_or(".")));
    let mut out = String::new();
    for (f, n, msg) in &achados {
        out.push_str(&format!("{f}:{n}: {msg}\n"));
    }
    if achados.is_empty() {
        out.push_str("ok: sem literais fora dos tokens\n");
        (out, String::new(), 0)
    } else {
        out.push_str(&format!("{} literal(is) fora dos tokens\n", achados.len()));
        (out, String::new(), 1)
    }
}

pub fn run_export(args: &[String]) -> Saida {
    let a = match parse(args, 0, &["--dir", "--out"], &[]) {
        Ok(a) => a,
        Err(e) => return uso(e),
    };
    let f = Path::new(a.get("--dir").unwrap_or("."))
        .join("design")
        .join("tokens.json");
    let raiz = match ler_tokens(&f) {
        Ok(r) => r,
        Err(s) => return s,
    };
    let falhas = validar(&raiz);
    if !falhas.is_empty() {
        return (
            format!("{}\n", falhas.join("\n")),
            "erro: tokens inválidos, nada exportado (corrigir com ds-validate.py)\n".into(),
            1,
        );
    }
    let out: PathBuf = match a.get("--out").filter(|o| !o.is_empty()) {
        Some(o) => PathBuf::from(o),
        None => f.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let (css_txt, tw) = match (css(&raiz), tailwind(&raiz)) {
        (Ok(c), Ok(t)) => (c, t),
        (Err(e), _) | (_, Err(e)) => return (String::new(), format!("erro: {e}\n"), 1),
    };
    let alvo = if out.as_os_str().is_empty() {
        Path::new(".")
    } else {
        out.as_path()
    };
    let r = std::fs::create_dir_all(alvo)
        .and_then(|()| std::fs::write(alvo.join("tokens.css"), css_txt))
        .and_then(|()| std::fs::write(alvo.join("tailwind.preset.js"), tw));
    if let Err(e) = r {
        return (String::new(), format!("erro: {}\n", strerror(&e)), 1);
    }
    (
        format!(
            "exportado {} e {}\n",
            pypath(&out.join("tokens.css")),
            pypath(&out.join("tailwind.preset.js"))
        ),
        String::new(),
        0,
    )
}

pub fn run_init(args: &[String]) -> Saida {
    let a = match parse(args, 1, &["--dir", "--primaria", "--neutra"], &["--force"]) {
        Ok(a) if !a.pos.is_empty() => a,
        Ok(_) => return uso("falta o projeto".into()),
        Err(e) => return uso(e),
    };
    let base = Path::new(a.get("--dir").unwrap_or("."));
    let alvos = [
        base.join("DESIGN.md"),
        base.join("design").join("tokens.json"),
    ];
    let ja: Vec<String> = alvos
        .iter()
        .filter(|p| p.exists())
        .map(|p| pypath(p))
        .collect();
    if !a.flag("--force") && !ja.is_empty() {
        return (
            String::new(),
            format!("erro: já existe {} (usar --force)\n", ja.join(", ")),
            1,
        );
    }
    let tokens = match gerar(
        a.get("--primaria").unwrap_or("#2563eb"),
        a.get("--neutra").unwrap_or("#64748b"),
    ) {
        Ok(t) => t,
        Err(e) => return uso(e),
    };
    let falhas = validar(&tokens);
    if !falhas.is_empty() {
        return (
            String::new(),
            format!(
                "erro: tokens gerados inválidos para esta paleta:\n{}\n",
                falhas.join("\n")
            ),
            1,
        );
    }
    let md = DESIGN_MD.replace("{projeto}", &a.pos[0]);
    let r = std::fs::create_dir_all(base.join("design"))
        .and_then(|()| std::fs::write(&alvos[1], format!("{}\n", dumps(&tokens, false))))
        .and_then(|()| std::fs::write(&alvos[0], md));
    if let Err(e) = r {
        return (String::new(), format!("erro: {}\n", strerror(&e)), 1);
    }
    (
        format!("criado {} e {}\n", pypath(&alvos[0]), pypath(&alvos[1])),
        String::new(),
        0,
    )
}
