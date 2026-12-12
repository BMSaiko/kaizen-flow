//! Harness de paridade Python/Rust: o mesmo caso corre contra o .py e contra o `kf`.
//!
//! Contrato comparado: rc, stdout e ficheiros tocados (criados/alterados/apagados) numa cópia
//! temporária do diretório do caso.
//!
//! Caso = {"name", "args", "files": {rel: texto}, "files_bytes": {rel: hex}, "stdin", "env": {VAR: valor}, "compare_stderr": bool, "cwd": rel, "isolar": bool}
//! (`compare_stderr: true` compara também o stderr; omitido, só rc, stdout e ficheiros)
//! (`cwd`: corre o comando num subdiretório do caso em vez da raiz; `isolar: true` cria a pasta temporária fora de qualquer repo git e sem marcador acima)
//! (`{root}` nos valores de `env` = a pasta temporária do caso; fundido sobre o ambiente atual).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Caso {
    pub name: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub files: HashMap<String, String>,
    #[serde(default, rename = "files_bytes")]
    pub files_bytes: HashMap<String, String>,
    #[serde(default)]
    pub stdin: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub compare_stderr: bool,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub isolar: bool,
    #[serde(default)]
    pub golden: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resultado {
    pub rc: i32,
    pub stdout: String,
    pub touched: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
}

impl Resultado {
    fn from_output(
        output: std::process::Output,
        before: &HashMap<String, String>,
        after: &HashMap<String, String>,
        case_files: &[String],
        compare_stderr: bool,
    ) -> Self {
        let mut touched: Vec<String> = before
            .keys()
            .chain(after.keys())
            .filter(|k| before.get(*k) != after.get(*k))
            .cloned()
            .collect();
        touched.extend(case_files.iter().cloned());
        touched.sort();
        touched.dedup();
        let res = Self {
            rc: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            touched,
            stderr: if compare_stderr {
                Some(String::from_utf8_lossy(&output.stderr).to_string())
            } else {
                None
            },
        };
        res
    }
}

fn snapshot(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for entry in walkdir::WalkDir::new(root) {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let ft = entry.file_type();
        if !ft.is_file() {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let hash = match fs::read(path) {
            Ok(bytes) => format!("{:x}", Sha256::digest(&bytes)),
            Err(_) => continue,
        };
        out.insert(rel, hash);
    }
    out
}

fn tempdir_isolado(
    base: Option<std::path::PathBuf>,
    caso: &str,
) -> Result<tempfile::TempDir, String> {
    let base = base.ok_or_else(|| {
        format!("caso '{caso}' com isolar:true sem base isolada (/tmp, /var/tmp)")
    })?;
    tempfile::tempdir_in(base).map_err(|e| format!("tempdir isolado: {e}"))
}

fn cwd_do_caso(root: &Path, case: &Caso) -> Result<std::path::PathBuf, String> {
    if case.cwd.is_empty() {
        return Ok(root.to_path_buf());
    }
    let rel = Path::new(&case.cwd);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(format!(
            "cwd inválido no caso '{}': {}",
            case.name, case.cwd
        ));
    }
    let c = root.join(rel);
    fs::create_dir_all(&c).map_err(|e| format!("mkdir cwd: {e}"))?;
    Ok(c)
}

struct Preparado {
    _tmp: tempfile::TempDir,
    root: std::path::PathBuf,
    env_vars: HashMap<String, String>,
    cwd: std::path::PathBuf,
}

