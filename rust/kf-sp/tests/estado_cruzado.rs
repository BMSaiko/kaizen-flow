use kf_sp::estado_base::{check_fields, find, name, queue_id, slug as check_slug, Fields, StateError};
use kf_sp::estado_migracao::migrate_old;
use kf_sp::painel_estado::{
    active_queues, claim_slot, create_queue, free_slots, queues, read_queue, read_sp_of, register,
    remove_queue, transition,
};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/bibliotecas")
        .canonicalize()
        .unwrap()
}

fn scripts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts")
        .canonicalize()
        .unwrap()
}

const DETALHES_ESTAVEIS: [&str; 1] = ["não é um objeto JSON"];

fn ilegivel_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(r"(?s)^(estado(?: antigo)? ilegível: .*?) \((.*)\)(; corrigir ou apagar à mão)?$").unwrap()
    })
}

fn norm_msg(msg: &str, root: &Path, antigo: &Path) -> String {
    let msg = msg.replace(&root.display().to_string(), "<raiz>");
    let msg = msg.replace(&antigo.display().to_string(), "<antigo>");
    if let Some(caps) = ilegivel_re().captures(&msg) {
        let detalhe = caps.get(2).map_or("", |m| m.as_str());
        let sufixo = caps.get(3).map_or("", |m| m.as_str());
        if DETALHES_ESTAVEIS.contains(&detalhe) || detalhe.starts_with("estado ") {
            return format!("{} ({detalhe})", caps.get(1).map_or("", |m| m.as_str()));
        }
        return format!("{} (<det>){sufixo}", caps.get(1).map_or("", |m| m.as_str()));
    }
    msg
}

fn escrever(root: &Path, rel: &str, valor: &Value) {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    match valor {
        Value::String(s) => std::fs::write(&p, s.as_bytes()).unwrap(),
        other => std::fs::write(&p, serde_json::to_vec_pretty(other).unwrap()).unwrap(),
    }
}

fn op_antigo(root: &Path, op: &Value) -> Option<()> {
    if let Some(valor) = op.get("antigo") {
        escrever(root, "antigo.json", valor);
        return Some(());
    }
    None
}

