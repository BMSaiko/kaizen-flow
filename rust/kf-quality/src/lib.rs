//! Porte de `quality-ratchet.py`: contagens e comparação são puras; ruff/mypy/eslint/tsc/git correm por subprocess.
pub mod auditar;
pub mod neutrality;
pub mod pyjson;
pub mod quality;
pub mod rust_migration;
pub mod ship_tests_guard;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

type Contagens = BTreeMap<String, BTreeMap<String, i64>>;
const REGRAS: &str = "C901,PLR0911,PLR0912,PLR0913,PLR0915";
const STRICT_LISTA: &str = "core/scripts/strict_modules.txt";

fn norm(p: &str) -> String {
    p.replace('\\', "/")
}

fn juntar(a: &str, b: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for c in Path::new(a).join(b).components() {
        if !matches!(c, Component::CurDir) {
            out.push(c.as_os_str());
        }
    }
    out
}

fn relpath(f: &str, repo: &str) -> String {
    let abs = std::fs::canonicalize(repo).unwrap_or_else(|_| PathBuf::from(repo));
    let p = Path::new(f);
    let r = p
        .strip_prefix(&abs)
        .or_else(|_| p.strip_prefix(repo))
        .map(|r| r.to_path_buf())
        .unwrap_or_else(|_| p.to_path_buf());
    norm(&r.to_string_lossy())
}

fn somar(out: &mut Contagens, f: String, regra: &str) {
    *out.entry(f)
        .or_default()
        .entry(regra.to_string())
        .or_insert(0) += 1;
}

pub(crate) fn contar_ruff(saida: &str, repo: &str) -> Result<Contagens, String> {
    let v: serde_json::Value =
        serde_json::from_str(if saida.trim().is_empty() { "[]" } else { saida })
            .map_err(|e| e.to_string())?;
    let mut out = Contagens::new();
    for d in v.as_array().ok_or("saída ruff ilegível")? {
        let f = relpath(d["filename"].as_str().ok_or("filename")?, repo);
        somar(&mut out, f, d["code"].as_str().unwrap_or("None"));
    }
    Ok(out)
}

pub(crate) fn contar_mypy(saida: &str) -> Contagens {
    let re = Regex::new(r"^(?P<f>[^:\n]+):\d+(?::\d+)?: error: ").unwrap();
    let mut out = Contagens::new();
    for l in saida.lines() {
        if let Some(m) = re.captures(l) {
            somar(&mut out, norm(&m["f"]), "mypy");
        }
    }
    out
}

pub(crate) fn contar_eslint(saida: &str, repo: &str) -> Result<Contagens, String> {
    let v: serde_json::Value =
        serde_json::from_str(if saida.trim().is_empty() { "[]" } else { saida })
            .map_err(|e| e.to_string())?;
    let mut out = Contagens::new();
    for d in v.as_array().ok_or("saída eslint ilegível")? {
        let f = relpath(d["filePath"].as_str().ok_or("filePath")?, repo);
        for m in d["messages"].as_array().into_iter().flatten() {
            somar(
                &mut out,
                f.clone(),
                m["ruleId"].as_str().unwrap_or("eslint-parse"),
            );
        }
    }
    Ok(out)
}

pub(crate) fn contar_tsc(saida: &str) -> Contagens {
    let re = Regex::new(r"^(?P<f>[^(\n]+)\(\d+,\d+\): error TS\d+").unwrap();
    let mut out = Contagens::new();
    for l in saida.lines() {
        if let Some(m) = re.captures(l) {
            somar(&mut out, norm(&m["f"]), "tsc");
        }
    }
    out
}

pub(crate) fn comparar(atual: &Contagens, base: &Contagens) -> (Vec<String>, Vec<String>) {
    let (mut pior, mut melhor) = (Vec::new(), Vec::new());
    let fs: BTreeSet<&String> = atual.keys().chain(base.keys()).collect();
    let vazio = BTreeMap::new();
    for f in fs {
        let (a, b) = (
            atual.get(f).unwrap_or(&vazio),
            base.get(f).unwrap_or(&vazio),
        );
        let rs: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        for r in rs {
            let (x, y) = (*a.get(r).unwrap_or(&0), *b.get(r).unwrap_or(&0));
            if x > y {
                pior.push(format!("{f} {r}: {y} -> {x}"));
            } else if x < y {
                melhor.push(format!("{f} {r}: {y} -> {x}"));
            }
        }
    }
    (pior, melhor)
}

