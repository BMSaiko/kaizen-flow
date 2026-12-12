use kf_orq::herdr_spike::{
    correr, dry_run, dumps_indent1, parse, plano, Opcoes, Passo, Servidor, SpikeBackend,
};
use serde_json::{json, Value};
use std::time::Duration;

fn opcoes(session: &str, model: &str) -> Opcoes {
    Opcoes {
        dry_run: true,
        session: session.into(),
        kind: "claude".into(),
        model: model.into(),
        prompt: "p".into(),
        timeout_ms: 5,
    }
}

struct Falso {
    chamadas: std::cell::RefCell<Vec<Vec<String>>>,
    falhar_em: Option<String>,
}

impl SpikeBackend for Falso {
    fn herdr(&self, _sessao: &str, argv: &[String]) -> Passo {
        self.chamadas.borrow_mut().push(argv.to_vec());
        let rc = match &self.falhar_em {
            Some(k) if argv.first().map(String::as_str) == Some(k.as_str()) => 1,
            _ => 0,
        };
        let saida = if argv.first().map(String::as_str) == Some("workspace") {
            Some(json!({"result": {"root_pane": {"pane_id": "p1"}}}))
        } else {
            None
        };
        Passo {
            cmd: argv.to_vec(),
            rc,
            saida,
            saida_crua: None,
            stderr: String::new(),
        }
    }
    fn servidor_iniciar(&self, _sessao: &str) -> Option<Box<dyn Servidor>> {
        Some(Box::new(SrvFalso))
    }
    fn esperar(&self, _d: Duration) {}
}

struct SrvFalso;

impl Servidor for SrvFalso {
    fn aguardar(&mut self, _d: Duration) -> bool {
        true
    }
    fn matar(&mut self) {}
}

#[test]
fn dry_run_imprime_oito_comandos() {
    let o = opcoes("x", "haiku");
    let out = dry_run(&o);
    for parte in [
        "workspace create",
        "agent start",
        "agent prompt",
        "agent list",
        "pane close",
        "session delete x",
    ] {
        assert!(out.contains(parte), "falta {parte}");
    }
    assert_eq!(out.matches("herdr --session x").count(), 8);
    assert!(out.contains("-- --model haiku"));
}

#[test]
fn plano_model_vai_apos_separador() {
    let o = opcoes("s", "haiku");
    let ag = &plano(&o)[1];
    assert_eq!(&ag[ag.len() - 3..], ["--", "--model", "haiku"]);
    let sem = opcoes("s", "");
    assert!(!plano(&sem)[1].contains(&"--".to_string()));
}

#[test]
fn correr_sequencia_e_pane() {
    let f = Falso {
        chamadas: Default::default(),
        falhar_em: None,
    };
    let passos = correr(&f, &opcoes("t", ""));
    assert_eq!(passos.len(), 10);
    assert!(passos.iter().all(|p| p.rc == 0));
    let chamadas = f.chamadas.borrow();
    assert!(chamadas
        .iter()
        .any(|c| c[0] == "workspace" && c[1] == "create"));
    let start = chamadas
        .iter()
        .find(|c| c[0] == "agent" && c[1] == "start")
        .unwrap();
    assert_eq!(
        start[start.iter().position(|x| x == "--pane").unwrap() + 1],
        "p1"
    );
    assert!(chamadas
        .iter()
        .any(|c| c[0] == "agent" && c[1] == "explain"));
    assert!(chamadas.iter().any(|c| c[0] == "pane" && c[1] == "read"));
    let ultima = chamadas.last().unwrap();
    assert_eq!(&ultima[..3], ["session", "delete", "t"]);
}

#[test]
fn correr_falha_algum_passo() {
    let f = Falso {
        chamadas: Default::default(),
        falhar_em: Some("agent".into()),
    };
    let passos = correr(&f, &opcoes("t", ""));
    assert!(passos.iter().any(|p| p.rc == 1));
}

#[test]
fn uso_e_rc2() {
    let args: Vec<String> = ["--bogus"].iter().map(|s| s.to_string()).collect();
    let (_, err, rc) = parse(&args)
        .err()
        .map(|(m, rc)| (String::new(), format!("error: {m}\n"), rc))
        .unwrap();
    assert_eq!(rc, 2);
    assert!(err.contains("unrecognized arguments: --bogus"));
    let args: Vec<String> = ["--timeout-ms", "x"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (_, rc) = parse(&args).unwrap_err();
    assert_eq!(rc, 2);
    let args: Vec<String> = ["--session"].iter().map(|s| s.to_string()).collect();
    let (_, rc) = parse(&args).unwrap_err();
    assert_eq!(rc, 2);
}

#[test]
fn dumps_indent1_formato_python() {
    let passos = vec![Passo {
        cmd: vec!["agent".into(), "list".into()],
        rc: 0,
        saida: Some(json!({"result": {"ok": true}})),
        saida_crua: None,
        stderr: "x\ny".into(),
    }];
    let out = dumps_indent1(&passos);
    let esperado = "[\n {\n  \"cmd\": [\n   \"agent\",\n   \"list\"\n  ],\n  \"rc\": 0,\n  \"saida\": {\n   \"result\": {\n    \"ok\": true\n   }\n  },\n  \"stderr\": \"x\\ny\"\n }\n]";
    assert_eq!(out, esperado);
}

#[test]
fn saida_crua_e_nula() {
    let passos = vec![
        Passo {
            cmd: vec![],
            rc: 0,
            saida: None,
            saida_crua: Some("texto".into()),
            stderr: String::new(),
        },
        Passo {
            cmd: vec![],
            rc: 1,
            saida: None,
            saida_crua: None,
            stderr: String::new(),
        },
    ];
    let out = dumps_indent1(&passos);
    assert!(out.contains("\"saida\": \"texto\""));
    assert!(out.contains("\"saida\": null"));
    let _: Value = serde_json::from_str(&out).unwrap();
}
