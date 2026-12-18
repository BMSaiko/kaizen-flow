use crate::kf_errors;
use crate::pytext::{splitlines, strip};
use chrono::Utc;
use regex::Regex;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_MSG: usize = 500;
pub const MAX_ARG: usize = 200;
pub const REDACTED: &str = "***";

fn secret_name() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(r"(?i)(token|secret|passw|pwd|api[-_]?key|auth|credential|cookie|private)")
            .unwrap()
    })
}

fn secret_value() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"sk-[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{16,}|xox[abp]-[A-Za-z0-9-]{8,}|AKIA[0-9A-Z]{12,}|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----",
        )
        .unwrap()
    })
}

fn credential_name() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"(?i)(token|secret|passw|api[-_]?key|auth)").unwrap())
}

fn assignment() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"\b([A-Za-z0-9_]+)=\S+").unwrap())
}

fn sensitive_file() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"(?i)(^|[\\/])(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)$",
        )
        .unwrap()
    })
}

pub fn log_path() -> PathBuf {
    if let Ok(env) = std::env::var("KF_ERRLOG") {
        if !env.is_empty() {
            return PathBuf::from(env);
        }
    }
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        if !base.is_empty() {
            return PathBuf::from(base).join("kaizen-flow").join("errors.jsonl");
        }
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".local")
        .join("state")
        .join("kaizen-flow")
        .join("errors.jsonl")
}

pub(crate) fn clean_text(text: &str, limit: usize) -> String {
    let text = kf_core::secret_scan::redact(text, REDACTED);
    let text = secret_value().replace_all(&text, REDACTED).into_owned();
    let text = assignment()
        .replace_all(&text, |caps: &regex::Captures| {
            let name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            if credential_name().is_match(name) {
                format!("{name}={REDACTED}")
            } else {
                caps[0].to_string()
            }
        })
        .into_owned();
    if text.chars().count() <= limit {
        text
    } else {
        let cut: String = text.chars().take(limit).collect();
        format!("{cut}…")
    }
}

pub(crate) fn filter_args(argv: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut hide_next = false;
    for a in argv {
        if hide_next {
            out.push(REDACTED.to_string());
            hide_next = false;
            continue;
        }
        if sensitive_file().is_match(a) {
            out.push(REDACTED.to_string());
            continue;
        }
        if a.starts_with('-') && a.contains('=') {
            let name = a.split('=').next().unwrap_or("");
            out.push(if secret_name().is_match(name) {
                format!("{name}={REDACTED}")
            } else {
                clean_text(a, MAX_ARG)
            });
            continue;
        }
        if a.starts_with('-') && secret_name().is_match(a) {
            out.push(a.clone());
            hide_next = true;
            continue;
        }
        out.push(clean_text(a, MAX_ARG));
    }
    out
}

fn branch() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| strip(&String::from_utf8_lossy(&o.stdout)).to_string())
        .unwrap_or_default()
}

fn rotate(path: &std::path::Path) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= MAX_BYTES) {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".1");
        let _ = std::fs::rename(path, path.with_file_name(name));
    }
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

pub fn register(script: &str, message: &str, rc: Option<i32>, args: &[String]) -> bool {
    register_at(&log_path(), script, message, rc, args, None, None)
}

#[allow(clippy::too_many_arguments)]
pub fn register_at(
    path: &std::path::Path,
    script: &str,
    message: &str,
    rc: Option<i32>,
    args: &[String],
    ec: Option<&str>,
    contexto: Option<&str>,
) -> bool {
    let ts = Utc::now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let args_json = filter_args(args)
        .iter()
        .map(|a| quote(a))
        .collect::<Vec<_>>()
        .join(", ");
    let rc_json = rc
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".to_string());
    let mut line = format!(
        "{{\"ts\": {}, \"script\": {}, \"args\": [{}], \"tipo\": \"mensagem\", \"mensagem\": {}, \"branch\": {}, \"rc\": {rc_json}",
        quote(&ts),
        quote(script),
        args_json,
        quote(&clean_text(message, MAX_MSG)),
        quote(&branch())
    );
    let ec = ec
        .map(str::to_string)
        .or_else(|| kf_errors::ecs_in(message).into_iter().next());
    if let Some(ec) = ec {
        line.push_str(&format!(", \"ec\": {}", quote(&ec)));
    }
    if let Some(contexto) = contexto {
        line.push_str(&format!(
            ", \"contexto\": {}",
            quote(&clean_text(contexto, MAX_MSG))
        ));
    }
    line.push_str("}\n");
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    rotate(path);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .is_ok()
}