fn python() -> String {
    std::env::var("KF_PYTHON").unwrap_or_else(|_| "python3".into())
}

fn correr(cmd: &[String], repo: &str) -> Result<String, String> {
    let o = Command::new(&cmd[0])
        .args(&cmd[1..])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("{}: {e}", cmd[0]))?;
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn tool(regra: &str) -> &'static str {
    match regra {
        "mypy" => "mypy",
        "tsc" => "tsc",
        r if REGRAS.split(',').any(|x| x == r) => "ruff",
        _ => "eslint",
    }
}

/// True se há algum `.py` no repo (recursivo, sem node_modules/.git/target/__pycache__):
/// sem `.py` as ferramentas Python (ruff/mypy) não têm o que medir (política zero `.py`).
pub fn tem_python(repo: &str) -> bool {
    fn varre(dir: &Path, out: &mut bool) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            let nome = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if p.is_dir() {
                if ["node_modules", ".git", "target", "__pycache__"].contains(&nome.as_str()) {
                    continue;
                }
                varre(&p, out);
            } else if p.extension().is_some_and(|x| x == "py") {
                *out = true;
            }
            if *out {
                return;
            }
        }
    }
    let mut out = false;
    varre(Path::new(repo), &mut out);
    out
}

pub fn tem_python_scripts(repo: &str) -> bool {
    let dir = Path::new(repo).join("core").join("scripts");
    if !dir.is_dir() {
        return false;
    }
    tem_python(&dir.to_string_lossy())
}

fn ferramentas(so: &Option<String>, repo: &str) -> Vec<String> {
    if let Some(x) = so {
        return vec![x.clone()];
    }
    if !tem_python(repo) {
        let mut v = Vec::new();
        if Path::new(repo).join("node_modules").is_dir() {
            v.extend(s(&["eslint", "tsc"]));
        }
        return v;
    }
    let mut v = s(&["ruff", "mypy"]);
    if Path::new(repo).join("node_modules").is_dir() {
        v.extend(s(&["eslint", "tsc"]));
    }
    v
}

fn medir(repo: &str, fs: &[String]) -> Result<Contagens, String> {
    let py = python();
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let has = |t: &str| fs.iter().any(|x| x == t);
    let mut saidas = Vec::new();
    if has("ruff") {
        let mut c = vec![py.clone()];
        c.extend(s(&[
            "-m",
            "ruff",
            "check",
            "--select",
            REGRAS,
            "--output-format",
            "json",
            "--no-cache",
            ".",
        ]));
        saidas.push(contar_ruff(&correr(&c, repo)?, repo)?);
    }
    if has("mypy") {
        let mut c = vec![py.clone()];
        c.extend(s(&[
            "-m",
            "mypy",
            "--no-color-output",
            "--no-error-summary",
        ]));
        saidas.push(contar_mypy(&correr(&c, repo)?));
    }
    if has("eslint") {
        let mut c = vec![npx.to_string()];
        c.extend(s(&["--no-install", "eslint", ".", "-f", "json"]));
        saidas.push(contar_eslint(&correr(&c, repo)?, repo)?);
    }
    if has("tsc") {
        let mut c = vec![npx.to_string()];
        c.extend(s(&["--no-install", "tsc", "-p", ".", "--pretty", "false"]));
        saidas.push(contar_tsc(&correr(&c, repo)?));
    }
    let mut total = Contagens::new();
    for sd in saidas {
        for (f, rs) in sd {
            total.entry(f).or_default().extend(rs);
        }
    }
    Ok(total)
}

fn list_lines(repo: &str) -> Vec<String> {
    std::fs::read_to_string(Path::new(repo).join(STRICT_LISTA))
        .map(|t| t.lines().map(String::from).collect())
        .unwrap_or_default()
}

