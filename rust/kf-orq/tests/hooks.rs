#![cfg(test)]
#![cfg(unix)]

use kf_orq::hooks::{fire, Bloqueado};
use serde_json::json;
use std::fs;
use std::path::Path;

fn ctx(pares: &[(&str, &str)]) -> Vec<(String, String)> {
    pares
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn escreve(repo: &Path, hooks: serde_json::Value) {
    fs::write(
        repo.join("kaizen-hooks.json"),
        json!({ "hooks": hooks }).to_string(),
    )
    .unwrap();
}

const CAPTURA: &str = "printf '%s|%s|' \"$KAIZEN_EVENT\" \"${KAIZEN_SLUG:--}\" >> out.txt; cat >> out.txt; echo >> out.txt";
const FALHA: &str = "echo mau >&2; exit 3";

fn caso(nome: &str, home: &Path) -> std::path::PathBuf {
    let repo = home.join(nome);
    fs::create_dir_all(&repo).unwrap();
    repo
}

#[test]
fn hooks_golden_do_python_removido() {
    let home = kf_test::scratch(&format!("kf-hooks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);

    let r = caso("sem-config", &home);
    assert_eq!(
        fire("sp.created", &ctx(&[("slug", "a")]), &r, "all")
            .ok()
            .unwrap(),
        Vec::<String>::new()
    );

    let r = caso("captura", &home);
    escreve(&r, json!([{"event": "sp.created", "cmd": CAPTURA}]));
    assert!(fire(
        "sp.created",
        &ctx(&[("slug", "ábc"), ("project", "p")]),
        &r,
        "all"
    )
    .ok()
    .unwrap()
    .is_empty());
    assert_eq!(
        fs::read_to_string(r.join("out.txt")).unwrap(),
        "sp.created|ábc|{\"event\": \"sp.created\", \"slug\": \"ábc\", \"project\": \"p\"}\n"
    );

    let r = caso("condicao", &home);
    escreve(
        &r,
        json!([{"event": "sp.moved", "cmd": CAPTURA, "if": {"para": "Done"}}]),
    );
    fire("sp.moved", &ctx(&[("para", "Doing")]), &r, "all")
        .ok()
        .unwrap();
    assert!(!r.join("out.txt").exists());
    fire("sp.moved", &ctx(&[("para", "Done")]), &r, "all")
        .ok()
        .unwrap();
    assert!(r.join("out.txt").exists());

    let r = caso("evento-outro", &home);
    escreve(&r, json!([{"event": "sp.created", "cmd": CAPTURA}]));
    fire("sp.moved", &[], &r, "all").ok().unwrap();
    assert!(!r.join("out.txt").exists());

    let r = caso("bloqueante", &home);
    escreve(
        &r,
        json!([{"event": "sp.moved", "cmd": FALHA, "modo": "bloqueante"}]),
    );
    let Err(Bloqueado(m)) = fire("sp.moved", &[], &r, "pre") else {
        panic!("devia bloquear")
    };
    assert_eq!(
        m,
        "hook bloqueante falhou em sp.moved: echo mau >&2; exit 3 (rc=3 mau)"
    );
    assert!(fire("sp.moved", &[], &r, "post").ok().unwrap().is_empty());

    let r = caso("informativo", &home);
    escreve(&r, json!([{"event": "michi.commit", "cmd": FALHA}]));
    let w = fire("michi.commit", &[], &r, "all").ok().unwrap();
    assert_eq!(
        w,
        vec!["hook informativo falhou em michi.commit: echo mau >&2; exit 3 (rc=3 mau)"]
    );
    assert!(fire("michi.commit", &[], &r, "pre")
        .ok()
        .unwrap()
        .is_empty());

    let r = caso("timeout", &home);
    escreve(
        &r,
        json!([{"event": "sp.moved", "cmd": "sleep 5", "timeout": 1, "modo": "bloqueante"}]),
    );
    let Err(Bloqueado(m)) = fire("sp.moved", &[], &r, "all") else {
        panic!("devia bloquear")
    };
    assert!(m.contains("timeout 1s"), "{m}");

    let r = caso("inexistente", &home);
    escreve(
        &r,
        json!([{"event": "sp.moved", "cmd": "kf-nao-existe-xyz"}]),
    );
    let w = fire("sp.moved", &[], &r, "all").ok().unwrap();
    assert_eq!(w.len(), 1);
    assert!(w[0].contains("rc=127"), "{}", w[0]);

    let r = caso("corrompida", &home);
    fs::write(r.join("kaizen-hooks.json"), "{nao json").unwrap();
    assert!(fire("sp.created", &[], &r, "all").ok().unwrap().is_empty());

    let log = fs::read_to_string(home.join(".claude").join("kaizen-hooks.log")).unwrap();
    assert!(log.contains("sp.moved bloqueante FALHOU 'echo mau >&2; exit 3' rc=3 mau"));
    let _ = fs::remove_dir_all(&home);
}
