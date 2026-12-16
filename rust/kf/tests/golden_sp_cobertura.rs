//! Porte de `test_kf_sp_cobertura_parity`: golden de `kf sp-cobertura-diff` sobre repo git
//! real em tempdir (added-lines precisa de diff git); 13+1 cenários com rc e stdout congelados.

use std::fs;
use std::path::Path;
use std::process::Command;

const CODIGO: &str = "def f(x):\n    a = x + 1\n    b = a * 2\n    return b\n";

const PY: &str = "py";

fn git(d: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(d)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} falhou em {}", d.display());
}

fn escrever(caminho: &Path, texto: &str) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, texto).unwrap();
}

fn repo_com_diff(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.email", "t@t"]);
    git(repo, &["config", "user.name", "t"]);
    escrever(&repo.join(format!("base.{PY}")), "x = 1\n");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "base"]);
    escrever(&repo.join(format!("src/mod.{PY}")), CODIGO);
}

fn lcov(repo: &Path, hits: &[(i32, i32)]) -> String {
    let mut linhas = vec![format!("SF:src/mod.{PY}")];
    linhas.extend(hits.iter().map(|(n, h)| format!("DA:{n},{h}")));
    linhas.push("end_of_record".to_string());
    let p = repo.join("lcov.info");
    fs::write(&p, format!("{}\n", linhas.join("\n"))).unwrap();
    p.to_string_lossy().to_string()
}

fn s_100(repo: &Path) -> Vec<String> {
    vec![
        "--cobertura".into(),
        lcov(repo, &[(1, 1), (2, 3), (3, 1), (4, 1)]),
    ]
}

fn s_50(repo: &Path) -> Vec<String> {
    vec![
        "--cobertura".into(),
        lcov(repo, &[(1, 1), (2, 0), (3, 0), (4, 1)]),
    ]
}

fn s_sem_codigo(repo: &Path) -> Vec<String> {
    escrever(
        &repo.join(format!("tests/a.{PY}")),
        "def t():\n    assert 1\n",
    );
    escrever(&repo.join("README.md"), "# x\n");
    escrever(&repo.join("cfg.json"), "{}\n");
    fs::remove_file(repo.join(format!("src/mod.{PY}"))).unwrap();
    vec!["--cobertura".into(), lcov(repo, &[(1, 0)])]
}

fn s_limiar_arg(repo: &Path) -> Vec<String> {
    vec![
        "--cobertura".into(),
        lcov(repo, &[(1, 1), (2, 0), (3, 0), (4, 1)]),
        "--limiar".into(),
        "50".into(),
    ]
}

fn s_limiar_config(repo: &Path) -> Vec<String> {
    escrever(
        &repo.join("kaizen.config.json"),
        "{\"qualidade\": {\"coberturaDiff\": 40}}\n",
    );
    vec![
        "--cobertura".into(),
        lcov(repo, &[(1, 1), (2, 0), (3, 0), (4, 1)]),
    ]
}

fn s_nao_executaveis(repo: &Path) -> Vec<String> {
    vec!["--cobertura".into(), lcov(repo, &[(2, 1), (3, 1)])]
}

fn s_sem_relatorio(_repo: &Path) -> Vec<String> {
    vec![]
}

fn s_ilegivel(repo: &Path) -> Vec<String> {
    escrever(&repo.join("mau.xml"), "<coverage");
    vec![
        "--cobertura".into(),
        repo.join("mau.xml").to_string_lossy().to_string(),
    ]
}

fn s_por_defeito(repo: &Path) -> Vec<String> {
    let linhas = vec![
        format!("SF:src/mod.{PY}"),
        "DA:1,1".to_string(),
        "DA:2,1".to_string(),
        "DA:3,1".to_string(),
        "DA:4,1".to_string(),
        "end_of_record".to_string(),
    ];
    escrever(
        &repo.join("coverage/lcov.info"),
        &format!("{}\n", linhas.join("\n")),
    );
    vec![]
}

fn s_json(repo: &Path) -> Vec<String> {
    let j = repo.join("c.json");
    fs::write(
        &j,
        format!(
            "{{\"files\": {{\"src/mod.{PY}\": {{\"executed_lines\": [1, 2], \"missing_lines\": [3, 4]}}}}}}\n"
        ),
    )
    .unwrap();
    vec!["--cobertura".into(), j.to_string_lossy().to_string()]
}

fn s_json_limiar(repo: &Path) -> Vec<String> {
    let mut args = s_json(repo);
    args.push("--limiar".into());
    args.push("50".into());
    args
}

fn s_xml_absoluto(repo: &Path) -> Vec<String> {
    let x = repo.join("c.xml");
    fs::write(
        &x,
        format!(
            "<coverage><sources><source>{}/src</source></sources><packages><package><classes>\
<class filename=\"mod.{PY}\"><lines><line number=\"1\" hits=\"1\"/><line number=\"2\" hits=\"1\"/>\
<line number=\"3\" hits=\"1\"/><line number=\"4\" hits=\"1\"/></lines></class></classes></package></packages></coverage>",
            repo.join("src").display()
        ),
    )
    .unwrap();
    vec!["--cobertura".into(), x.to_string_lossy().to_string()]
}