fn read_strict(repo: &str) -> BTreeSet<String> {
    list_lines(repo)
        .iter()
        .filter(|l| !l.trim().is_empty() && !l.starts_with(['#', '~']))
        .map(|l| norm(l.trim()))
        .collect()
}

fn read_tolerated(repo: &str) -> BTreeSet<String> {
    list_lines(repo)
        .iter()
        .filter_map(|l| l.strip_prefix('~'))
        .map(|l| norm(l.trim()))
        .collect()
}

fn tocados(repo: &str, base: &str) -> Result<Vec<String>, String> {
    let saida = correr(
        &s(&[
            "git",
            "diff",
            "--name-only",
            "--diff-filter=AMR",
            &format!("{base}...HEAD"),
            "--",
            "core/scripts",
        ]),
        repo,
    )?;
    Ok(saida
        .lines()
        .map(norm)
        .filter(|f| {
            f.ends_with(".py")
                && !Path::new(f)
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("test_"))
        })
        .collect())
}

struct Args {
    repo: String,
    baseline: Option<String>,
    so: Option<String>,
    atualizar: bool,
    diff: Option<String>,
    strict_lista: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        repo: ".".into(),
        baseline: None,
        so: None,
        atualizar: false,
        diff: None,
        strict_lista: false,
    };
    let mut i = 0;
    while i < args.len() {
        let (k, inline) = match args[i].split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (args[i].clone(), None),
        };
        let valor = |i: &mut usize| -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or(format!("argument {k}: expected one argument"))
        };
        match k.as_str() {
            "--repo" => a.repo = valor(&mut i)?,
            "--baseline" => a.baseline = Some(valor(&mut i)?),
            "--diff" => a.diff = Some(valor(&mut i)?),
            "--so" => {
                let v = valor(&mut i)?;
                if !["ruff", "mypy", "eslint", "tsc"].contains(&v.as_str()) {
                    return Err(format!("argument --so: invalid choice: '{v}'"));
                }
                a.so = Some(v);
            }
            "--atualizar" => a.atualizar = true,
            "--strict-lista" => a.strict_lista = true,
            _ => return Err(format!("unrecognized arguments: {}", args[i])),
        }
        i += 1;
    }
    Ok(a)
}

fn verify_strict(a: &Args) -> (String, String, i32) {
    let (mut out, mut rc) = (String::new(), 0);
    if let Some(base) = &a.diff {
        let ok: BTreeSet<String> = read_strict(&a.repo)
            .union(&read_tolerated(&a.repo))
            .cloned()
            .collect();
        let t = match tocados(&a.repo, base) {
            Ok(t) => t,
            Err(e) => return (String::new(), format!("quality-ratchet: {e}\n"), 2),
        };
        let falta: Vec<String> = t.into_iter().filter(|f| !ok.contains(f)).collect();
        for f in &falta {
            out +=
                &format!("NAO-STRICT {f}: tocado ou novo; tipar e acrescentar a {STRICT_LISTA}\n");
        }
        rc = i32::from(!falta.is_empty());
    }
    if a.strict_lista {
        let lista: Vec<String> = read_strict(&a.repo).into_iter().collect();
        let mut saida = String::new();
        if !lista.is_empty() {
            let mut c = vec![python()];
            c.extend(s(&[
                "-m",
                "mypy",
                "--strict",
                "--no-color-output",
                "--no-error-summary",
            ]));
            c.extend(lista);
            saida = correr(&c, &a.repo).unwrap_or_default();
        }
        let re = Regex::new(r"^(?P<f>[^:\n]+):\d+(?::\d+)?: error: ").unwrap();
        let erros: Vec<&str> = saida.lines().filter(|l| re.is_match(l)).collect();
        out += &erros.join("\n");
        out.push('\n');
        if !erros.is_empty() {
            rc = 1;
        }
    }
    (out, String::new(), rc)
}

fn gravar(atual: &Contagens, bl: &Path) -> Result<(), String> {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    atual.serialize(&mut ser).map_err(|e| e.to_string())?;
    buf.push(b'\n');
    std::fs::write(bl, buf).map_err(|e| e.to_string())
}

