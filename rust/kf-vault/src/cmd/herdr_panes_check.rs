use std::io::Read;

use serde_json::Value;

use crate::cli;
use crate::herdr_ops::real_exec;

const MAX_PANES_TAB: i64 = 2;

fn contar(doc: &Value) -> Vec<(String, String, usize)> {
    let corpo = match doc.get("result") {
        Some(Value::Object(_)) => doc.get("result").unwrap(),
        _ => doc,
    };
    let mut contagem: Vec<(String, String, usize)> = vec![];
    let panes = corpo
        .get("panes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for p in panes {
        let ws = p
            .get("workspace_id")
            .and_then(Value::as_str)
            .unwrap_or("None");
        let tab = p.get("tab_id").and_then(Value::as_str).unwrap_or("None");
        match contagem.iter_mut().find(|(w, t, _)| w == ws && t == tab) {
            Some((_, _, n)) => *n += 1,
            None => contagem.push((ws.to_string(), tab.to_string(), 1)),
        }
    }
    contagem
}

fn excedidas(contagem: &[(String, String, usize)], maximo: i64) -> Vec<(String, String, usize)> {
    let mut mal: Vec<(String, String, usize)> = contagem
        .iter()
        .filter(|(_, _, n)| *n as i64 > maximo)
        .cloned()
        .collect();
    mal.sort();
    mal
}

fn ler(texto: Option<&str>) -> Result<Value, String> {
    match texto {
        None => {
            let argv: Vec<String> = ["herdr", "pane", "list"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let out = real_exec(&argv)?;
            if out.rc != 0 {
                return Err(format!(
                    "herdr pane list rc {}: {}",
                    out.rc,
                    out.stderr.trim()
                ));
            }
            serde_json::from_str(&out.stdout).map_err(|e| e.to_string())
        }
        Some("-") => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&buf).map_err(|e| e.to_string())
        }
        Some(t) => serde_json::from_str(t).map_err(|e| e.to_string()),
    }
}

pub fn run(args: &[String]) -> u8 {
    let texto = cli::valor(args, "--json");
    let maximo = match cli::valor(args, "--max") {
        Some(m) => match m.parse::<i64>() {
            Ok(v) => v,
            Err(_) => {
                eprintln!("erro: --max: valor inteiro esperado");
                return 2;
            }
        },
        None => MAX_PANES_TAB,
    };
    let doc = match ler(texto.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            println!("ERRO: não consegui ler o herdr pane list: {e}");
            return 2;
        }
    };
    let contagem = contar(&doc);
    let mal = excedidas(&contagem, maximo);
    for (ws, tab, n) in &mal {
        println!("EXCEDIDA workspace={ws} tab={tab} panes={n} (máx {maximo})");
    }
    if !mal.is_empty() {
        return 1;
    }
    println!(
        "OK: {} tab(s), nenhuma com mais de {maximo} panes",
        contagem.len()
    );
    0
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pane(ws: &str, tab: &str, n: usize) -> Value {
        serde_json::json!({"pane_id": format!("{ws}:p{n}"), "workspace_id": ws, "tab_id": format!("{ws}:{tab}")})
    }

    fn doc(panes: Vec<Value>) -> Value {
        serde_json::json!({"id": "cli:pane:list", "result": {"type": "pane_list", "panes": panes}})
    }

    #[test]
    fn contar_agrupa_por_workspace_e_tab() {
        let d = doc(vec![
            pane("w1", "t1", 1),
            pane("w1", "t1", 2),
            pane("w1", "t2", 3),
            pane("w2", "t1", 4),
        ]);
        let c = contar(&d);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], ("w1".into(), "w1:t1".into(), 2));
        assert_eq!(c[1], ("w1".into(), "w1:t2".into(), 1));
        assert_eq!(c[2], ("w2".into(), "w2:t1".into(), 1));
    }

    #[test]
    fn contar_aceita_so_o_result_e_lista_vazia() {
        assert!(contar(&doc(vec![])).is_empty());
        let sem_envelope = serde_json::json!({"panes": [pane("w1", "t1", 1)]});
        assert_eq!(
            contar(&sem_envelope),
            vec![("w1".into(), "w1:t1".into(), 1)]
        );
        assert!(contar(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn excedidas_so_acima_do_maximo() {
        let c = vec![
            ("w1".to_string(), "t1".to_string(), 2),
            ("w1".to_string(), "t2".to_string(), 3),
            ("w2".to_string(), "t1".to_string(), 1),
        ];
        let mal = excedidas(&c, 2);
        assert_eq!(mal, vec![("w1".to_string(), "t2".to_string(), 3)]);
        assert!(excedidas(&c, 3).is_empty());
    }

    #[test]
    fn main_rc0_com_duas_por_tab() {
        let d = doc(vec![
            pane("w1", "t1", 1),
            pane("w1", "t1", 2),
            pane("w2", "t1", 3),
        ]);
        let args = vec!["--json".to_string(), d.to_string()];
        assert_eq!(run(&args), 0);
    }

    #[test]
    fn main_rc1_lista_workspace_tab_e_contagem() {
        let d = doc(vec![
            pane("w1", "t1", 1),
            pane("w1", "t1", 2),
            pane("w1", "t1", 3),
        ]);
        let args = vec!["--json".to_string(), d.to_string()];
        assert_eq!(run(&args), 1);
    }

    #[test]
    fn main_json_invalido_rc2() {
        let args = vec!["--json".to_string(), "isto não é json".to_string()];
        assert_eq!(run(&args), 2);
    }

    #[test]
    fn main_max_personalizado() {
        let d = doc(vec![
            pane("w1", "t1", 1),
            pane("w1", "t1", 2),
            pane("w1", "t1", 3),
        ]);
        let args = vec![
            "--json".to_string(),
            d.to_string(),
            "--max".to_string(),
            "3".to_string(),
        ];
        assert_eq!(run(&args), 0);
    }

    #[test]
    fn main_max_invalido_rc2() {
        let args = vec![
            "--json".to_string(),
            "{}".to_string(),
            "--max".to_string(),
            "x".to_string(),
        ];
        assert_eq!(run(&args), 2);
    }
}