fn last_line(text: &str) -> String {
    splitlines(text)
        .into_iter()
        .map(strip)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

pub(crate) fn wrap(
    script: &str,
    args: &[String],
    result: (String, String, i32),
) -> (String, String, i32) {
    wrap_at(&log_path(), script, args, result)
}

pub(crate) fn wrap_at(
    path: &std::path::Path,
    script: &str,
    args: &[String],
    result: (String, String, i32),
) -> (String, String, i32) {
    let (out, err, rc) = result;
    if rc != 0 {
        let last = last_line(&err);
        register_at(
            path,
            script,
            if last.is_empty() {
                format!("rc={rc}")
            } else {
                last
            }
            .as_str(),
            Some(rc),
            args,
            None,
            None,
        );
    }
    (out, err, rc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::path::Path;

    #[test]
    fn fixtures_iguais_ao_esperado() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../core/scripts/fixtures/bibliotecas/errlog");
        let mut vistas = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let caso = e.unwrap().path();
            if !caso.is_dir() {
                continue;
            }
            let ent: Value =
                serde_json::from_slice(&std::fs::read(caso.join("entrada.json")).unwrap()).unwrap();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(caso.join("esperado.json")).unwrap())
                    .unwrap();
            let argv: Vec<String> = ent["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            let script = ent["script"].as_str().unwrap();
            let mensagem = ent["mensagem"].as_str().unwrap();
            let rc = ent.get("rc").and_then(|v| v.as_i64()).map(|v| v as i32);
            let ec = ent.get("ec").and_then(|v| v.as_str());
            let contexto = ent.get("contexto").and_then(|v| v.as_str());
            assert_eq!(
                json!(filter_args(&argv)),
                esperado["filtrar_args"],
                "caso {}",
                caso.display()
            );
            let log =
                std::env::temp_dir().join(format!("kf-errlog-{}-{vistas}", std::process::id()));
            let _ = std::fs::remove_file(&log);
            assert!(register_at(&log, script, mensagem, rc, &argv, ec, contexto));
            let texto = std::fs::read_to_string(&log).unwrap();
            let mut linha: Value = serde_json::from_str(texto.lines().next().unwrap()).unwrap();
            linha.as_object_mut().unwrap().remove("ts");
            linha.as_object_mut().unwrap().remove("branch");
            assert_eq!(linha, esperado["linha"], "caso {}", caso.display());
            let _ = std::fs::remove_file(&log);
            vistas += 1;
        }
        assert!(vistas >= 10, "só {vistas} fixtures vistas");
    }

    #[test]
    fn wrap_regista_falha_e_preserva_rc() {
        let log = std::env::temp_dir().join(format!("kf-errlog-wrap-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&log);
        let args = vec!["--x".to_string()];
        let (out, err, rc) = wrap_at(
            &log,
            "sp-teste",
            &args,
            ("o".to_string(), "erro: boom".to_string(), 2),
        );
        assert_eq!((out.as_str(), err.as_str(), rc), ("o", "erro: boom", 2));
        let texto = std::fs::read_to_string(&log).unwrap();
        let linha: Value = serde_json::from_str(texto.lines().next().unwrap()).unwrap();
        assert_eq!(linha["script"], "sp-teste");
        assert_eq!(linha["rc"], json!(2));
        assert_eq!(linha["args"], json!(["--x"]));
        assert_eq!(linha["mensagem"], "erro: boom");
        let (_, _, rc0) = wrap_at(&log, "sp-teste", &args, ("o".to_string(), String::new(), 0));
        assert_eq!(rc0, 0);
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
        let _ = std::fs::remove_file(&log);
    }

    #[test]
    fn falha_de_escrita_e_silenciosa() {
        let dir = std::env::temp_dir().join(format!("kf-errlog-falha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ocupado = dir.join("ocupado");
        std::fs::write(&ocupado, "x").unwrap();
        let log = ocupado.join("errors.jsonl");
        assert!(!register_at(&log, "sp-x", "boom", None, &[], None, None));
        std::fs::remove_dir_all(&dir).ok();
    }
}
