//! Leitores puros de `kaizen.config.json` e `kaizen-hooks.json` (porte de `core/scripts/kaizen_config.py`).
//!
//! Contrato JSON v1 em `core/scripts/fixtures/bibliotecas/SCHEMA.md`. Sem ficheiro, JSON inválido ou chave com tipo
//! errado, cada leitor devolve o defeito (o Python rebentava com `spRoot` não-texto; aqui cai no defeito).

use serde_json::{json, Map, Value};
use std::path::Path;

pub const VERSAO: i64 = 1;
pub const DEFAULT_SP_ROOT: &str = "knowledge/projects/kaizen";
pub const DEFAULT_DOCS_ROOT: &str = "knowledge/projects";
pub const CONFIG_NAME: &str = "kaizen.config.json";
pub const HOOKS_NAME: &str = "kaizen-hooks.json";
pub const DEFAULT_USER: &str = "user";
pub const PAINEL_BACKENDS: [&str; 3] = ["auto", "herdr", "background"];
pub const COBERTURA_DIFF_DEFEITO: i64 = 85;
pub const PROTEGIDOS_DEFEITO: [&str; 5] = [
    "MEMORY.md",
    "AGENTS.md",
    "CLAUDE.md",
    "GEMINI.md",
    ".cursor/rules/kaizen-flow.mdc",
];
pub const EVENTS: [&str; 7] = [
    "sp.created",
    "sp.moved",
    "michi.phase.start",
    "michi.phase.end",
    "michi.gate.failed",
    "michi.commit",
    "michi.closed",
];
pub const PROJETOS_ALL: [&str; 3] = ["kaizen-flow", "atlas", "outro"];
pub const RAMOS_ALL: [&str; 3] = ["main", "agent/x", ""];
pub const DOCS_NIVEIS: [&str; 3] = ["minimo", "padrao", "completo"];
pub const DOCS_LINGUAS: [&str; 2] = ["pt", "en"];
pub const DOCS_NIVEL_DEFEITO: &str = "padrao";
pub const DOCS_LINGUA_DEFEITO: &str = "pt";
const FASES_PERFIL: [&str; 2] = ["auditar", "review"];
const METODOS: [&str; 3] = ["worktree-pr", "worktree-merge", "direto"];
const AUTH_VALORES: [&str; 3] = ["auto", "pergunta", "nunca"];
const PR_MERGE_VALORES: [&str; 3] = ["auto-se-verde", "pergunta", "nunca"];
const MERGE_ESTRATEGIAS: [&str; 3] = ["squash", "merge", "rebase"];

