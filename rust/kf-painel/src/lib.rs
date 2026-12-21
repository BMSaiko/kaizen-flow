//! `kf kf-painel-hook`: hook (Stop, Notification, UserPromptSubmit) que atualiza o estado do painel do SP.
//! Porte de `core/scripts/kf_painel_hook.py` (+ `sp_painel_estado.py`, `sp_estado_base.py`, `sp_disco.py`).
//! rc 0 sempre; nunca bloqueia o painel.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

const EVENTOS: [&str; 3] = ["Stop", "Notification", "UserPromptSubmit"];
const ESTADOS: [&str; 6] = [
    "pendente",
    "a-correr",
    "pergunta",
    "done",
    "bloqueado",
    "falhou",
];
const ATIVOS: [&str; 2] = ["a-correr", "pergunta"];
const FINAIS: [&str; 2] = ["done", "falhou"];
const NAO_SP: [&str; 2] = ["fila.json", "vigia.json"];
const MAX_PARALELO: i64 = 3;
const ESPERA_LOCK_S: f64 = 15.0;

/// Estado de um SP ou de uma fila: objeto JSON com a ordem das chaves preservada (como o `dict` do Python).
type Sp = Map<String, Value>;
type R<T> = Result<T, ()>;

fn s(v: &str) -> Value {
    Value::String(v.to_string())
}

fn state_of(sp: &Sp) -> Option<&str> {
    sp.get("estado").and_then(Value::as_str)
}

fn nome_valido(valor: &str) -> bool {
    let b = valor.as_bytes();
    if b.is_empty() || b.len() > 150 || !b[0].is_ascii_alphanumeric() {
        return false;
    }
    if !b
        .iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    {
        return false;
    }
    if valor.contains("..") || valor.ends_with('.') {
        return false;
    }
    let base = valor
        .to_ascii_lowercase()
        .split('.')
        .next()
        .unwrap_or("")
        .to_string();
    !matches!(base.as_str(), "con" | "prn" | "aux" | "nul")
        && !(base.starts_with("com")
            && base[3..].parse::<u32>().is_ok_and(|n| (1..=9).contains(&n)))
        && !(base.starts_with("lpt")
            && base[3..].parse::<u32>().is_ok_and(|n| (1..=9).contains(&n)))
}

fn slug_valido(valor: &str) -> bool {
    nome_valido(valor) && !valor.eq_ignore_ascii_case("fila")
}

fn raiz(root: Option<&str>) -> PathBuf {
    if let Some(r) = root.filter(|r| !r.is_empty()) {
        return PathBuf::from(r);
    }
    if let Some(v) = std::env::var("SP_FILA_ROOT").ok().filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    Path::new(&home).join(".claude").join("sp-fila")
}

/// Timestamp dos estados: `KF_AGORA` ou o relógio local em ISO8601 com segundos (`datetime.now().isoformat(timespec="seconds")`).
fn ts() -> String {
    if let Some(v) = std::env::var("KF_AGORA").ok().filter(|v| !v.is_empty()) {
        return v;
    }
    let epoch = kf_disco::agora() as i64;
    let dias = epoch.div_euclid(86_400);
    let (ano, mes, dia) = civil(dias);
    let t = epoch.rem_euclid(86_400);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}",
        t / 3600,
        (t % 3600) / 60,
        t % 60
    )
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn read_json_strict(path: &Path) -> R<Sp> {
    let txt = std::fs::read_to_string(path).map_err(|_| ())?;
    match serde_json::from_str::<Value>(&txt) {
        Ok(Value::Object(o)) => Ok(o),
        _ => Err(()),
    }
}

fn read_sp(path: &Path) -> R<Sp> {
    let sp = read_json_strict(path)?;
    match state_of(&sp) {
        Some(e) if ESTADOS.contains(&e) => Ok(sp),
        _ => Err(()),
    }
}