fn campos_de(args: &Value) -> Fields {
    args.get("campos")
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(k, v)| {
                    let valor = match v {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        other => Some(kf_sp::estado_base::py_str(other)),
                    };
                    (k.clone(), valor)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(String::from)
}

fn arg_opt_str(args: &Value, key: &str) -> Option<String> {
    match args.get(key) {
        Some(Value::Null) | None => None,
        Some(v) => Some(match v {
            Value::String(s) => s.clone(),
            other => kf_sp::estado_base::py_str(other),
        }),
    }
}

fn executar_op(root: &Path, op: &Value, agora: Option<chrono::NaiveDateTime>) -> Value {
    let fnome = op["fn"].as_str().unwrap_or_default();
    let args = op.get("args").cloned().unwrap_or_else(|| json!({}));
    let root_opt = Some(root);
    let result: Result<Value, StateError> = (|| {
        match fnome {
            "criar_fila" => {
                let limites = args
                    .get("limites")
                    .and_then(Value::as_object)
                    .cloned();
                let ordem: Vec<String> = args
                    .get("ordem")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                create_queue(
                    arg_opt_str(&args, "programa").as_deref(),
                    args.get("modo").and_then(Value::as_str).unwrap_or("paralelo"),
                    limites,
                    &ordem,
                    root_opt,
                    agora,
                )
                .map(Value::String)
            }
            "registar" => register(
                arg_str(&args, "fila").unwrap_or_default().as_str(),
                arg_str(&args, "slug").unwrap_or_default().as_str(),
                root_opt,
                agora,
                &campos_de(&args),
            )
            .map(Value::Object),
            "ler" => {
                let fila = arg_str(&args, "fila").unwrap_or_default();
                match arg_str(&args, "slug") {
                    Some(slug) => read_sp_of(&fila, &slug, root_opt).map(Value::Object),
                    None => read_queue(&fila, root_opt),
                }
            }
            "procurar" => find(root, arg_str(&args, "slug").unwrap_or_default().as_str())
                .map(Value::String),
            "vagas_livres" => Ok(Value::from(free_slots(root_opt))),
            "transitar" => transition(
                arg_str(&args, "slug").unwrap_or_default().as_str(),
                arg_str(&args, "estado").unwrap_or_default().as_str(),
                arg_opt_str(&args, "msg").as_deref(),
                arg_opt_str(&args, "fila").as_deref(),
                root_opt,
                agora,
                args.get("forcar_done").and_then(Value::as_bool).unwrap_or(false),
                &campos_de(&args),
            )
            .map(Value::Object),
            "reclamar_vaga" => claim_slot(
                arg_str(&args, "slug").unwrap_or_default().as_str(),
                arg_opt_str(&args, "fila").as_deref(),
                root_opt,
                agora,
                &campos_de(&args),
            )
            .map(Value::from),
            "filas" => Ok(Value::Array(queues(root_opt))),
            "remover_fila" => remove_queue(
                arg_str(&args, "fila").unwrap_or_default().as_str(),
                root_opt,
            )
            .map(Value::from),
            "filas_ativas" => Ok(Value::Array(active_queues(root_opt))),
            "migrar_antigo" => {
                let path = if args.get("path").and_then(Value::as_str) == Some("antigo") {
                    Some(root.join("antigo.json"))
                } else {
                    None
                };
                migrate_old(path.as_deref(), root_opt, agora).map(|fid| match fid {
                    Some(f) => Value::String(f),
                    None => Value::Null,
                })
            }
            "nome" => {
                let valor = arg_str(&args, "valor").unwrap_or_default();
                name(&valor, args.get("que").and_then(Value::as_str).unwrap_or("fila"))?;
                Ok(Value::String(valor))
            }
            "slug" => {
                let valor = arg_str(&args, "valor").unwrap_or_default();
                check_slug(&valor)?;
                Ok(Value::String(valor))
            }
            "fila_id" => queue_id(args.get("programa"), agora).map(Value::String),
            "campos" => {
                let campos = check_fields(&campos_de(&args))?;
                let mut out = Map::new();
                for (k, v) in campos {
                    out.insert(k, v.map_or(Value::Null, Value::String));
                }
                Ok(Value::Object(out))
            }
            other => panic!("fn desconhecida: {other}"),
        }
    })();
    match result {
        Ok(valor) => json!({"ok": true, "valor": valor}),
        Err(e) => json!({
            "ok": false,
            "tipo": if e.no_slot { "SemVaga" } else { "ErroEstado" },
            "erro": norm_msg(&e.msg, root, &root.join("antigo.json")),
        }),
    }
}

fn snapshot(root: &Path) -> Value {
    let mut out = Map::new();
    let mut files: Vec<PathBuf> = Vec::new();
    fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                walk(&p, files);
            } else if p.extension().is_some_and(|x| x == "json") {
                files.push(p);
            }
        }
    }
    walk(root, &mut files);
    files.sort();
    for p in files {
        let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let bruto = std::fs::read_to_string(&p).unwrap();
        let valor = serde_json::from_str::<Value>(&bruto).unwrap_or_else(|_| Value::String(bruto));
        out.insert(rel, valor);
    }
    Value::Object(out)
}

fn estado_rust(ent: &Value, root: &Path) -> Value {
    let agora = ent
        .get("agora")
        .and_then(Value::as_str)
        .map(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap());
    let empty_files = Map::new();
    for (rel, valor) in ent.get("files").and_then(Value::as_object).unwrap_or(&empty_files) {
        escrever(root, rel, valor);
    }
    if ent.get("antigo").is_some() {
        escrever(root, "antigo.json", &ent["antigo"]);
    }
    let mut ops = Vec::new();
    let empty_ops: Vec<Value> = Vec::new();
    for op in ent.get("ops").and_then(Value::as_array).unwrap_or(&empty_ops) {
        op_antigo(root, op);
        ops.push(executar_op(root, op, agora));
    }
    let arvore = snapshot(root);
    let bruto = serde_json::to_string(&arvore).unwrap();
    let bruto = bruto
        .replace(&root.display().to_string(), "<raiz>")
        .replace(&root.join("antigo.json").display().to_string(), "<antigo>");
    let arvore_norm: Value = serde_json::from_str(&bruto).unwrap();
    json!({"v": 1, "ops": ops, "arvore": arvore_norm})
}