fn preparar(case: &Caso, forca_python: bool) -> Result<Preparado, String> {
    let tmp = if case.isolar {
        tempdir_isolado(kf_test::env_guard::base_isolada(), &case.name)?
    } else {
        tempfile::tempdir().map_err(|e| format!("tempdir: {e}"))?
    };
    let root = tmp.path().to_path_buf();

    for (rel, text) in &case.files {
        let f = root.join(rel);
        fs::create_dir_all(f.parent().unwrap()).map_err(|e| format!("mkdir: {e}"))?;
        fs::write(&f, text).map_err(|e| format!("write {rel}: {e}"))?;
    }
    for (rel, hexa) in &case.files_bytes {
        let f = root.join(rel);
        fs::create_dir_all(f.parent().unwrap()).map_err(|e| format!("mkdir: {e}"))?;
        let bytes = hex::decode(hexa.replace(' ', "")).map_err(|e| format!("hex {rel}: {e}"))?;
        fs::write(&f, bytes).map_err(|e| format!("write {rel}: {e}"))?;
    }

    let mut env_vars: HashMap<String, String> = env::vars().collect();
    if forca_python {
        env_vars.insert("KF_RS".to_string(), "0".to_string());
    }
    for (k, v) in &case.env {
        let val = v.replace("{root}", &root.to_string_lossy());
        env_vars.insert(k.clone(), val);
    }

    let cwd = cwd_do_caso(&root, case)?;
    Ok(Preparado {
        _tmp: tmp,
        root,
        env_vars,
        cwd,
    })
}

fn spawn_cmd(
    cmd: &[String],
    case: &Caso,
    prep: &Preparado,
) -> Result<std::process::Output, String> {
    let root = prep.root.to_string_lossy().to_string();
    let args: Vec<String> = cmd[1..]
        .iter()
        .chain(case.args.iter())
        .map(|a| a.replace("{root}", &root))
        .collect();
    let mut child = Command::new(&cmd[0])
        .args(&args)
        .current_dir(&prep.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .envs(&prep.env_vars)
        .spawn()
        .map_err(|e| format!("spawn {}: {e}", cmd[0]))?;

    if !case.stdin.is_empty() {
        use std::io::Write;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(case.stdin.as_bytes())
                .map_err(|e| format!("stdin: {e}"))?;
        }
    }

    child.wait_with_output().map_err(|e| format!("wait: {e}"))
}

fn case_files(case: &Caso) -> Vec<String> {
    case.files
        .keys()
        .chain(case.files_bytes.keys())
        .cloned()
        .collect()
}

fn run(cmd: &[String], case: &Caso) -> Result<Resultado, String> {
    run_com_forca(cmd, case, false)
}

/// Como `run` mas com `forca_python` força `KF_RS=0` (o `.py` não delega no kf; o env do caso ganha).
fn run_com_forca(cmd: &[String], case: &Caso, forca_python: bool) -> Result<Resultado, String> {
    let prep = preparar(case, forca_python)?;
    let before = snapshot(&prep.root);
    let output = spawn_cmd(cmd, case, &prep)?;
    let after = snapshot(&prep.root);

    Ok(Resultado::from_output(
        output,
        &before,
        &after,
        &case_files(case),
        case.compare_stderr,
    ))
}

fn golden_de(case: &Caso) -> Result<&serde_json::Value, String> {
    case.golden
        .as_ref()
        .ok_or_else(|| format!("caso '{}' sem golden", case.name))
}

type Conteudo = (i32, String, HashMap<String, Vec<u8>>);

pub fn correr_conteudo(cmd: &[String], case: &Caso) -> Result<Conteudo, String> {
    let prep = preparar(case, false)?;
    let output = spawn_cmd(cmd, case, &prep)?;
    let mut ficheiros = HashMap::new();
    for entry in walkdir::WalkDir::new(&prep.root) {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(&prep.root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        match fs::read(entry.path()) {
            Ok(bytes) => {
                ficheiros.insert(rel, bytes);
            }
            Err(_) => continue,
        }
    }
    let root = prep.root.to_string_lossy().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).replace(&root, "<raiz>");
    Ok((output.status.code().unwrap_or(-1), stdout, ficheiros))
}

pub fn run_golden_conteudo(case: &Caso, rs_cmd: &[String]) -> Result<String, String> {
    let golden = golden_de(case)?;
    let (rc, stdout, ficheiros) = correr_conteudo(rs_cmd, case)?;
    let ficheiros_hex: HashMap<String, String> = ficheiros
        .into_iter()
        .map(|(k, v)| (k, v.iter().map(|b| format!("{b:02x}")).collect()))
        .collect();
    let got = serde_json::json!({ "rc": rc, "stdout": stdout, "ficheiros": ficheiros_hex });
    if got == *golden {
        Ok(String::new())
    } else {
        Ok(format!("diverge do golden: {}", case.name))
    }
}