/// Pastas de fila dentro da raiz, por ordem de nome.
fn dirs(r: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(r) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && p.join("fila.json").is_file() {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    out
}

fn sp_files(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let nome = e.file_name().to_string_lossy().to_string();
            let p = e.path();
            if p.is_file()
                && nome.to_ascii_lowercase().ends_with(".json")
                && !NAO_SP.contains(&nome.to_ascii_lowercase().as_str())
            {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    out
}

/// SPs que ocupam vaga em todas as filas; um JSON ilegível conta como ocupado (na dúvida não se abre mais um painel).
fn ativos(r: &Path) -> i64 {
    let mut n = 0;
    for d in dirs(r) {
        for p in sp_files(&d) {
            match read_sp(&p) {
                Ok(sp) => {
                    if state_of(&sp).is_some_and(|e| ATIVOS.contains(&e)) {
                        n += 1;
                    }
                }
                Err(()) => n += 1,
            }
        }
    }
    n
}

/// Fila que regista o slug; em várias, a que ainda não o acabou e, entre essas, a mais recente.
fn procurar(r: &Path, slug: &str) -> R<String> {
    let mut melhor: Option<(bool, String, String)> = None;
    for d in dirs(r) {
        let p = d.join(format!("{slug}.json"));
        if !p.is_file() {
            continue;
        }
        let acabado =
            read_sp(&p).is_ok_and(|sp| state_of(&sp).is_some_and(|e| FINAIS.contains(&e)));
        let criada = read_json_strict(&d.join("fila.json"))
            .ok()
            .and_then(|f| f.get("criada").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();
        let nome = d
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let candidata = (!acabado, criada, nome);
        if melhor.as_ref().is_none_or(|m| candidata > *m) {
            melhor = Some(candidata);
        }
    }
    melhor.map(|(_, _, nome)| nome).ok_or(())
}

fn transitar(
    slug: &str,
    estado: &str,
    root: Option<&str>,
    msg: Option<&str>,
    campos: &[(&str, Option<&str>)],
) -> R<Sp> {
    if !slug_valido(slug) || !ESTADOS.contains(&estado) {
        return Err(());
    }
    let r = raiz(root);
    if !r.is_dir() {
        return Err(());
    }
    kf_disco::bloqueio(&r.join("estado"), ESPERA_LOCK_S, || {
        transition_without_block(&r, slug, estado, msg, campos)
    })
    .map_err(|_| ())?
}

fn transition_without_block(
    r: &Path,
    slug: &str,
    estado: &str,
    msg: Option<&str>,
    campos: &[(&str, Option<&str>)],
) -> R<Sp> {
    let fid = procurar(r, slug)?;
    let p = r.join(&fid).join(format!("{slug}.json"));
    let mut sp = read_sp(&p)?;
    let atual = state_of(&sp).unwrap_or("").to_string();
    let trans: &[&str] = match atual.as_str() {
        "pendente" => &["a-correr", "bloqueado", "falhou"],
        "a-correr" => &["pergunta", "done", "bloqueado", "falhou"],
        "pergunta" => &["a-correr", "done", "bloqueado", "falhou"],
        "bloqueado" => &["a-correr", "pendente", "falhou"],
        "falhou" => &["pendente"],
        "done" => &["bloqueado"],
        _ => &[],
    };
    if estado != atual && !trans.contains(&estado) {
        return Err(());
    }
    if ATIVOS.contains(&estado) && !ATIVOS.contains(&atual.as_str()) && ativos(r) >= MAX_PARALELO {
        return Err(());
    }
    let agora = ts();
    for (k, v) in campos {
        sp.insert((*k).to_string(), v.map(s).unwrap_or(Value::Null));
    }
    if msg.is_some() || estado != atual {
        sp.insert("msg".to_string(), msg.map(s).unwrap_or(Value::Null));
    }
    if estado == "pendente" {
        sp.insert("inicio".to_string(), Value::Null);
    } else if estado == "a-correr"
        && sp
            .get("inicio")
            .and_then(Value::as_str)
            .is_none_or(|v| v.is_empty())
    {
        sp.insert("inicio".to_string(), s(&agora));
    }
    sp.insert(
        "fim".to_string(),
        if FINAIS.contains(&estado) {
            s(&agora)
        } else {
            Value::Null
        },
    );
    sp.insert("estado".to_string(), s(estado));
    sp.insert("atualizado".to_string(), s(&agora));
    let _ = kf_disco::guardar(&p, &Value::Object(sp.clone()));
    Ok(sp)
}

fn filas_slugs(root: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for d in dirs(&raiz(root)) {
        for p in sp_files(&d) {
            if let Ok(sp) = read_sp(&p) {
                if let Some(slug) = sp.get("slug").and_then(Value::as_str) {
                    out.push(slug.to_string());
                }
            }
        }
    }
    out
}

fn ramo(cwd: Option<&str>) -> Option<String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(["rev-parse", "--abbrev-ref", "HEAD"]);
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|t| !t.is_empty())
}

/// `KAIZEN_SLUG` ganha; senão o ramo `agent/<prefixo>` casa com o slug que o regista (o ramo vem truncado).
fn resolver_slug(env_slug: Option<&str>, ramo: Option<&str>, root: Option<&str>) -> Option<String> {
    if let Some(sl) = env_slug.filter(|sl| !sl.is_empty()) {
        return Some(sl.to_string());
    }
    let prefixo = ramo?.strip_prefix("agent/")?;
    filas_slugs(root)
        .into_iter()
        .filter(|sl| sl.starts_with(prefixo))
        .max()
}

fn sp_feito(slug: &str, cwd: Option<&str>) -> bool {
    let projetos = Path::new(cwd.unwrap_or("."))
        .join("knowledge")
        .join("projects");
    let Ok(a) = std::fs::read_dir(&projetos) else {
        return false;
    };
    for pa in a.flatten() {
        let Ok(b) = std::fs::read_dir(pa.path()) else {
            continue;
        };
        for pb in b.flatten() {
            if pb
                .path()
                .join("sp")
                .join("Done")
                .join(format!("{slug}.md"))
                .is_file()
            {
                return true;
            }
        }
    }
    false
}

/// Aplica o evento ao SP; true se escreveu. Nunca falha por estado em falta, ilegível ou transição inválida.
fn aplicar(evento: &Value, slug: Option<&str>, root: Option<&str>, sp_feito: bool) -> bool {
    let Some(nome) = evento
        .get("hook_event_name")
        .and_then(Value::as_str)
        .filter(|n| EVENTOS.contains(n))
    else {
        return false;
    };
    let Some(slug) = slug else { return false };
    let r = match nome {
        "Notification" => transitar(
            slug,
            "pergunta",
            root,
            None,
            &[("pergunta", Some("notification"))],
        ),
        "Stop" if sp_feito => transitar(slug, "done", root, None, &[("pergunta", None)]),
        "Stop" => transitar(slug, "pergunta", root, None, &[("pergunta", Some("stop"))]),
        _ => transitar(slug, "a-correr", root, None, &[("pergunta", None)]),
    };
    r.is_ok()
}

pub fn run(_args: &[String], stdin: &[u8]) -> (String, String, i32) {
    let texto = String::from_utf8_lossy(stdin).into_owned();
    let evento = serde_json::from_str::<Value>(texto.trim()).unwrap_or(Value::Object(Map::new()));
    let cwd = evento.get("cwd").and_then(Value::as_str);
    let slug = resolver_slug(
        std::env::var("KAIZEN_SLUG").ok().as_deref(),
        ramo(cwd).as_deref(),
        None,
    );
    let feito = slug.as_deref().is_some_and(|sl| sp_feito(sl, cwd));
    let _ = aplicar(&evento, slug.as_deref(), None, feito);
    (String::new(), String::new(), 0)
}

const USO: &str = "usage: kf painel {estado|vivo}\n  estado <estado> [--motivo T] [--slug S] [--root R]\n  vivo [--slug S] [--root R]\n";

fn flag<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

pub fn command(args: &[String]) -> (String, String, i32) {
    match args.first().map(|s| s.as_str()) {
        Some("estado") => estado_cmd(args),
        Some("vivo") => vivo_cmd(args),
        Some("--help") | Some("-h") => (format!("{USO}"), String::new(), 0),
        _ => (String::new(), format!("{USO}"), 2),
    }
}

fn estado_cmd(args: &[String]) -> (String, String, i32) {
    let mut pos: Vec<&str> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(resto) = a.strip_prefix("--") {
            match resto {
                "motivo" | "slug" | "root" => i += 2,
                other if other.starts_with('-') => {
                    return (
                        String::new(),
                        format!("flag desconhecida: --{other}\n{USO}"),
                        2,
                    )
                }
                _ => i += 1,
            }
        } else {
            pos.push(a);
            i += 1;
        }
    }
    let Some(estado) = pos.first().copied() else {
        return (String::new(), format!("faltou o estado\n{USO}"), 2);
    };
    if !ESTADOS.contains(&estado) {
        return (
            String::new(),
            format!("estado desconhecido: {estado}\n{USO}"),
            2,
        );
    }
    let slug = resolver_slug(
        flag(args, "--slug"),
        ramo(flag(args, "--root")).as_deref(),
        flag(args, "--root"),
    );
    let Some(slug) = slug else {
        return (
            String::new(),
            "sem slug: usa KAIZEN_SLUG, um ramo agent/<slug> ou --slug\n".to_string(),
            3,
        );
    };
    let pergunta = if estado == "pergunta" {
        Some(flag(args, "--motivo").unwrap_or("stop"))
    } else {
        None
    };
    match transitar(
        &slug,
        estado,
        flag(args, "--root"),
        None,
        &[("pergunta", pergunta)],
    ) {
        Ok(_) => (String::new(), String::new(), 0),
        Err(()) => (
            String::new(),
            format!("transição inválida ou fila em falta para {slug}\n"),
            3,
        ),
    }
}

