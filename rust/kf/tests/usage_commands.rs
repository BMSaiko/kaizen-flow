#![cfg(test)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn fonte() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("main.rs");
    fs::read_to_string(&p).expect("rust/kf/src/main.rs")
}

fn fonte_commands() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("commands.rs");
    fs::read_to_string(&p).expect("rust/kf/src/commands.rs")
}

fn literais(texto: &str) -> Vec<String> {
    let mut saida = Vec::new();
    let mut resto = texto;
    while let Some(a) = resto.find('"') {
        resto = &resto[a + 1..];
        match resto.find('"') {
            Some(b) => {
                saida.push(resto[..b].to_string());
                resto = &resto[b + 1..];
            }
            None => break,
        }
    }
    saida
}

fn bracos_match(fonte: &str) -> Vec<String> {
    let mut saida = Vec::new();
    for (pos, _) in fonte.match_indices("Some(") {
        let corpo = &fonte[pos + "Some(".len()..];
        let mut profundidade = 1usize;
        let mut literal = String::new();
        let mut dentro = false;
        for c in corpo.chars() {
            if dentro {
                if c == '"' {
                    saida.push(std::mem::take(&mut literal));
                    dentro = false;
                } else {
                    literal.push(c);
                }
                continue;
            }
            match c {
                '(' => profundidade += 1,
                ')' => {
                    profundidade -= 1;
                    if profundidade == 0 {
                        break;
                    }
                }
                '"' => dentro = true,
                _ => {}
            }
        }
    }
    saida
}

fn const_comandos(fonte: &str) -> Vec<String> {
    let inicio = fonte
        .find("pub(crate) const COMMANDS: &[&str] = &[")
        .expect("pub(crate) const COMMANDS em rust/kf/src/commands.rs");
    let cauda = &fonte[inicio..];
    let fim = cauda.find("];").expect("fecho do const COMANDOS");
    literais(&cauda[..fim])
}

fn ordenado(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v.dedup();
    v
}

#[test]
fn bracos_do_match_estao_todos_no_const() {
    let f = fonte();
    let bracos = ordenado(bracos_match(&f));
    let const_ = ordenado(const_comandos(&fonte_commands()));
    let so_no_match: Vec<&String> = bracos.iter().filter(|c| !const_.contains(c)).collect();
    let so_no_const: Vec<&String> = const_.iter().filter(|c| !bracos.contains(c)).collect();
    assert!(
        so_no_match.is_empty() && so_no_const.is_empty(),
        "so no match: {so_no_match:?} · so no const: {so_no_const:?}"
    );
}

#[test]
fn uso_usa_a_lista_const() {
    let f = fonte();
    assert!(
        f.contains("eprintln!(\"uso: kf <{}>\", COMMANDS.join(\"|\"))"),
        "uso tem de ser gerado a partir de COMANDOS"
    );
    assert!(
        !f.contains("uso: kf <version|"),
        "a linha de uso não pode voltar a ser um literal à mão"
    );
}

#[test]
fn sem_argumentos_imprime_todos_os_comandos() {
    let esperado = ordenado(const_comandos(&fonte_commands()));
    let saida = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .output()
        .expect("kf corre");
    assert_eq!(saida.status.code(), Some(2));
    let erro = String::from_utf8_lossy(&saida.stderr);
    let lista = erro
        .strip_prefix("uso: kf <")
        .and_then(|e| e.strip_suffix(">\n"))
        .unwrap_or_else(|| panic!("uso inesperado: {erro}"));
    assert_eq!(
        ordenado(lista.split('|').map(str::to_string).collect()),
        esperado
    );
}
