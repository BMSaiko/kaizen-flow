#![cfg(test)]
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

fn run(home: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(["modelos", "--config", "modelos.json", "local"])
        .args(args)
        .current_dir(home)
        .env("HOME", home)
        .env("PI_MODELS", home.join("pi/models.json"))
        .env("KF_ERRLOG", home.join("err.jsonl"))
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn config(home: &Path, server: &str) {
    let text = format!(
        r#"{{"papeis":{{}},"locais":{{"servidor":"{server}","ativo":"a","perfis":{{"a":{{"fast":"m1","slow":"gone"}},"b":{{}}}}}}}}"#
    );
    std::fs::write(home.join("modelos.json"), text).unwrap();
}

fn serve(replies: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().take(replies) {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf).unwrap();
            let body = r#"{"data":[{"id":"m1"}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    url
}

#[test]
fn status_without_server_answer() {
    let home = tempfile::tempdir().unwrap();
    config(home.path(), "https://nowhere");
    let (rc, out, err) = run(home.path(), &["status"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert_eq!(
        out,
        "servidor https://nowhere: SEM resposta\n* a: fast=m1, slow=gone\n  b: todos os do servidor\n"
    );
}

#[test]
fn status_warns_about_aliases_the_server_lacks() {
    let home = tempfile::tempdir().unwrap();
    let url = serve(1);
    config(home.path(), &url);
    let (rc, out, err) = run(home.path(), &["status"]);
    assert_eq!(rc, 0);
    assert!(
        out.starts_with(&format!("servidor {url}: a responder, 1 modelos\n")),
        "{out}"
    );
    assert_eq!(
        err,
        "aviso: alias 'gone' do perfil não existe no servidor\n"
    );
}

#[test]
fn use_writes_the_pi_provider_and_the_active_profile() {
    let home = tempfile::tempdir().unwrap();
    config(home.path(), "https://nowhere");
    let (rc, out, err) = run(home.path(), &["use", "a"]);
    assert_eq!(rc, 0, "{err}");
    let pi = home.path().join("pi/models.json");
    assert_eq!(
        out,
        format!("perfil local: a (2 modelos no pi, {})\n", pi.display())
    );
    let written = std::fs::read_to_string(&pi).unwrap();
    assert!(written.contains(r#""id": "m1""#), "{written}");
}

#[test]
fn use_rejects_unknown_and_unresolvable_profiles() {
    let home = tempfile::tempdir().unwrap();
    config(home.path(), "https://nowhere");
    for (args, needle) in [
        (&["use", "zz"][..], "perfil desconhecido: zz (há: a, b)"),
        (&["use", "b"], "perfil sem mapa e servidor sem resposta"),
        (&["drop"], "acao inválida: 'drop' (esperado: status|use)"),
    ] {
        let (rc, out, err) = run(home.path(), args);
        assert!(
            rc != 0 && out.is_empty() && err.contains(needle),
            "{args:?} {rc} {err}"
        );
    }
    assert!(!home.path().join("pi/models.json").exists());
}