fn correr_dir(dir: &str, min_casos: usize) {
    let base = fixtures_dir().join(dir);
    let mut casos = 0;
    for caso in std::fs::read_dir(&base).unwrap() {
        let caso = caso.unwrap();
        let path = caso.path();
        if !path.is_dir() {
            continue;
        }
        let ent: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("entrada.json")).unwrap())
                .unwrap_or_else(|e| panic!("entrada.json inválido em {dir}: {e}"));
        let esperado: Value =
            serde_json::from_str(&std::fs::read_to_string(path.join("esperado.json")).unwrap())
                .unwrap_or_else(|e| panic!("esperado.json inválido em {dir}/{}: {e}", caso.file_name().to_string_lossy()));
        let dir_tmp = std::env::temp_dir().join(format!(
            "kf-estado-cruzado-{}-{}-{}",
            std::process::id(),
            dir,
            caso.file_name().to_string_lossy()
        ));
        std::fs::create_dir_all(&dir_tmp).unwrap();
        let obtido = estado_rust(&ent, &dir_tmp);
        assert_eq!(
            esperado, obtido,
            "divergência em {dir}/{}",
            caso.file_name().to_string_lossy()
        );
        std::fs::remove_dir_all(&dir_tmp).ok();
        casos += 1;
    }
    assert!(casos >= min_casos, "{dir}: esperava >= {min_casos} casos, encontrei {casos}");
}

#[test]
fn fixtures_estado_base_contra_rust() {
    correr_dir("estado-base", 5);
}

#[test]
fn fixtures_painel_estado_contra_rust() {
    correr_dir("painel-estado", 10);
}

#[test]
fn fixtures_estado_migracao_contra_rust() {
    correr_dir("estado-migracao", 5);
}

#[test]
fn rust_lê_o_que_python_escreve_e_viceversa() {
    let dir = std::env::temp_dir().join(format!("kf-estado-cruzado-troca-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let agora = Some(chrono::NaiveDateTime::parse_from_str("2026-12-11T10:00:00", "%Y-%m-%dT%H:%M:%S").unwrap());
    let fid = create_queue(Some("prog-x"), "paralelo", None, &["sp-a".to_string()], Some(&dir), agora).unwrap();
    let sp_path = dir.join(&fid).join("sp-a.json");
    let lido_py = std::process::Command::new("python3")
        .env("PYTHONPATH", scripts_dir())
        .env("SP_FILA_ROOT", &dir)
        .args(["-c", "import json, sp_painel_estado as pe\nprint(json.dumps(pe.ler('prog-x', 'sp-a'), ensure_ascii=False))"])
        .output()
        .expect("python3 disponível");
    assert!(
        lido_py.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&lido_py.stderr)
    );
    let do_python: Value = serde_json::from_slice(&lido_py.stdout).unwrap();
    let do_rust = read_sp_of("prog-x", "sp-a", Some(&dir)).unwrap();
    assert_eq!(do_python, Value::Object(do_rust));
    transition("sp-a", "a-correr", None, None, Some(&dir), agora, false, &Vec::new()).unwrap();
    let bruto_rust = std::fs::read(&sp_path).unwrap();
    let py = std::process::Command::new("python3")
        .env("PYTHONPATH", scripts_dir())
        .env("SP_FILA_ROOT", &dir)
        .args(["-c", "import sp_painel_estado as pe\nsp = pe.transitar('sp-a', 'done')\nassert sp['estado'] == 'done'"])
        .status();
    assert!(py.unwrap().success(), "python falhou ao transitar para done");
    assert!(std::fs::read(&sp_path).unwrap() != bruto_rust);
    std::fs::remove_dir_all(&dir).ok();
}