fn s_sem_dados(repo: &Path) -> Vec<String> {
    fs::rename(
        repo.join(format!("src/mod.{PY}")),
        repo.join(format!("src/outro.{PY}")),
    )
    .unwrap();
    vec!["--cobertura".into(), lcov(repo, &[(1, 1)])]
}

fn s_xml_branch(repo: &Path) -> Vec<String> {
    let x = repo.join("b.xml");
    fs::write(
        &x,
        format!(
            "<coverage><packages><package><classes><class filename=\"src/mod.{PY}\"><lines>\
<line number=\"1\" hits=\"1\" branch=\"true\" condition-coverage=\"100% (2/2)\"/>\
<line number=\"2\" hits=\"1\" branch=\"true\" condition-coverage=\"100% (2/2)\"/>\
<line number=\"3\" hits=\"1\" branch=\"true\" condition-coverage=\"100% (2/2)\"/>\
<line number=\"4\" hits=\"1\" branch=\"true\" condition-coverage=\"100% (2/2)\"/>\
</lines></class></classes></package></packages></coverage>"
        ),
    )
    .unwrap();
    vec!["--cobertura".into(), x.to_string_lossy().to_string()]
}

fn cenario(nome: &str, rc_esperado: i32, esperado: Option<&str>, setup: fn(&Path) -> Vec<String>) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    repo_com_diff(&repo);
    let args = setup(&repo);
    let kf = env!("CARGO_BIN_EXE_kf");
    let errlog = std::env::temp_dir().join("kf-parity-cobertura-errlog.jsonl");
    let out = Command::new(kf)
        .args(["sp-cobertura-diff", "--repo"])
        .arg(&repo)
        .args(["--base", "HEAD"])
        .args(&args)
        .current_dir(&repo)
        .env("KF_BIN", kf)
        .env("KF_ERRLOG", &errlog)
        .output()
        .expect("executar kf sp-cobertura-diff");
    let rc = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert_eq!(
        rc, rc_esperado,
        "{nome}: rc={rc} esperado={rc_esperado}\nstdout={stdout:?}\nstderr={stderr:?}"
    );
    if let Some(e) = esperado {
        assert!(stdout.contains(e), "{nome}: {e:?} ausente de {stdout:?}");
    }
    if nome == "50-parcial-rc1" {
        assert!(
            stdout.contains(&format!("sem cobertura: src/mod.{PY}:2,3")),
            "{nome}: {stdout:?}"
        );
    }
    if nome == "sem-relatorio-rc2" {
        assert!(stderr.contains("sem relatório"), "{nome}: {stderr:?}");
    }
}

#[test]
fn cento_por_cento_coberto_rc0() {
    cenario("100-coberto-rc0", 0, Some("100.0% (4/4)"), s_100);
}

#[test]
fn cinquenta_parcial_rc1() {
    cenario("50-parcial-rc1", 1, Some("50.0% (2/4)"), s_50);
}

#[test]
fn sem_linhas_de_codigo_rc0() {
    cenario(
        "sem-linhas-de-codigo-rc0",
        0,
        Some("sem linhas de código"),
        s_sem_codigo,
    );
}

#[test]
fn limiar_por_argumento_rc0() {
    cenario(
        "limiar-por-argumento-rc0",
        0,
        Some("limiar 50%"),
        s_limiar_arg,
    );
}

#[test]
fn limiar_por_config_rc0() {
    cenario(
        "limiar-por-config-rc0",
        0,
        Some("limiar 40%"),
        s_limiar_config,
    );
}

#[test]
fn nao_executaveis_nao_contam_rc0() {
    cenario(
        "nao-executaveis-nao-contam-rc0",
        0,
        Some("(2/2)"),
        s_nao_executaveis,
    );
}

#[test]
fn sem_relatorio_rc2() {
    cenario("sem-relatorio-rc2", 2, None, s_sem_relatorio);
}

#[test]
fn relatorio_ilegivel_rc2() {
    cenario("relatorio-ilegivel-rc2", 2, None, s_ilegivel);
}

#[test]
fn relatorio_por_defeito_coverage_rc0() {
    cenario(
        "relatorio-por-defeito-coverage-rc0",
        0,
        Some("100.0% (4/4)"),
        s_por_defeito,
    );
}

#[test]
fn json_coverage_py_rc1() {
    cenario("json-coverage-py-rc1", 1, Some("50.0% (2/4)"), s_json);
}

#[test]
fn json_coverage_py_limiar_rc0() {
    cenario(
        "json-coverage-py-limiar-rc0",
        0,
        Some("limiar 50%"),
        s_json_limiar,
    );
}

#[test]
fn xml_source_absoluto_rc0() {
    cenario(
        "xml-source-absoluto-rc0",
        0,
        Some("100.0% (4/4)"),
        s_xml_absoluto,
    );
}

#[test]
fn xml_branch_atributos_rc0() {
    cenario(
        "xml-branch-atributos-rc0",
        0,
        Some("100.0% (4/4)"),
        s_xml_branch,
    );
}

#[test]
fn sem_dados_nao_contado_rc0() {
    cenario(
        "sem-dados-nao-contado-rc0",
        0,
        Some("sem dados de cobertura"),
        s_sem_dados,
    );
}
