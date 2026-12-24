//! `kf hooks fire`: porte do `kaizen_hooks.py` (removido; contrato em `docs/contratos-orquestracao.md`).
//!
//! rc: 0 ok (avisos em stderr), 1 hook bloqueante falhou, 2 uso. Repo: `KAIZEN_REPO` ou o diretório atual.

use crate::proc;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USO: &str = "usage: kf hooks fire [-h] [--slug SLUG] [--project PROJECT] [--de DE]\n                     [--para PARA] [--path PATH]\n                     [--phase {all,pre,post}]\n                     event\n";

pub struct Bloqueado(pub String);

fn log_path() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    Path::new(&home).join(".claude").join("kaizen-hooks.log")
}

fn log(linha: &str) {
    let p = log_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
    {
        let ts = chrono_utc();
        let _ = writeln!(f, "{ts} {linha}");
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` sem dependências (algoritmo de dias civis de H. Hinnant).
fn chrono_utc() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (dias, resto) = (s.div_euclid(86400), s.rem_euclid(86400));
    let z = dias + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

/// `str(v)` do Python para um valor JSON de condição.
fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Null => "None".into(),
        o => o.to_string(),
    }
}

fn corresponde(cond: &Value, ctx: &[(String, String)]) -> bool {
    let Some(m) = cond.as_object() else {
        return true;
    };
    m.iter().all(|(k, v)| {
        let atual = ctx
            .iter()
            .find(|(c, _)| c == k)
            .map(|(_, x)| x.as_str())
            .unwrap_or("None");
        atual == py_str(v)
    })
}

fn payload(evento: &str, ctx: &[(String, String)]) -> String {
    let j = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut out = format!("{{\"event\": {}", j(evento));
    for (k, v) in ctx {
        out.push_str(&format!(", {}: {}", j(k), j(v)));
    }
    out.push('}');
    out
}

fn cortar(s: &str) -> String {
    s.trim().chars().take(200).collect()
}

/// Devolve os avisos; `Err(Bloqueado)` se um bloqueante falhar.
pub fn fire(
    evento: &str,
    ctx: &[(String, String)],
    repo: &Path,
    fase: &str,
) -> Result<Vec<String>, Bloqueado> {
    let mut env: Vec<(String, String)> = vec![("KAIZEN_EVENT".into(), evento.into())];
    for (k, v) in ctx {
        env.push((format!("KAIZEN_{}", k.to_uppercase()), v.clone()));
    }
    let entrada = payload(evento, ctx);
    let mut avisos = Vec::new();
    for h in kf_config::hooks(repo) {
        let modo = h["modo"].as_str().unwrap_or("informativo");
        let bloqueante = modo == "bloqueante";
        if h["event"].as_str() != Some(evento) || !corresponde(&h["if"], ctx) {
            continue;
        }
        if fase != "all" && (fase == "pre") != bloqueante {
            continue;
        }
        let cmd = h["cmd"].as_str().unwrap_or("");
        let tv = &h["timeout"];
        let seg = tv.as_f64().unwrap_or(10.0);
        let argv: Vec<&str> = if cfg!(windows) {
            vec!["cmd", "/C", cmd]
        } else {
            vec!["/bin/sh", "-c", cmd]
        };
        let repo_s = repo.to_string_lossy();
        let (ok, detalhe) = match proc::run_ex(
            &argv,
            Some(&repo_s),
            &env,
            Some(&entrada),
            Duration::from_secs_f64(seg),
        ) {
            Ok(s) => (
                s.rc == 0,
                format!(
                    "rc={} {}",
                    s.rc,
                    cortar(if s.stderr.is_empty() {
                        &s.stdout
                    } else {
                        &s.stderr
                    })
                ),
            ),
            Err(e) if e.contains("timeout") => (false, format!("timeout {tv}s")),
            Err(e) => (false, e),
        };
        log(&format!(
            "{evento} {modo} {} {} {detalhe}",
            if ok { "ok" } else { "FALHOU" },
            py_repr(cmd)
        ));
        if !ok {
            let msg = format!("hook {modo} falhou em {evento}: {cmd} ({detalhe})");
            if bloqueante {
                return Err(Bloqueado(msg));
            }
            avisos.push(msg);
        }
    }
    Ok(avisos)
}

/// `repr(str)` do Python (aspas simples, salvo se contiver `'` e nenhuma `"`).
fn py_repr(s: &str) -> String {
    let aspas = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut o = String::from(aspas);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == aspas => {
                o.push('\\');
                o.push(c);
            }
            c => o.push(c),
        }
    }
    o.push(aspas);
    o
}