/// Conteúdo de `kaizen.config.json` (objeto) ou vazio.
pub fn ler(repo: &Path) -> Map<String, Value> {
    match std::fs::read(repo.join(CONFIG_NAME))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn ler_estricto(repo: &Path) -> Result<Map<String, Value>, String> {
    match std::fs::read(repo.join(CONFIG_NAME)) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => Err(format!("{CONFIG_NAME}: expected an object")),
            Err(e) => Err(format!("{CONFIG_NAME}: invalid JSON ({e})")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(format!("{CONFIG_NAME}: {e}")),
    }
}

pub const TODO_LIMIT_DEFAULT: usize = 40;

pub fn todo_limit(c: &Map<String, Value>, project: &str) -> usize {
    let value = c.get("todoLimit").and_then(|v| match v {
        Value::Object(m) => m.get(project).or_else(|| m.get("default")),
        other => Some(other),
    });
    value
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .unwrap_or(TODO_LIMIT_DEFAULT)
}

/// Caminho como o `pathlib` o normaliza: sem `.` nem `//`; absoluto mantém-se.
fn normalizar(p: &str) -> String {
    let abs = p.starts_with('/');
    let partes: Vec<&str> = p
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    let j = partes.join("/");
    if abs {
        format!("/{j}")
    } else if j.is_empty() {
        ".".into()
    } else {
        j
    }
}

fn texto_ou<'a>(c: &'a Map<String, Value>, k: &str, defeito: &'a str) -> &'a str {
    c.get(k).and_then(Value::as_str).unwrap_or(defeito)
}

pub fn sp_root(c: &Map<String, Value>) -> String {
    normalizar(texto_ou(c, "spRoot", DEFAULT_SP_ROOT))
}

pub fn docs_root(c: &Map<String, Value>) -> String {
    normalizar(texto_ou(c, "docsRoot", DEFAULT_DOCS_ROOT))
}

/// Pythonic `str.strip()`: só espaço Unicode.
fn strip(s: &str) -> &str {
    s.trim()
}

pub(crate) fn user_name(c: &Map<String, Value>) -> String {
    match c.get("userName").and_then(Value::as_str) {
        Some(s) if !strip(s).is_empty() => s.to_string(),
        _ => DEFAULT_USER.to_string(),
    }
}

pub fn painel_backend(c: &Map<String, Value>) -> String {
    match c.get("painelBackend").and_then(Value::as_str) {
        Some(s) if PAINEL_BACKENDS.contains(&s) => s.to_string(),
        _ => "auto".to_string(),
    }
}

/// Inteiro JSON (não bool, não float).
fn inteiro(v: Option<&Value>) -> Option<i64> {
    v.and_then(|x| {
        if x.is_i64() || x.is_u64() {
            x.as_i64()
        } else {
            None
        }
    })
}

/// Número JSON (inteiro ou float), nunca bool.
fn numero(v: Option<&Value>) -> Option<f64> {
    v.filter(|x| x.is_number()).and_then(Value::as_f64)
}

pub fn herdr(c: &Map<String, Value>) -> Value {
    let raw = c.get("herdr").and_then(Value::as_object);
    let n = raw
        .and_then(|r| inteiro(r.get("maxPanesPorTab")))
        .filter(|n| *n >= 1)
        .unwrap_or(2);
    let w = raw
        .and_then(|r| r.get("workspacePorProjeto"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    json!({"maxPanesPorTab": n, "workspacePorProjeto": w})
}

/// Limiar válido (float, como `float(v)` no Python) ou o defeito inteiro 85.
pub fn cobertura_diff(c: &Map<String, Value>) -> Value {
    let v = c
        .get("qualidade")
        .and_then(Value::as_object)
        .and_then(|q| numero(q.get("coberturaDiff")));
    v.filter(|x| (0.0..=100.0).contains(x))
        .map(Value::from)
        .unwrap_or_else(|| json!(COBERTURA_DIFF_DEFEITO))
}

pub const JANELA_DEFEITO: [(&str, f64); 7] = [
    ("ficheirosGrande", 15.0),
    ("ficheirosMedia", 3.0),
    ("horasGrande", 8.0),
    ("horasMedia", 2.0),
    ("passosGrande", 12.0),
    ("riscoAltoFicheiros", 5.0),
    ("logLinhas", 40.0),
];

pub fn janela(c: &Map<String, Value>) -> Value {
    let raw = c.get("janela").and_then(Value::as_object);
    let mut out = Map::new();
    for (k, d) in JANELA_DEFEITO {
        let v = raw
            .and_then(|r| numero(r.get(k)))
            .filter(|x| *x >= 0.0)
            .unwrap_or(d);
        out.insert(k.to_string(), json!(v));
    }
    Value::Object(out)
}

fn comandos(q: &Map<String, Value>, k: &str) -> Vec<String> {
    let mut vistos: Vec<String> = Vec::new();
    for c in q
        .get(k)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        if let Some(s) = c.as_str() {
            let s = strip(s);
            if !s.is_empty() && !vistos.iter().any(|v| v == s) {
                vistos.push(s.to_string());
            }
        }
    }
    vistos
}

pub fn review_enabled(repo: &Path) -> bool {
    ler(repo)
        .get("review")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Perfil `qualidade`, ou `Null` sem perfil.
pub fn qualidade(c: &Map<String, Value>) -> Value {
    let q = match c.get("qualidade").and_then(Value::as_object) {
        Some(q)
            if ["bloqueantes", "consultivos"]
                .iter()
                .any(|k| q.get(*k).is_some_and(Value::is_array)) =>
        {
            q
        }
        _ => return Value::Null,
    };
    let bloq = comandos(q, "bloqueantes");
    let consultivos: Vec<String> = comandos(q, "consultivos")
        .into_iter()
        .filter(|x| !bloq.contains(x))
        .collect();
    let fases: Vec<&str> = match q.get("fases").and_then(Value::as_array) {
        Some(f) => {
            let mapeadas: Vec<&str> = f
                .iter()
                .filter_map(Value::as_str)
                .map(|x| if x == "pentest" { "auditar" } else { x })
                .collect();
            FASES_PERFIL
                .iter()
                .copied()
                .filter(|x| mapeadas.contains(x))
                .collect()
        }
        None => FASES_PERFIL.to_vec(),
    };
    json!({"bloqueantes": bloq, "consultivos": consultivos, "fases": fases})
}

pub fn protected_files(c: &Map<String, Value>) -> Vec<String> {
    match c.get("protectedFiles").and_then(Value::as_array) {
        None => PROTEGIDOS_DEFEITO.iter().map(|s| s.to_string()).collect(),
        Some(v) => v
            .iter()
            .filter_map(Value::as_str)
            .map(strip)
            .filter(|s| !s.is_empty())
            .map(|s| s.replace('\\', "/"))
            .collect(),
    }
}

/// Hooks válidos de `kaizen-hooks.json`; entradas inválidas caem.
pub fn hooks(repo: &Path) -> Vec<Value> {
    let data = std::fs::read(repo.join(HOOKS_NAME))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let mut out = Vec::new();
    let Some(Value::Array(raw)) = data.as_ref().and_then(|d| d.get("hooks")).cloned() else {
        return out;
    };
    for h in raw {
        let Some(h) = h.as_object() else { continue };
        let Some(event) = h
            .get("event")
            .and_then(Value::as_str)
            .filter(|e| EVENTS.contains(e))
        else {
            continue;
        };
        let Some(cmd) = h
            .get("cmd")
            .and_then(Value::as_str)
            .filter(|c| !strip(c).is_empty())
        else {
            continue;
        };
        let modo = h
            .get("modo")
            .cloned()
            .unwrap_or_else(|| json!("informativo"));
        let timeout = h.get("timeout").cloned().unwrap_or_else(|| json!(10));
        let cond = h.get("if").cloned().unwrap_or_else(|| json!({}));
        let modo_ok = matches!(modo.as_str(), Some("bloqueante" | "informativo"));
        let timeout_ok = timeout.is_number() && timeout.as_f64().is_some_and(|t| t > 0.0);
        if !modo_ok || !timeout_ok || !cond.is_object() {
            continue;
        }
        if h.get("enabled").is_some_and(|e| e != &Value::Bool(true)) {
            continue;
        }
        out.push(json!({"event": event, "cmd": cmd, "modo": modo, "timeout": timeout, "if": cond}));
    }
    out
}

fn configured_destination<'a>(c: &'a Map<String, Value>, project: &str) -> Option<&'a str> {
    c.get("destinos")
        .and_then(Value::as_object)
        .and_then(|d| d.get(project))
        .and_then(Value::as_str)
        .filter(|d| ["vault", "kaizen-flow", "repo"].contains(d))
}

pub fn destino(c: &Map<String, Value>, project: &str) -> String {
    configured_destination(c, project)
        .unwrap_or(match project {
            "kaizen-flow" => "kaizen-flow",
            "atlas" | "foodlister" => "repo",
            _ => "vault",
        })
        .to_string()
}

pub fn autorizacoes(c: &Map<String, Value>, project: &str) -> Value {
    let listed = c
        .get("destinos")
        .is_some_and(|d| d.as_object().is_none_or(|d| d.contains_key(project)));
    let merge = if listed && configured_destination(c, project) != Some("kaizen-flow") {
        "nunca"
    } else {
        "auto"
    };
    json!({"commit": "auto", "push": "auto", "pr": "auto", "merge": merge})
}

fn metodo_defeito(m: &str) -> Vec<(&'static str, Value)> {
    let (c, p, pr, vigia, merge) = match m {
        "worktree-pr" => ("auto", "auto", "auto", true, "auto-se-verde"),
        "worktree-merge" => ("auto", "nunca", "nunca", false, "nunca"),
        _ => ("pergunta", "pergunta", "pergunta", false, "pergunta"),
    };
    vec![
        ("commit", json!(c)),
        ("push", json!(p)),
        ("pr", json!(pr)),
        ("pr_vigia", json!(vigia)),
        ("pr_merge", json!(merge)),
    ]
}

/// Método do projeto resolvido, ou `Null` sem método válido.
pub fn desenvolvimento(c: &Map<String, Value>) -> Value {
    let Some(raw) = c.get("desenvolvimento").and_then(Value::as_object) else {
        return Value::Null;
    };
    let Some(metodo) = raw
        .get("metodo")
        .and_then(Value::as_str)
        .filter(|m| METODOS.contains(m))
    else {
        return Value::Null;
    };
    let mut out = Map::new();
    out.insert("metodo".into(), json!(metodo));
    out.insert("ramo_principal".into(), json!("main"));
    out.insert("merge_estrategia".into(), json!("squash"));
    for (k, v) in metodo_defeito(metodo) {
        out.insert(k.into(), v);
    }
    if let Some(rp) = raw
        .get("ramo_principal")
        .and_then(Value::as_str)
        .map(strip)
        .filter(|s| !s.is_empty())
    {
        out.insert("ramo_principal".into(), json!(rp));
    }
    for k in ["commit", "push", "pr"] {
        if let Some(v) = raw
            .get(k)
            .and_then(Value::as_str)
            .filter(|v| AUTH_VALORES.contains(v))
        {
            out.insert(k.into(), json!(v));
        }
    }
    if let Some(b) = raw.get("pr_vigia").and_then(Value::as_bool) {
        out.insert("pr_vigia".into(), json!(b));
    }
    if let Some(v) = raw
        .get("pr_merge")
        .and_then(Value::as_str)
        .filter(|v| PR_MERGE_VALORES.contains(v))
    {
        out.insert("pr_merge".into(), json!(v));
    }
    if let Some(v) = raw
        .get("merge_estrategia")
        .and_then(Value::as_str)
        .filter(|v| MERGE_ESTRATEGIAS.contains(v))
    {
        out.insert("merge_estrategia".into(), json!(v));
    }
    Value::Object(out)
}

pub fn method_authorizations(c: &Map<String, Value>, ramo: &str) -> Value {
    let Value::Object(d) = desenvolvimento(c) else {
        return Value::Null;
    };
    let principal = d["ramo_principal"].as_str().unwrap_or("main");
    let no_principal = ramo.is_empty() || ramo == principal || ramo == "main" || ramo == "master";
    let mut out = Map::new();
    for k in ["commit", "push", "pr"] {
        let v = d[k].as_str().unwrap_or("pergunta");
        out.insert(
            k.into(),
            json!(if v == "auto" && no_principal {
                "pergunta"
            } else {
                v
            }),
        );
    }
    Value::Object(out)
}

/// Todos os leitores num objeto (igual a `config_python` do teste de contrato), com `"v": 1`.
pub fn all(repo: &Path) -> Value {
    let c = ler(repo);
    let por = |f: &dyn Fn(&str) -> Value, ks: &[&str]| {
        Value::Object(ks.iter().map(|k| (k.to_string(), f(k))).collect())
    };
    json!({
        "v": VERSAO,
        "sp_root": sp_root(&c), "docs_root": docs_root(&c), "user_name": user_name(&c),
        "painel_backend": painel_backend(&c), "herdr": herdr(&c), "cobertura_diff": cobertura_diff(&c),
        "qualidade": qualidade(&c), "protected_files": protected_files(&c),
        "hooks": hooks(repo),
        "destino": por(&|p| json!(destino(&c, p)), &PROJETOS_ALL),
        "autorizacoes": por(&|p| autorizacoes(&c, p), &PROJETOS_ALL),
        "desenvolvimento": desenvolvimento(&c),
        "metodo_autorizacoes": por(&|r| method_authorizations(&c, r), &RAMOS_ALL),
    })
}

/// `gate.docs: true` com `docs.nivel` ≥ padrao: o `kf gate` acrescenta o passo `docs-check`.
/// Opt-in: ausente ou `false` mantém o comportamento antigo; `docs.nivel` inválido não corre.
pub fn gate_docs(c: &Map<String, Value>) -> bool {
    let enabled = c
        .get("gate")
        .and_then(|g| g.get("docs"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    enabled
        && docs_settings(c)
            .map(|d| d["nivel"].as_str() != Some("minimo"))
            .unwrap_or(false)
}

pub fn docs_settings(c: &Map<String, Value>) -> Result<Value, String> {
    let mut nivel = DOCS_NIVEL_DEFEITO;
    let mut lingua = DOCS_LINGUA_DEFEITO;
    let mut ignorar: Vec<String> = Vec::new();
    match c.get("docs") {
        None | Some(Value::Null) => {}
        Some(Value::Object(d)) => {
            if let Some(v) = d.get("nivel") {
                nivel = v
                    .as_str()
                    .filter(|x| DOCS_NIVEIS.contains(x))
                    .ok_or_else(|| {
                        format!(
                            "docs.nivel: expected one of {}, got {v}",
                            DOCS_NIVEIS.join("|")
                        )
                    })?;
            }
            if let Some(v) = d.get("lingua") {
                lingua = v
                    .as_str()
                    .filter(|x| DOCS_LINGUAS.contains(x))
                    .ok_or_else(|| {
                        format!(
                            "docs.lingua: expected one of {}, got {v}",
                            DOCS_LINGUAS.join("|")
                        )
                    })?;
            }
            if let Some(v) = d.get("ignorar") {
                let lista = v
                    .as_array()
                    .ok_or_else(|| format!("docs.ignorar: expected a list of strings, got {v}"))?;
                for i in lista {
                    ignorar.push(
                        i.as_str()
                            .filter(|x| !x.is_empty())
                            .ok_or_else(|| {
                                format!("docs.ignorar: expected non-empty strings, got {i}")
                            })?
                            .to_string(),
                    );
                }
            }
        }
        Some(v) => return Err(format!("docs: expected an object, got {v}")),
    }
    Ok(json!({"nivel": nivel, "lingua": lingua, "ignorar": ignorar}))
}

fn valor_de(repo: &Path, leitor: &str, project: &str, ramo: &str) -> Option<Value> {
    let c = ler(repo);
    Some(match leitor {
        "sp_root" => json!(sp_root(&c)),
        "docs_root" => json!(docs_root(&c)),
        "user_name" => json!(user_name(&c)),
        "painel_backend" => json!(painel_backend(&c)),
        "herdr" => herdr(&c),
        "cobertura_diff" => cobertura_diff(&c),
        "qualidade" => qualidade(&c),
        "protected_files" => json!(protected_files(&c)),
        "hooks" => json!(hooks(repo)),
        "destino" => json!(destino(&c, project)),
        "autorizacoes" => autorizacoes(&c, project),
        "desenvolvimento" => desenvolvimento(&c),
        "metodo_autorizacoes" => method_authorizations(&c, ramo),
        _ => return None,
    })
}

fn opcao<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// `kf config <leitor|all> --repo <dir> [--project P] [--ramo R] --json` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let Some(leitor) = args.first().filter(|a| !a.starts_with("--")) else {
        return (
            String::new(),
            "uso: kf config <leitor|all> --repo <dir> [--project P] [--ramo R] --json\n".into(),
            2,
        );
    };
    let Some(repo) = opcao(args, "--repo") else {
        return (String::new(), "kf config: falta --repo\n".into(), 2);
    };
    let repo = Path::new(repo);
    if leitor == "all" {
        return (format!("{}\n", all(repo)), String::new(), 0);
    }
    if leitor == "docs" {
        return match docs_settings(&ler(repo)) {
            Ok(v) => (
                format!("{}\n", json!({"v": VERSAO, "valor": v})),
                String::new(),
                0,
            ),
            Err(e) => (String::new(), format!("kf config: {e}\n"), 2),
        };
    }
    match valor_de(
        repo,
        leitor,
        opcao(args, "--project").unwrap_or(""),
        opcao(args, "--ramo").unwrap_or(""),
    ) {
        Some(v) => (
            format!("{}\n", json!({"v": VERSAO, "valor": v})),
            String::new(),
            0,
        ),
        None => (
            String::new(),
            format!("kf config: leitor desconhecido: {leitor}\n"),
            2,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/bibliotecas/config")
    }

    fn mapa(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn all_igual_ao_esperado_em_todas_as_fixtures() {
        let mut vistas = 0;
        for e in std::fs::read_dir(fixtures()).unwrap() {
            let dir = e.unwrap().path();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(dir.join("esperado.json")).unwrap()).unwrap();
            assert_eq!(all(&dir), esperado, "caso {}", dir.display());
            vistas += 1;
        }
        assert_eq!(vistas, 5);
    }

    #[test]
    fn defeitos_sem_config() {
        let c = Map::new();
        assert_eq!(sp_root(&c), DEFAULT_SP_ROOT);
        assert_eq!(docs_root(&c), DEFAULT_DOCS_ROOT);
        assert_eq!(user_name(&c), "user");
        assert_eq!(painel_backend(&c), "auto");
        assert_eq!(
            herdr(&c),
            json!({"maxPanesPorTab": 2, "workspacePorProjeto": true})
        );
        assert_eq!(cobertura_diff(&c), json!(85));
        assert_eq!(qualidade(&c), Value::Null);
        assert_eq!(protected_files(&c).len(), 5);
        assert_eq!(desenvolvimento(&c), Value::Null);
        assert_eq!(destino(&c, "x"), "vault");
        assert_eq!(autorizacoes(&c, "x")["pr"], "auto");
        assert_eq!(autorizacoes(&c, "x")["merge"], "auto");
        assert_eq!(autorizacoes(&c, "kaizen-flow")["merge"], "auto");
    }

    #[test]
    fn an_unreadable_destination_never_authorizes_the_merge() {
        for v in [json!("Repo"), json!("valt"), json!(3), Value::Null] {
            let c = mapa(json!({"destinos": {"atlas": v}}));
            assert_eq!(autorizacoes(&c, "atlas")["merge"], "nunca");
            assert_eq!(autorizacoes(&c, "foodlister")["merge"], "auto");
        }
        let c = mapa(json!({"destinos": "repo"}));
        assert_eq!(autorizacoes(&c, "atlas")["merge"], "nunca");
        let c = mapa(json!({"destinos": {"atlas": "kaizen-flow"}}));
        assert_eq!(autorizacoes(&c, "atlas")["merge"], "auto");
    }

    #[test]
    fn tipos_errados_caem_no_defeito() {
        let c = mapa(
            json!({"spRoot": 5, "herdr": {"maxPanesPorTab": true}, "qualidade": {"coberturaDiff": 101}}),
        );
        assert_eq!(sp_root(&c), DEFAULT_SP_ROOT);
        assert_eq!(herdr(&c)["maxPanesPorTab"], 2);
        assert_eq!(cobertura_diff(&c), json!(85));
    }

    #[test]
    fn caminhos_normalizados_como_pathlib() {
        assert_eq!(normalizar("./a//b/"), "a/b");
        assert_eq!(normalizar("/x/./y"), "/x/y");
        assert_eq!(normalizar(""), ".");
    }

    #[test]
    fn metodo_no_ramo_principal_pergunta() {
        let c = mapa(json!({"desenvolvimento": {"metodo": "worktree-pr"}}));
        assert_eq!(method_authorizations(&c, "main")["pr"], "pergunta");
        assert_eq!(method_authorizations(&c, "agent/x")["pr"], "auto");
        assert_eq!(method_authorizations(&Map::new(), "x"), Value::Null);
    }

    #[test]
    fn cli_leitor_unico_all_e_erros() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let repo = fixtures().join("completa");
        let r = repo.to_str().unwrap();
        let (out, _, rc) = run(&a(&["user_name", "--repo", r, "--json"]));
        assert_eq!((rc, out.trim()), (0, r#"{"v":1,"valor":"Ana"}"#));
        let (out, _, rc) = run(&a(&[
            "destino",
            "--repo",
            r,
            "--project",
            "atlas",
            "--json",
        ]));
        assert_eq!((rc, out.trim()), (0, r#"{"v":1,"valor":"kaizen-flow"}"#));
        assert_eq!(run(&a(&["all", "--repo", r, "--json"])).2, 0);
        assert_eq!(run(&a(&["nope", "--repo", r])).2, 2);
        assert_eq!(run(&a(&["all"])).2, 2);
        assert_eq!(run(&[]).2, 2);
    }

    #[test]
    fn docs_defaults_and_overrides() {
        assert_eq!(
            docs_settings(&Map::new()).unwrap(),
            json!({"nivel": "padrao", "lingua": "pt", "ignorar": []})
        );
        let c = mapa(json!({"docs": {"nivel": "completo", "lingua": "en", "ignorar": ["risks"]}}));
        assert_eq!(
            docs_settings(&c).unwrap(),
            json!({"nivel": "completo", "lingua": "en", "ignorar": ["risks"]})
        );
        let parcial = mapa(json!({"docs": {"nivel": "minimo"}}));
        assert_eq!(docs_settings(&parcial).unwrap()["lingua"], "pt");
    }

    #[test]
    fn gate_docs_is_opt_in_and_level_gated() {
        assert!(!gate_docs(&mapa(json!({"gate": {"full": ["true"]}}))));
        assert!(!gate_docs(&mapa(json!({"gate": {"docs": false}}))));
        assert!(!gate_docs(&mapa(json!({"gate": {"docs": "true"}}))));
        assert!(gate_docs(&mapa(json!({"gate": {"docs": true}}))));
        assert!(gate_docs(&mapa(
            json!({"gate": {"docs": true}, "docs": {"nivel": "padrao"}})
        )));
        assert!(gate_docs(&mapa(
            json!({"gate": {"docs": true}, "docs": {"nivel": "completo"}})
        )));
        assert!(!gate_docs(&mapa(
            json!({"gate": {"docs": true}, "docs": {"nivel": "minimo"}})
        )));
    }

    #[test]
    fn docs_invalid_values_are_clear_errors() {
        for (v, parte) in [
            (json!({"docs": 5}), "docs: expected an object"),
            (json!({"docs": {"nivel": "x"}}), "docs.nivel"),
            (json!({"docs": {"nivel": 3}}), "docs.nivel"),
            (json!({"docs": {"lingua": "fr"}}), "docs.lingua"),
            (json!({"docs": {"ignorar": "risks"}}), "docs.ignorar"),
            (json!({"docs": {"ignorar": [1]}}), "docs.ignorar"),
            (json!({"docs": {"ignorar": [""]}}), "docs.ignorar"),
        ] {
            let e = docs_settings(&mapa(v.clone())).unwrap_err();
            assert!(e.contains(parte), "{v}: {e}");
        }
    }

    #[test]
    fn cli_docs_reader_reports_errors_with_rc_2() {
        let t = kf_test::scratch(&format!("kf-config-docs-{}", std::process::id()));
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(t.join(CONFIG_NAME), r#"{"docs":{"nivel":"x"}}"#).unwrap();
        let a = [
            "docs".to_string(),
            "--repo".to_string(),
            t.to_str().unwrap().to_string(),
        ];
        let (out, err, rc) = run(&a);
        assert_eq!((out.as_str(), rc), ("", 2));
        assert!(err.contains("docs.nivel"));
        std::fs::write(t.join(CONFIG_NAME), "{}").unwrap();
        let (out, _, rc) = run(&a);
        assert_eq!(rc, 0);
        assert!(out.contains(r#""nivel":"padrao""#));
        std::fs::remove_dir_all(&t).unwrap();
    }
}