pub fn run_golden(case: &Caso, rs_cmd: &[String]) -> Result<String, String> {
    if golden_de(case)?.get("ficheiros").is_some() {
        return run_golden_conteudo(case, rs_cmd);
    }
    let prep = preparar(case, false)?;
    let before = snapshot(&prep.root);
    let output = spawn_cmd(rs_cmd, case, &prep)?;
    let after = snapshot(&prep.root);
    // touched segue o `parity._run` do Python: só ficheiros efetivamente alterados (sem os de entrada).
    let rs = Resultado::from_output(output, &before, &after, &[], case.compare_stderr);
    let root = prep.root.to_string_lossy().to_string();
    let rs = Resultado {
        stdout: rs.stdout.replace(&root, "<root>"),
        ..rs
    };
    let golden = golden_de(case)?;

    let exp_rc = match golden.get("rc").and_then(|v| v.as_i64()) {
        Some(v) => v,
        None => return Ok("golden sem 'rc'".to_string()),
    };
    let exp_stdout = match golden.get("stdout").and_then(|v| v.as_str()) {
        Some(v) => v,
        None => return Ok("golden sem 'stdout'".to_string()),
    };
    let exp_touched: Vec<String> = match golden.get("touched").and_then(|v| v.as_array()) {
        Some(arr) => arr
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        None => return Ok("golden sem 'touched'".to_string()),
    };
    let exp_stderr = golden
        .get("stderr")
        .and_then(|v| v.as_str())
        .map(String::from);
    if exp_rc == rs.rc as i64
        && exp_stdout == rs.stdout
        && exp_touched == rs.touched
        && exp_stderr == rs.stderr
    {
        return Ok(String::new());
    }
    let exp = Resultado {
        rc: exp_rc as i32,
        stdout: exp_stdout.to_string(),
        touched: exp_touched,
        stderr: exp_stderr,
    };
    let mut out = vec![
        format!("golden ({})", case.name),
        format!("rs ({})", case.name),
    ];
    out.extend(diff_lines(&lines(&exp), &lines(&rs)));
    Ok(out.join("\n"))
}

fn lines(res: &Resultado) -> Vec<String> {
    let mut out = vec![
        format!("rc: {}", res.rc),
        format!("touched: {}", res.touched.join(", ")),
        "stdout:".to_string(),
    ];
    out.extend(res.stdout.lines().map(String::from));
    if let Some(stderr) = &res.stderr {
        out.push("stderr:".to_string());
        out.extend(stderr.lines().map(String::from));
    }
    out
}