/// CLI: `kf hooks fire <evento> [--slug S] [--project P] [--de X] [--para Y] [--path P] [--phase all|pre|post]`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let erro_uso = |m: String| {
        (
            String::new(),
            format!("{USO}kf hooks fire: error: {m}\n"),
            2,
        )
    };
    if args.first().map(String::as_str) != Some("fire") {
        return erro_uso("the following arguments are required: cmd".into());
    }
    let (mut evento, mut fase) = (None, "all".to_string());
    let mut ctx_in: Vec<(&str, Option<String>)> = vec![
        ("slug", None),
        ("project", None),
        ("de", None),
        ("para", None),
        ("path", None),
    ];
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        if let Some(nome) = a.strip_prefix("--") {
            let Some(v) = it.next() else {
                return erro_uso(format!("argument --{nome}: expected one argument"));
            };
            if nome == "phase" {
                if !["all", "pre", "post"].contains(&v.as_str()) {
                    return erro_uso(format!("argument --phase: invalid choice: '{v}' (choose from 'all', 'pre', 'post')"));
                }
                fase = v.clone();
            } else if let Some(slot) = ctx_in.iter_mut().find(|(k, _)| *k == nome) {
                slot.1 = Some(v.clone());
            } else {
                return erro_uso(format!("unrecognized arguments: {a}"));
            }
        } else if evento.is_none() {
            evento = Some(a.clone());
        } else {
            return erro_uso(format!("unrecognized arguments: {a}"));
        }
    }
    let Some(evento) = evento else {
        return erro_uso("the following arguments are required: event".into());
    };
    let ctx: Vec<(String, String)> = ctx_in
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k.to_string(), v)))
        .collect();
    let repo = std::env::var("KAIZEN_REPO")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());
    match fire(&evento, &ctx, &repo, &fase) {
        Ok(avisos) => (
            String::new(),
            avisos.iter().map(|w| format!("aviso: {w}\n")).collect(),
            0,
        ),
        Err(Bloqueado(m)) => (String::new(), format!("bloqueado: {m}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uso_e_erro_apontam_para_kf_hooks_fire() {
        let (_, err, rc) = run(&[]);
        assert_eq!(rc, 2);
        assert!(err.starts_with("usage: kf hooks fire "), "{err}");
        assert!(err.contains("kf hooks fire: error:"), "{err}");
        assert!(!err.contains("kaizen_hooks.py"), "{err}");
    }

    #[test]
    fn payload_como_python() {
        let ctx = vec![("slug".to_string(), "á".to_string())];
        assert_eq!(
            payload("sp.created", &ctx),
            r#"{"event": "sp.created", "slug": "á"}"#
        );
    }

    #[test]
    fn repr_python() {
        assert_eq!(py_repr("a'b"), "\"a'b\"");
        assert_eq!(py_repr("a b"), "'a b'");
    }

    #[test]
    fn data_utc() {
        assert!(chrono_utc().ends_with('Z') && chrono_utc().len() == 20);
    }

    #[test]
    fn condicao() {
        let ctx = vec![("slug".to_string(), "a".to_string())];
        assert!(corresponde(&serde_json::json!({"slug": "a"}), &ctx));
        assert!(!corresponde(&serde_json::json!({"project": "x"}), &ctx));
    }
}
