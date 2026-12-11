use kf_disco::{bloqueio, dono, guardar, ler_json, pid_proprio, tomar, libertar, escrever_lock_sp, caminho_lock_sp, PID_MAX};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn scripts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts")
        .canonicalize()
        .unwrap()
}

fn tmp(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-disco-cruzado-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn python_raw(codigo: &str, envs: &[(&str, &str)]) -> Vec<u8> {
    let mut cmd = Command::new("python3");
    cmd.env("PYTHONPATH", scripts_dir());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let status = cmd.arg("-c").arg(codigo).output().expect("python3 disponível");
    assert!(
        status.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    status.stdout
}

fn python(codigo: &str, envs: &[(&str, &str)]) -> Value {
    serde_json::from_slice(&python_raw(codigo, envs)).expect("python devolve JSON")
}

#[test]
fn python_escreve_lock_rust_le() {
    let d = tmp("py-escreve");
    python_raw(
        "import os, sys, time\n\
         import sp_disco as sd\n\
         sd.escrever_lock_sp(os.environ['Raiz'], 's', {'pid': int(os.environ['PidVivo']), 'painel': 'py', 'ts': time.time(), 'hb': time.time()})\n\
         sd.escrever_lock_sp(os.environ['Raiz'], 'morto', {'pid': 2147483647, 'painel': 'py2', 'ts': 1.0, 'hb': 100.0})\n",
        &[
            ("Raiz", d.to_str().unwrap()),
            ("PidVivo", &pid_proprio().to_string()),
        ],
    );
    let vivo = dono(&d, "s", None);
    assert_eq!(vivo["estado"], "vivo");
    assert_eq!(vivo["pid"], json!(pid_proprio()));
    assert_eq!(vivo["painel"], "py");
    let morto = dono(&d, "morto", None);
    assert_eq!(morto["estado"], "orfao");
    assert_eq!(morto["painel"], "py2");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn rust_escreve_lock_python_le() {
    let d = tmp("rs-escreve");
    let lk = tomar(&d, "s", Some("rs"), Some(pid_proprio())).unwrap();
    let d1 = python(
        "import os, json\n\
         import sp_disco as sd\n\
         print(json.dumps(sd.dono(os.environ['Raiz'], 's')))",
        &[("Raiz", d.to_str().unwrap())],
    );
    assert_eq!(d1["estado"], "vivo");
    assert_eq!(d1["pid"], json!(lk.pid.unwrap()));
    assert_eq!(d1["painel"], "rs");
    assert!(libertar(&d, "s", Some(pid_proprio()), None).unwrap());
    let d2 = python(
        "import os, json\n\
         import sp_disco as sd\n\
         print(json.dumps(sd.dono(os.environ['Raiz'], 's')))",
        &[("Raiz", d.to_str().unwrap())],
    );
    assert_eq!(d2, json!({"estado": "livre"}));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn guardar_e_leitura_cruzados_byte_a_byte() {
    let d = tmp("guardar");
    let estado = json!({"a": [1, 2.5, null], "b": {"c": "é\n\"x\"", "vazio": {}, "l": []}, "z": true});
    let py = d.join("py.json");
    let rs = d.join("rs.json");
    let estado_str = estado.to_string();
    let lido = python(
        "import os, json\n\
         import sp_disco as sd\n\
         sd.guardar(os.environ['Py'], json.loads(os.environ['Estado']))\n\
         print(json.dumps(sd.ler_json(os.environ['Py']), ensure_ascii=False))",
        &[
            ("Py", py.to_str().unwrap()),
            ("Estado", &estado_str),
        ],
    );
    assert_eq!(lido, estado);
    guardar(&rs, &estado).unwrap();
    assert_eq!(std::fs::read(&py).unwrap(), std::fs::read(&rs).unwrap());
    assert_eq!(ler_json(&py).unwrap(), estado);
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn bloqueio_recupera_lock_escrito_pelo_outro_lado() {
    let d = tmp("bloqueio");
    let lock_py = d.join("x.lock");
    python_raw(
        "import os\n\
         open(os.environ['Lock'], 'w').write('2147483647')",
        &[("Lock", lock_py.to_str().unwrap())],
    );
    assert_eq!(bloqueio(&d.join("x"), 1.0, || 7), Ok(7));
    assert!(!lock_py.exists());

    let lock_rs = d.join("y.lock");
    std::fs::write(&lock_rs, PID_MAX.to_string()).unwrap();
    python_raw(
        "import os\nimport sp_disco as sd\nwith sd.bloqueio(os.environ['Alvo'], espera=5):\n    pass\n",
        &[("Alvo", d.join("y").to_str().unwrap())],
    );
    assert!(!lock_rs.exists());
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn lock_de_sp_escrito_por_rust_e_lido_por_python_sem_corrupcao() {
    let d = tmp("sem-corrupcao");
    let lk = tomar(&d, "s", Some("rs"), Some(pid_proprio())).unwrap();
    lk.heartbeat(true).unwrap();
    let d1 = python(
        "import os, json\n\
         import sp_disco as sd\n\
         print(json.dumps(sd.dono(os.environ['Raiz'], 's')))",
        &[("Raiz", d.to_str().unwrap())],
    );
    assert_eq!(d1["estado"], "vivo");
    assert_eq!(d1["pid"], json!(lk.pid.unwrap()));
    assert_eq!(d1["painel"], "rs");
    // lock sem processo (michi por CLI): Rust escreve, Python lê e renova
    escrever_lock_sp(
        &d,
        "s",
        &json!({"pid": null, "painel": "cli", "ts": 1.0, "hb": kf_disco::agora()}),
    )
    .unwrap();
    let d2 = python(
        "import os, json\n\
         import sp_disco as sd\n\
         print(json.dumps({'dono': sd.dono(os.environ['Raiz'], 's'),\n\
                          'renovou': sd.renovar_lock(os.environ['Raiz'], 's')}))",
        &[("Raiz", d.to_str().unwrap())],
    );
    assert_eq!(d2["dono"]["estado"], "vivo");
    assert_eq!(d2["dono"]["painel"], "cli");
    assert_eq!(d2["renovou"], json!(true));
    let hb = ler_json(&caminho_lock_sp(&d, "s")).unwrap()["hb"].as_f64().unwrap();
    assert!(hb > 1.0);
    std::fs::remove_dir_all(&d).ok();
}