fn diff_lines(old: &[String], new: &[String]) -> Vec<String> {
    let n = old.len();
    let m = new.len();
    let mut dp = vec![vec![0; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if old[i] == new[j] {
                dp[i][j] = 1 + dp[i + 1][j + 1];
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    let mut j = 0;
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            out.push(format!(" {}", old[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || dp[i][j + 1] >= dp[i + 1][j]) {
            out.push(format!("+{}", new[j]));
            j += 1;
        } else {
            out.push(format!("-{}", old[i]));
            i += 1;
        }
    }
    out
}

/// Como `parity._run` do Python: corre o caso e devolve rc/stdout (com `<root>` normalizado),
/// touched e stderr (quando `compare_stderr`), sem golden.
pub fn run_normalizado(cmd: &[String], case: &Caso) -> Result<Resultado, String> {
    let prep = preparar(case, false)?;
    let before = snapshot(&prep.root);
    let output = spawn_cmd(cmd, case, &prep)?;
    let after = snapshot(&prep.root);
    let mut res = Resultado::from_output(output, &before, &after, &[], case.compare_stderr);
    let root = prep.root.to_string_lossy().to_string();
    res.stdout = res.stdout.replace(&root, "<root>");
    if let Some(stderr) = res.stderr {
        res.stderr = Some(stderr.replace(&root, "<root>"));
    }
    Ok(res)
}

pub fn run_parity(case: &Caso, py_cmd: &[String], rs_cmd: &[String]) -> String {
    let py = run_com_forca(py_cmd, case, true);
    let rs = run(rs_cmd, case);

    match (py, rs) {
        (Ok(py_res), Ok(rs_res)) => {
            if py_res.rc == rs_res.rc
                && py_res.stdout == rs_res.stdout
                && py_res.touched == rs_res.touched
                && py_res.stderr == rs_res.stderr
            {
                String::new()
            } else {
                let py_lines = lines(&py_res);
                let rs_lines = lines(&rs_res);
                if py_lines == rs_lines {
                    return format!(
                        "py != rs mas _lines coincide (splitlines apaga o newline final?): py={} rs={}",
                        repr_py(&py_res.stdout),
                        repr_py(&rs_res.stdout)
                    );
                }
                let mut out = vec![
                    format!("--- py ({})", case.name),
                    format!("+++ rs ({})", case.name),
                ];
                for line in diff_lines(&py_lines, &rs_lines) {
                    out.push(line);
                }
                out.join("\n")
            }
        }
        (Err(e), Ok(_)) => format!("py error: {e}"),
        (Ok(_), Err(e)) => format!("rs error: {e}"),
        (Err(py_e), Err(rs_e)) => format!("py error: {py_e}\nrs error: {rs_e}"),
    }
}

/// `repr` de string ao estilo Python (aspas simples por defeito; `\n`, `\r`, `\t`, `\\` escapados).
fn repr_py(s: &str) -> String {
    let tem_simples = s.contains('\'');
    let tem_duplas = s.contains('"');
    let quote = if tem_simples && !tem_duplas {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

pub fn load_cases(paths: &[impl AsRef<Path>]) -> Result<Vec<Caso>, String> {
    let mut out = Vec::new();
    for p in paths {
        let path = p.as_ref();
        if path.is_dir() {
            let mut files: Vec<_> = fs::read_dir(path)
                .map_err(|e| format!("read_dir {}: {e}", path.display()))?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
                .map(|e| e.path())
                .collect();
            files.sort();
            for f in files {
                let text =
                    fs::read_to_string(&f).map_err(|e| format!("read {}: {e}", f.display()))?;
                let caso: Caso = serde_json::from_str(&text)
                    .map_err(|e| format!("json {}: {e}", f.display()))?;
                out.push(caso);
            }
        } else {
            let text =
                fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let caso: Caso =
                serde_json::from_str(&text).map_err(|e| format!("json {}: {e}", path.display()))?;
            out.push(caso);
        }
    }
    Ok(out)
}

fn split_cmd(cmd: &str) -> Vec<String> {
    if cfg!(windows) {
        // Windows: simple split respecting quotes
        let mut out = Vec::new();
        let mut current = String::new();
        let mut in_quote = false;
        for c in cmd.chars() {
            match c {
                '"' => in_quote = !in_quote,
                ' ' | '\t' if !in_quote => {
                    if !current.is_empty() {
                        out.push(current);
                        current = String::new();
                    }
                }
                _ => current.push(c),
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
        out
    } else {
        // Unix: use shell-like splitting
        shlex::split(cmd).unwrap_or_else(|| vec![cmd.to_string()])
    }
}

pub fn run_cli(args: &[String]) -> (String, String, i32) {
    let mut py_cmd = None;
    let mut rs_cmd = None;
    let mut golden_mode = false;
    let mut cases = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--py" => {
                i += 1;
                if i < args.len() {
                    py_cmd = Some(split_cmd(&args[i]));
                }
            }
            "--rs" => {
                i += 1;
                if i < args.len() {
                    rs_cmd = Some(split_cmd(&args[i]));
                }
            }
            "--golden" => golden_mode = true,
            a if !a.starts_with('-') => cases.push(args[i].clone()),
            _ => {}
        }
        i += 1;
    }

    let rs_cmd = match rs_cmd {
        Some(c) => c,
        None => return (String::new(), "falta --rs\n".to_string(), 2),
    };
    if !golden_mode {
        let py_cmd = match py_cmd {
            Some(c) => c,
            None => return (String::new(), "falta --py\n".to_string(), 2),
        };
        return run_cli_parity(&py_cmd, &rs_cmd, &cases);
    }

    if cases.is_empty() {
        return (String::new(), "falta <caso.json|pasta>...\n".to_string(), 2);
    }
    let casos = match load_cases(&cases) {
        Ok(c) => c,
        Err(e) => return (String::new(), format!("{e}\n"), 2),
    };

    let mut bad = 0;
    let mut out = String::new();
    for caso in &casos {
        match run_golden_conteudo(caso, &rs_cmd) {
            Ok(d) if d.is_empty() => out.push_str(&format!("OK    {}\n", caso.name)),
            Ok(d) => {
                bad += 1;
                out.push_str(&format!("DIFF  {}\n{}\n", caso.name, d));
            }
            Err(e) => {
                bad += 1;
                out.push_str(&format!("ERRO  {}\n", e));
            }
        }
    }
    (out, String::new(), if bad > 0 { 1 } else { 0 })
}

fn run_cli_parity(py_cmd: &[String], rs_cmd: &[String], cases: &[String]) -> (String, String, i32) {
    if cases.is_empty() {
        return (String::new(), "falta <caso.json|pasta>...\n".to_string(), 2);
    }

    let casos = match load_cases(cases) {
        Ok(c) => c,
        Err(e) => return (String::new(), format!("{e}\n"), 2),
    };

    let mut bad = 0;
    let mut out = String::new();

    for caso in casos {
        let d = run_parity(&caso, py_cmd, rs_cmd);
        if d.is_empty() {
            out.push_str(&format!("OK    {}\n", caso.name));
        } else {
            bad += 1;
            out.push_str(&format!("DIFF  {}\n", caso.name));
            out.push_str(&d);
            out.push('\n');
        }
    }

    (out, String::new(), if bad > 0 { 1 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tempdir_isolado_sem_base_devolve_erro_nomeado() {
        let e = tempdir_isolado(None, "caso-x").unwrap_err();
        assert!(e.contains("caso-x"), "{e}");
    }

    #[test]
    fn test_caso_igual_passa() {
        let code = "import sys; print('olá'); open('out.txt','w').write('x'); sys.exit(3)";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let caso = Caso {
            name: "igual".into(),
            args: vec![],
            ..Default::default()
        };
        assert_eq!(run_parity(&caso, &py, &py), "");
    }

    #[test]
    fn test_rc_stdout_e_ficheiros_divergentes_falham_com_diff() {
        let a = vec![
            "python3".to_string(),
            "-c".to_string(),
            "print('a'); open('f.txt','w').write('1')".to_string(),
        ];
        let b = vec![
            "python3".to_string(),
            "-c".to_string(),
            "import sys; print('b'); open('g.txt','w').write('1'); sys.exit(1)".to_string(),
        ];
        let caso = Caso {
            name: "diverge".into(),
            args: vec![],
            ..Default::default()
        };
        let d = run_parity(&caso, &a, &b);
        assert!(d.starts_with("--- py (diverge)"));
        for esperado in [
            "-rc: 0",
            "+rc: 1",
            "-a",
            "+b",
            "-touched: f.txt",
            "+touched: g.txt",
        ] {
            assert!(d.contains(esperado), "falta '{}' em:\n{}", esperado, d);
        }
    }

    #[test]
    fn test_ficheiros_do_caso_e_args_chegam_aos_dois_lados() {
        let code = "import sys; print(open('in.txt').read(), sys.argv[1:])";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut files = HashMap::new();
        files.insert("in.txt".to_string(), "dados".to_string());
        let caso = Caso {
            name: "in".into(),
            args: vec!["x".into()],
            files,
            ..Default::default()
        };
        assert_eq!(run_parity(&caso, &py, &py), "");
    }

    #[test]
    fn test_env_do_caso_chega_aos_dois_lados_e_resolve_o_diretorio_do_caso() {
        let code = "import os; print(os.environ['KF_X'].endswith('/a'), os.path.samefile(os.environ['KF_X'][:-2], os.getcwd()), os.environ.get('PATH') is not None)";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut env_map = HashMap::new();
        env_map.insert("KF_X".to_string(), "{root}/a".to_string());
        let caso = Caso {
            name: "env".into(),
            args: vec![],
            env: env_map,
            ..Default::default()
        };
        let res = run(&py, &caso).unwrap();
        let parts: Vec<&str> = res.stdout.split_whitespace().collect();
        assert_eq!(parts, vec!["True", "True", "True"]);
        assert_eq!(run_parity(&caso, &py, &py), "");
    }

    #[test]
    fn test_main_devolve_1_e_imprime_o_diff() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("c.json");
        fs::write(&f, r#"{"name": "m", "args": []}"#).unwrap();
        let um = tmp.path().join("um.py");
        let dois = tmp.path().join("dois.py");
        fs::write(&um, "print(1)").unwrap();
        fs::write(&dois, "print(2)").unwrap();
        let py = format!(r#""python3" "{}""#, um.display());
        let args = vec![
            "--py".into(),
            py.clone(),
            "--rs".into(),
            py.clone(),
            f.to_string_lossy().into(),
        ];
        let (out, _, rc) = run_cli(&args);
        assert_eq!(rc, 0);
        assert!(out.contains("OK    m"));
        let rs = format!(r#""python3" "{}""#, dois.display());
        let args = vec![
            "--py".into(),
            py,
            "--rs".into(),
            rs,
            f.to_string_lossy().into(),
        ];
        let (out, _, rc) = run_cli(&args);
        assert_eq!(rc, 1);
        assert!(out.contains("DIFF  m"));
    }

    #[test]
    fn test_correr_conteudo_devolve_rc_stdout_normalizado_e_ficheiros() {
        let code = "import sys;open('o.txt','w').write('x');print('feito');sys.exit(3)";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut files = HashMap::new();
        files.insert("d/a.txt".to_string(), "ola".to_string());
        let caso = Caso {
            args: vec![],
            files,
            ..Default::default()
        };
        let res = run(&py, &caso).unwrap();
        assert_eq!(res.rc, 3);
        assert_eq!(res.stdout.trim(), "feito");
        let mut touched_sorted = res.touched.clone();
        touched_sorted.sort();
        assert_eq!(touched_sorted, vec!["d/a.txt", "o.txt"]);
    }

    #[test]
    fn test_isolar_cria_a_pasta_fora_de_repo_git_com_tmpdir_dentro_de_repo() {
        let repo = tempfile::tempdir().unwrap();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(repo.path())
            .status()
            .unwrap();
        let tmpdir = repo.path().join("tmp");
        fs::create_dir_all(&tmpdir).unwrap();
        let code = "import os, subprocess, pathlib; cwd = os.getcwd(); r = subprocess.run(['git', 'rev-parse', '--show-toplevel'], capture_output=True, text=True); p = pathlib.Path(cwd); marker = any((a / 'AGENTS.md').is_file() and (a / '.claude').is_dir() for a in [p, *p.parents]); print(os.path.realpath(cwd), os.path.realpath(os.environ['TMPDIR']), r.returncode, int(marker))";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut env_map = HashMap::new();
        env_map.insert("TMPDIR".to_string(), tmpdir.to_string_lossy().into_owned());
        let caso = Caso {
            name: "isolar".into(),
            args: vec![],
            env: env_map,
            isolar: true,
            ..Default::default()
        };
        let res = run(&py, &caso).unwrap();
        let (cwd, tmpd, git_rc, marker) = {
            let mut it = res.stdout.split_whitespace();
            (
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
            )
        };
        assert!(
            !Path::new(&cwd).starts_with(&tmpdir),
            "isolar deve ignorar TMPDIR: cwd={cwd} tmpd={tmpd}"
        );
        assert_ne!(
            git_rc, "0",
            "cwd do filho deve estar fora de qualquer repo git: cwd={cwd}"
        );
        assert_eq!(
            marker, "0",
            "cwd do filho não deve ter marcador acima: cwd={cwd}"
        );
    }

    #[test]
    fn test_cwd_absoluto_ou_com_pontos_pai_e_rejeitado() {
        let py = vec![
            "python3".to_string(),
            "-c".to_string(),
            "print(1)".to_string(),
        ];
        for mau in ["/tmp/fora", "../fora", "a/../../fora"] {
            // auditar: ok fixture de teste: inputs maliciosos para verificar rejeição de cwd, 1:1 com test_parity.py
            let mut files = HashMap::new();
            files.insert("x.txt".to_string(), "1".to_string());
            let caso = Caso {
                name: format!("cwd-{mau}"),
                args: vec![],
                files,
                cwd: mau.to_string(),
                ..Default::default()
            };
            let d = run_parity(&caso, &py, &py);
            assert!(
                d.contains(&format!("cwd inválido no caso 'cwd-{mau}'")),
                "falta erro para {mau}: {d}"
            );
        }
    }

    #[test]
    fn test_run_golden_formato_conteudo_compara_rc_stdout_e_ficheiros() {
        let code = "import sys; print('x'); open('o.txt','w').write('y'); sys.exit(2)";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut files = HashMap::new();
        files.insert("a.txt".to_string(), "z".to_string());
        let caso = Caso {
            name: "g".into(),
            args: vec![],
            files,
            ..Default::default()
        };
        let (rc, stdout, ficheiros) = correr_conteudo(&py, &caso).unwrap();
        let ficheiros_hex: HashMap<String, String> = ficheiros
            .iter()
            .map(|(k, v)| (k.clone(), v.iter().map(|b| format!("{b:02x}")).collect()))
            .collect();
        let golden = serde_json::json!({ "rc": rc, "stdout": stdout, "ficheiros": ficheiros_hex });
        let caso_ok = Caso {
            golden: Some(golden.clone()),
            ..caso.clone()
        };
        assert_eq!(run_golden(&caso_ok, &py).unwrap(), "");
        let mut mau = golden;
        mau["rc"] = serde_json::json!(0);
        let caso_mau = Caso {
            golden: Some(mau),
            ..caso
        };
        assert_eq!(run_golden(&caso_mau, &py).unwrap(), "diverge do golden: g");
    }

    #[test]
    fn test_run_golden_formato_touched_compara_rc_stdout_e_touched() {
        let py = vec![
            "python3".to_string(),
            "-c".to_string(),
            "print('oi')".to_string(),
        ];
        let golden = serde_json::json!({ "rc": 0, "stdout": "oi\n", "touched": [] });
        let caso = Caso {
            name: "t".into(),
            golden: Some(golden.clone()),
            ..Default::default()
        };
        assert_eq!(run_golden(&caso, &py).unwrap(), "");
        let mau = serde_json::json!({ "rc": 1, "stdout": "oi\n", "touched": [] });
        let caso_mau = Caso {
            name: "t".into(),
            golden: Some(mau),
            ..Default::default()
        };
        let out = run_golden(&caso_mau, &py).unwrap();
        assert!(out.contains("golden (t)"), "{out}");
        assert!(out.contains("-rc: 1") && out.contains("+rc: 0"), "{out}");
    }

    #[test]
    fn test_run_golden_diverge_devolve_diff() {
        let golden = serde_json::json!({ "rc": 0, "stdout": "a\n", "touched": [] });
        let caso = Caso {
            name: "c".into(),
            golden: Some(golden),
            ..Default::default()
        };
        let py = vec![
            "python3".to_string(),
            "-c".to_string(),
            "print('b')".to_string(),
        ];
        let out = run_golden(&caso, &py).unwrap();
        assert!(out.contains("golden (c)"), "{out}");
        assert!(out.contains("-a") && out.contains("+b"), "{out}");
    }

    #[test]
    fn test_newline_final_divergente_apanhado_pelo_fallback() {
        let a = vec![
            "python3".to_string(),
            "-c".to_string(),
            "import sys; sys.stdout.write('x')".to_string(),
        ];
        let b = vec![
            "python3".to_string(),
            "-c".to_string(),
            "print('x')".to_string(),
        ];
        let caso = Caso {
            name: "newline".into(),
            ..Default::default()
        };
        let d = run_parity(&caso, &a, &b);
        assert!(d.starts_with("py != rs mas _lines coincide"), "{d}");
        assert!(d.contains("'x'") && d.contains("'x\\n'"), "{d}");
    }

    #[test]
    fn test_lado_python_forca_kf_rs_0_para_nao_delegar_no_kf() {
        let code = "import os; print(os.environ.get('KF_RS'))";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let mut env_map = HashMap::new();
        env_map.insert("KF_RS".to_string(), "da-stop".to_string());
        let caso_env = Caso {
            name: "kf_rs".into(),
            env: env_map,
            ..Default::default()
        };
        assert_eq!(
            run_com_forca(&py, &caso_env, true).unwrap().stdout,
            "da-stop\n"
        );
        let caso = Caso {
            name: "kf_rs".into(),
            ..Default::default()
        };
        assert_eq!(run_com_forca(&py, &caso, true).unwrap().stdout, "0\n");
        assert_eq!(run(&py, &caso).unwrap().stdout, "None\n");
    }

    #[test]
    fn test_caso_version_golden_real() {
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root = manifest.parent().unwrap().parent().unwrap();
        let kf = root.join("target").join("debug").join("kf");
        if !kf.exists() {
            eprintln!(
                "skip: binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)"
            );
            return;
        }
        let kf = kf.to_string_lossy().to_string();
        let fixtures = root
            .join("core")
            .join("scripts")
            .join("fixtures")
            .join("parity-version");
        let casos = load_cases(&[fixtures]).unwrap();
        let nomes: Vec<&str> = casos.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(nomes, vec!["01-normal", "02-args-ignorados"]);
        for c in &casos {
            assert_eq!(
                run_golden_conteudo(c, &[kf.clone(), "version".to_string()]).unwrap(),
                ""
            );
        }
    }

    #[test]
    fn test_main_golden_ok_devolve_0() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("c.json");
        fs::write(
            &f,
            r#"{"name": "g", "args": [], "golden": {"rc": 0, "stdout": "42\n", "ficheiros": {}}}"#,
        )
        .unwrap();
        let args = vec![
            "--golden".into(),
            "--rs".into(),
            "python3 -c print(42)".into(),
            f.to_string_lossy().into(),
        ];
        let (out, _, rc) = run_cli(&args);
        assert_eq!(rc, 0);
        assert!(out.contains("OK") && out.contains("g"), "{out}");
    }

    #[test]
    fn test_main_golden_diverge_devolve_1() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("c.json");
        fs::write(
            &f,
            r#"{"name": "g", "args": [], "golden": {"rc": 0, "stdout": "outro\n", "ficheiros": {}}}"#,
        )
        .unwrap();
        let args = vec![
            "--golden".into(),
            "--rs".into(),
            "python3 -c print(42)".into(),
            f.to_string_lossy().into(),
        ];
        let (out, _, rc) = run_cli(&args);
        assert_eq!(rc, 1);
        assert!(out.contains("DIFF"), "{out}");
    }

    #[test]
    fn test_run_golden_sem_golden_devolve_erro_nomeado() {
        let caso = Caso {
            name: "s".into(),
            ..Default::default()
        };
        let e = run_golden(&caso, &["true".to_string()]).unwrap_err();
        assert!(e.contains("sem golden"), "{e}");
    }

    #[test]
    fn test_args_com_root_sao_resolvidos() {
        let code = "import sys; print(sys.argv[1].endswith('/a'))";
        let py = vec!["python3".to_string(), "-c".to_string(), code.to_string()];
        let caso = Caso {
            args: vec!["{root}/a".to_string()],
            ..Default::default()
        };
        let (rc, stdout, _) = correr_conteudo(&py, &caso).unwrap();
        assert_eq!((rc, stdout.trim()), (0, "True"));
        let res = run(&py, &caso).unwrap();
        assert_eq!(res.stdout.trim(), "True");
    }

    #[test]
    fn test_correr_conteudo_env_e_args() {
        let code = "import os,sys;print(os.environ['KF_T'],sys.argv[1])";
        let py = vec![
            "python3".to_string(),
            "-c".to_string(),
            code.to_string(),
            "z".to_string(),
        ];
        let mut env_map = HashMap::new();
        env_map.insert("KF_T".to_string(), "v".to_string());
        let caso = Caso {
            args: vec![],
            env: env_map,
            ..Default::default()
        };
        let res = run(&py, &caso).unwrap();
        assert_eq!((res.rc, res.stdout.trim()), (0, "v z"));
    }
}
