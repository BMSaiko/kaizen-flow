//! `kf quality`: porte de `core/scripts/kf_quality` (mesmo rc/stdout).
//! O único gate de qualidade (local e CI): corre as 7 etapas por ordem, lista as falhas;
//! rc 0 tudo ok, 1 alguma etapa falhou ou ferramenta em falta, 2 uso. As etapas com diff
//! precisam de base (defeito `origin/<ramo_principal>`; sem ela são saltadas, e com `--base`
//! explícito inválida falham). Ferramentas (ruff, mypy, node, pytest) correm por subprocesso
//! a herdar a consola (como o `run_visivel` do Python); o guard é chamado por subprocesso `kf`
//! (fronteira de processo, sem PyO3/FFI). Runner injetável nos testes.

use std::path::Path;
use std::process::Command;

pub const ETAPAS: [&str; 7] = [
    "lint",
    "ratchet",
    "strict",
    "strict-diff",
    "testes",
    "protegidos",
    "cobertura-diff",
];
pub const ETAPAS_DIFF: [&str; 3] = ["strict-diff", "protegidos", "cobertura-diff"];

pub type Runner<'a> =
    &'a (dyn Fn(&[String], &Path, &[(String, String)]) -> std::io::Result<i32> + 'a);

fn python() -> String {
    std::env::var("KF_PYTHON").unwrap_or_else(|_| "python3".into())
}

/// `KF_BIN`, o `kf` a executar (no porte Rust o próprio binário atual é o equivalente do
/// `rust/target/<perfil>/kf` do original).
fn kf_bin() -> String {
    if let Ok(p) = std::env::var("KF_BIN") {
        if Path::new(&p).is_file() {
            return p;
        }
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "kf".into())
}

fn which(program: &str) -> String {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join(program);
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }
    program.to_string()
}

/// `desenvolvimento.ramo_principal` de kaizen.config.json (defeito main).
pub fn ramo_principal(repo: &Path) -> String {
    let Ok(texto) = std::fs::read_to_string(repo.join("kaizen.config.json")) else {
        return "main".into();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&texto) else {
        return "main".into();
    };
    let ramo = v
        .get("desenvolvimento")
        .and_then(|d| d.get("ramo_principal"))
        .and_then(|r| r.as_str())
        .map(str::trim)
        .filter(|r| !r.is_empty());
    ramo.unwrap_or("main").to_string()
}

/// `origin/<ramo_principal>` ou `<ramo_principal>` se existirem; senão None.
pub fn base_por_defeito(repo: &Path) -> Option<String> {
    let ramo = ramo_principal(repo);
    for r in [format!("origin/{ramo}"), ramo] {
        let ok = Command::new("git")
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("{r}^{{commit}}"))
            .current_dir(repo)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            return Some(r);
        }
    }
    None
}

/// Linha de comando (e ambiente extra) de uma etapa.
pub fn comando(
    etapa: &str,
    repo: &Path,
    base: Option<&str>,
) -> (Vec<String>, Vec<(String, String)>) {
    let py = python();
    let kf = kf_bin();
    let repo_s = repo.to_string_lossy().into_owned();
    let ratchet = vec![
        kf.clone(),
        "quality-ratchet".into(),
        "--repo".into(),
        repo_s.clone(),
    ];
    let cmd = match etapa {
        "lint" => vec![py, "-m".into(), "ruff".into(), "check".into(), ".".into()],
        "ratchet" => ratchet,
        "strict" => {
            let mut c = ratchet;
            c.push("--strict-lista".into());
            c
        }
        "strict-diff" => {
            let mut c = ratchet;
            c.push("--diff".into());
            c.push(base.unwrap_or_default().into());
            c
        }
        "testes" => vec![
            which("cargo"),
            "run".into(),
            "-q".into(),
            "--manifest-path".into(),
            repo.join("rust")
                .join("Cargo.toml")
                .to_string_lossy()
                .into_owned(),
            "-p".into(),
            "kf-testrun".into(),
        ],
        "protegidos" => vec![
            kf,
            "ship-testes-guard".into(),
            format!("{}..HEAD", base.unwrap_or_default()),
            "--repo".into(),
            repo_s,
        ],
        "cobertura-diff" => vec![
            kf,
            "sp-cobertura-diff".into(),
            "--repo".into(),
            repo_s,
            "--base".into(),
            base.unwrap_or_default().into(),
        ],
        _ => vec![],
    };
    let extra = if etapa == "testes" {
        vec![("KAIZEN_COVERAGE".to_string(), "1".to_string())]
    } else {
        vec![]
    };
    (cmd, extra)
}

/// Corre um comando a herdar a consola (equivalente do `run_visivel` do Python).
pub fn run_visivel(cmd: &[String], cwd: &Path, extra: &[(String, String)]) -> std::io::Result<i32> {
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).current_dir(cwd);
    for (k, v) in extra {
        c.env(k, v);
    }
    let st = c.status()?;
    Ok(st.code().unwrap_or(1))
}