fn vivo_cmd(_args: &[String]) -> (String, String, i32) {
    (String::new(), String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILA: &str = "fila-20260101-000000";

    fn escreve(p: &Path, conteudo: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, conteudo).unwrap();
    }

    fn fila(t: &Path, slug: &str, estado: &str) {
        escreve(
            &t.join(FILA).join("fila.json"),
            &format!("{{\"fila\": \"{FILA}\", \"criada\": \"2026-06-15T09:00:00\"}}"),
        );
        escreve(&t.join(FILA).join(format!("{slug}.json")), &format!("{{\"slug\": \"{slug}\", \"estado\": \"{estado}\", \"inicio\": null, \"pergunta\": null}}"));
    }

    fn sp_de(t: &Path, slug: &str) -> Sp {
        read_sp(&t.join(FILA).join(format!("{slug}.json"))).unwrap()
    }

    fn raiz_de(t: &Path) -> String {
        t.to_string_lossy().into_owned()
    }

    #[test]
    fn nome_rejeita_reservados_e_travessias() {
        for bom in ["demo", "kaizenflow-term-estado-2026-11", "a.b_c-1", "com10"] {
            assert!(nome_valido(bom), "{bom}");
        }
        for mau in [
            "",
            "..",
            "a..b",
            "a.",
            "/etc",
            "nul",
            "COM1",
            "lpt9.txt",
            "nul.txt",
            "x".repeat(151).as_str(),
        ] {
            assert!(!nome_valido(mau), "{mau}");
        }
        assert!(nome_valido("fila") && !slug_valido("fila") && slug_valido("FILA.json"));
    }

    #[test]
    fn transicao_valida_escreve_estado_e_limpa_a_pergunta() {
        let t = tempfile::tempdir().unwrap();
        let root = raiz_de(t.path());
        fila(t.path(), "demo", "a-correr");
        assert!(aplicar(
            &serde_json::json!({"hook_event_name": "Stop"}),
            Some("demo"),
            Some(&root),
            false
        ));
        let sp = sp_de(t.path(), "demo");
        assert_eq!(
            (sp["estado"].as_str(), sp["pergunta"].as_str()),
            (Some("pergunta"), Some("stop"))
        );

        assert!(aplicar(
            &serde_json::json!({"hook_event_name": "UserPromptSubmit"}),
            Some("demo"),
            Some(&root),
            false
        ));
        let sp = sp_de(t.path(), "demo");
        assert_eq!(
            (sp["estado"].as_str(), sp["pergunta"].as_str()),
            (Some("a-correr"), None)
        );
        assert_eq!(sp["inicio"], sp["atualizado"]);
        assert!(sp["inicio"].is_string());
    }

    #[test]
    fn stop_com_sp_feito_fecha_e_transicao_invalida_nao_escreve() {
        let t = tempfile::tempdir().unwrap();
        let root = raiz_de(t.path());
        fila(t.path(), "demo", "a-correr");
        assert!(aplicar(
            &serde_json::json!({"hook_event_name": "Stop"}),
            Some("demo"),
            Some(&root),
            true
        ));
        let sp = sp_de(t.path(), "demo");
        assert_eq!(sp["estado"], s("done"));
        assert!(sp["fim"].is_string());

        fila(t.path(), "outro", "bloqueado");
        let p = t.path().join(FILA).join("outro.json");
        let antes = std::fs::read(&p).unwrap();
        assert!(!aplicar(
            &serde_json::json!({"hook_event_name": "Notification"}),
            Some("outro"),
            Some(&root),
            false
        ));
        assert_eq!(std::fs::read(&p).unwrap(), antes);
    }

    #[test]
    fn teto_de_painis_ativos_e_slug_por_prefixo_do_ramo() {
        let t = tempfile::tempdir().unwrap();
        let root = raiz_de(t.path());
        for (i, slug) in [
            "kaizenflow-a-2026-11",
            "kaizenflow-b-2026-11",
            "kaizenflow-c-2026-11",
        ]
        .iter()
        .enumerate()
        {
            fila(t.path(), slug, "a-correr");
            assert_eq!(ativos(t.path()), i as i64 + 1);
        }
        fila(t.path(), "kaizenflow-d-2026-11", "pendente");
        assert!(transitar(
            "kaizenflow-d-2026-11",
            "a-correr",
            Some(&root),
            None,
            &[("pergunta", None)]
        )
        .is_err());
        assert_eq!(
            resolver_slug(None, Some("agent/kaizenflow-a"), Some(&root)).as_deref(),
            Some("kaizenflow-a-2026-11")
        );
        assert_eq!(
            resolver_slug(Some("demo"), Some("agent/kaizenflow-a"), Some(&root)).as_deref(),
            Some("demo")
        );
        assert_eq!(resolver_slug(None, Some("master"), Some(&root)), None);
    }

    #[test]
    fn sem_fila_ou_stdin_lixo_nao_escreve_e_rc_zero() {
        let t = tempfile::tempdir().unwrap();
        let root = raiz_de(t.path());
        assert!(!aplicar(
            &serde_json::json!({"hook_event_name": "Stop"}),
            Some("demo"),
            Some(&root),
            false
        ));
        assert!(!aplicar(
            &Value::Object(Map::new()),
            Some("demo"),
            Some(&root),
            false
        ));
        assert_eq!(run(&[], b"nao \xe9 json").2, 0);
        assert_eq!(run(&[], b"").2, 0);
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn sem_timestamps(txt: &str) -> serde_json::Value {
        let mut v = serde_json::from_str::<serde_json::Value>(txt).unwrap();
        let o = v.as_object_mut().unwrap();
        for k in ["inicio", "fim", "atualizado"] {
            o.remove(k);
        }
        v
    }

    #[test]
    fn command_estado_pergunta_parity_com_hook_notification() {
        let t1 = tempfile::tempdir().unwrap();
        let t2 = tempfile::tempdir().unwrap();
        let r1 = raiz_de(t1.path());
        let r2 = raiz_de(t2.path());
        fila(t1.path(), "demo", "a-correr");
        fila(t2.path(), "demo", "a-correr");
        let (_, err, rc) = command(&args(&[
            "estado",
            "pergunta",
            "--motivo",
            "notification",
            "--slug",
            "demo",
            "--root",
            &r1,
        ]));
        assert_eq!(rc, 0, "{err}");
        assert!(aplicar(
            &serde_json::json!({"hook_event_name": "Notification"}),
            Some("demo"),
            Some(&r2),
            false
        ));
        let a = std::fs::read_to_string(t1.path().join(FILA).join("demo.json")).unwrap();
        let b = std::fs::read_to_string(t2.path().join(FILA).join("demo.json")).unwrap();
        assert_eq!(sem_timestamps(&a), sem_timestamps(&b));
    }

    #[test]
    fn command_estado_a_correr_parity_com_userpromptsubmit() {
        let t1 = tempfile::tempdir().unwrap();
        let t2 = tempfile::tempdir().unwrap();
        let r1 = raiz_de(t1.path());
        let r2 = raiz_de(t2.path());
        fila(t1.path(), "demo", "pergunta");
        fila(t2.path(), "demo", "pergunta");
        let (_, err, rc) = command(&args(&[
            "estado", "a-correr", "--slug", "demo", "--root", &r1,
        ]));
        assert_eq!(rc, 0, "{err}");
        assert!(aplicar(
            &serde_json::json!({"hook_event_name": "UserPromptSubmit"}),
            Some("demo"),
            Some(&r2),
            false
        ));
        let a = std::fs::read_to_string(t1.path().join(FILA).join("demo.json")).unwrap();
        let b = std::fs::read_to_string(t2.path().join(FILA).join("demo.json")).unwrap();
        assert_eq!(sem_timestamps(&a), sem_timestamps(&b));
    }

    #[test]
    fn command_estado_rc_de_uso_transicao_e_subcomando() {
        let t = tempfile::tempdir().unwrap();
        let root = raiz_de(t.path());
        assert_eq!(
            command(&args(&["estado", "xyz", "--slug", "demo", "--root", &root])).2,
            2
        );
        assert_eq!(command(&args(&["estado", "--root", &root])).2, 2);
        assert_eq!(
            command(&args(&[
                "estado", "a-correr", "--slug", "demo", "--root", &root
            ]))
            .2,
            3
        );
        assert_eq!(command(&args(&["xyz"])).2, 2);
        assert_eq!(command(&[]).2, 2);
        fila(t.path(), "demo", "done");
        assert_eq!(
            command(&args(&[
                "estado", "a-correr", "--slug", "demo", "--root", &root
            ]))
            .2,
            3
        );
        assert_eq!(
            command(&args(&[
                "estado",
                "bloqueado",
                "--slug",
                "demo",
                "--root",
                &root
            ]))
            .2,
            0
        );
        let sp = sp_de(t.path(), "demo");
        assert_eq!(sp["estado"], s("bloqueado"));
    }
}