fn read_base(bl: &Path) -> Result<Contagens, String> {
    if !bl.exists() {
        return Ok(Contagens::new());
    }
    let t = std::fs::read_to_string(bl).map_err(|e| e.to_string())?;
    serde_json::from_str(&t).map_err(|e| e.to_string())
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => return (String::new(), format!("kf quality-ratchet: {e}\n"), 2),
    };
    if a.diff.is_some() || a.strict_lista {
        return verify_strict(&a);
    }
    let bl = match &a.baseline {
        Some(b) => juntar("", b),
        None => juntar(&a.repo, "quality-baseline.json"),
    };
    let fs = ferramentas(&a.so, &a.repo);
    let fail = |e: String| (String::new(), format!("quality-ratchet: {e}\n"), 2);
    let base_all = match read_base(&bl) {
        Ok(b) => b,
        Err(e) => return fail(e),
    };
    let atual = match medir(&a.repo, &fs) {
        Ok(m) => m,
        Err(e) => return fail(e),
    };
    let mede = |r: &str| fs.iter().any(|x| x == tool(r));
    let split = |keep: bool| -> Contagens {
        base_all
            .iter()
            .map(|(f, rs)| {
                (
                    f.clone(),
                    rs.iter()
                        .filter(|(r, _)| mede(r) == keep)
                        .map(|(r, n)| (r.clone(), *n))
                        .collect(),
                )
            })
            .collect()
    };
    let (mut base, resto) = (split(true), split(false));
    let novas: Vec<&str> = ["eslint", "tsc"]
        .into_iter()
        .filter(|t| {
            fs.iter().any(|x| x == t) && !base.values().any(|rs| rs.keys().any(|r| tool(r) == *t))
        })
        .collect();
    if a.atualizar && !novas.is_empty() {
        for (f, rs) in &atual {
            let e = base.entry(f.clone()).or_default();
            e.extend(
                rs.iter()
                    .filter(|(r, _)| novas.contains(&tool(r)))
                    .map(|(r, n)| (r.clone(), *n)),
            );
        }
    }
    let (pior, melhor) = comparar(&atual, &base);
    let mut out = String::new();
    for l in &pior {
        out += &format!("SOBE  {l}\n");
    }
    for l in &melhor {
        out += &format!("DESCE {l}\n");
    }
    if !pior.is_empty() {
        return (
            out,
            format!(
                "quality-ratchet: {} regressão(ões); corrigir (não subir a baseline)\n",
                pior.len()
            ),
            1,
        );
    }
    if a.atualizar {
        let mut atual = atual;
        for (f, rs) in resto {
            if !rs.is_empty() {
                atual.entry(f).or_default().extend(rs);
            }
        }
        if let Err(e) = gravar(&atual, &bl) {
            return fail(e);
        }
        out += &format!("baseline atualizada: {}\n", bl.display());
    } else if !melhor.is_empty() {
        out += "dívida desceu: correr com --atualizar para fixar a baseline\n";
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod testes_tem_python {
    use super::tem_python;
    use std::fs;

    #[test]
    fn sem_py_e_falso_e_com_py_e_verdadeiro() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub")).unwrap();
        assert!(!tem_python(&dir.path().to_string_lossy()));
        fs::write(dir.path().join("sub/a.py"), "").unwrap();
        assert!(tem_python(&dir.path().to_string_lossy()));
    }

    #[test]
    fn scripts_so_olha_core_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().to_string_lossy().into_owned();
        fs::create_dir_all(dir.path().join("tests")).unwrap();
        fs::write(dir.path().join("tests/t.py"), "").unwrap();
        assert!(!super::tem_python_scripts(&repo));
        fs::create_dir_all(dir.path().join("core/scripts")).unwrap();
        assert!(!super::tem_python_scripts(&repo));
        fs::write(dir.path().join("core/scripts/a.py"), "").unwrap();
        assert!(super::tem_python_scripts(&repo));
    }

    #[test]
    fn node_modules_e_ignorado() {
        let dir = tempfile::tempdir().unwrap();
        let nm = dir.path().join("node_modules/x");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join("a.py"), "").unwrap();
        assert!(!tem_python(&dir.path().to_string_lossy()));
    }
}