fn emitir(live: bool, out: &mut String, l: &str) {
    if live {
        print!("{l}");
        use std::io::Write;
        let _ = std::io::stdout().flush();
    } else {
        out.push_str(l);
    }
}

/// Corre as etapas escolhidas; `live` imprime em direto (CLI real, como o flush do original),
/// `false` acumula em `out` (testes com runner falso).
pub fn executar(
    runner: Runner,
    repo: &Path,
    base: Option<&str>,
    so: Option<&[String]>,
    live: bool,
) -> (String, String, i32) {
    let mut out = String::new();
    let mut err = String::new();
    let mut falhas: Vec<&str> = Vec::new();
    for etapa in ETAPAS {
        if so.is_some_and(|s| !s.iter().any(|e| e == etapa)) {
            continue;
        }
        if ETAPAS_DIFF.contains(&etapa) && base.is_none() {
            emitir(
                live,
                &mut out,
                &format!("== {etapa}: saltada (sem base; usar --base REF)\n"),
            );
            continue;
        }
        if etapa == "lint" && !crate::tem_python(&repo.to_string_lossy()) {
            emitir(
                live,
                &mut out,
                &format!("== {etapa}: saltada (zero-Python)\n"),
            );
            continue;
        }
        if etapa == "cobertura-diff" && !crate::tem_python(&repo.to_string_lossy()) {
            emitir(
                live,
                &mut out,
                &format!("== {etapa}: saltada (zero-Python)\n"),
            );
            continue;
        }
        emitir(live, &mut out, &format!("== {etapa}\n"));
        let (cmd, extra) = comando(etapa, repo, base);
        let rc = match runner(&cmd, repo, &extra) {
            Ok(rc) => rc,
            Err(e) => {
                let m = format!("quality: {etapa}: ferramenta em falta ({e})\n");
                if live {
                    eprint!("{m}");
                    use std::io::Write;
                    let _ = std::io::stderr().flush();
                } else {
                    err.push_str(&m);
                }
                1
            }
        };
        if rc != 0 {
            falhas.push(etapa);
        }
    }
    if !falhas.is_empty() {
        let m = format!("quality: FALHOU em {}\n", falhas.join(", "));
        if live {
            eprint!("{m}");
        } else {
            err.push_str(&m);
        }
        return (out, err, 1);
    }
    if live {
        println!("quality: ok");
    } else {
        out.push_str("quality: ok\n");
    }
    (out, err, 0)
}

fn valor(args: &[String], i: &mut usize, k: &str) -> Result<String, (String, i32)> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or((format!("error: argument {k}: expected one argument\n"), 2))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut repo = ".".to_string();
    let mut base: Option<String> = None;
    let mut so: Option<Vec<String>> = None;
    let mut lista = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].clone();
        if let Some((k, v)) = a.split_once('=').filter(|(k, _)| k.starts_with("--")) {
            match k {
                "--repo" => repo = v.to_string(),
                "--base" => base = Some(v.to_string()),
                _ => {
                    return (
                        String::new(),
                        format!("error: unrecognized arguments: {a}\n"),
                        2,
                    )
                }
            }
            i += 1;
            continue;
        }
        match a.as_str() {
            "--repo" | "--base" => match valor(args, &mut i, &a) {
                Ok(v) => {
                    if a == "--repo" {
                        repo = v;
                    } else {
                        base = Some(v);
                    }
                }
                Err((e, rc)) => return (String::new(), e, rc),
            },
            "--so" => {
                i += 1;
                let mut vals = Vec::new();
                while i < args.len() && !args[i].starts_with("--") {
                    vals.push(args[i].clone());
                    i += 1;
                }
                if vals.is_empty() {
                    return (
                        String::new(),
                        "error: argument --so: expected at least one argument\n".into(),
                        2,
                    );
                }
                for v in &vals {
                    if !ETAPAS.contains(&v.as_str()) {
                        return (
                            String::new(),
                            format!("error: argument --so: invalid choice: '{v}'\n"),
                            2,
                        );
                    }
                }
                so = Some(vals);
                i -= 1;
            }
            "--lista" => lista = true,
            _ => {
                return (
                    String::new(),
                    format!("error: unrecognized arguments: {a}\n"),
                    2,
                )
            }
        }
        i += 1;
    }
    if lista {
        return (format!("{}\n", ETAPAS.join("\n")), String::new(), 0);
    }
    let repo_path = {
        let p = Path::new(&repo);
        p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
    };
    let base = base.or_else(|| base_por_defeito(&repo_path));
    executar(
        &run_visivel,
        &repo_path,
        base.as_deref(),
        so.as_deref(),
        true,
    )
}
