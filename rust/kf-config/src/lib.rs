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
pub const PAINEL_BACKENDS: [&str; 5] = ["auto", "wezterm", "tmux", "herdr", "background"];
pub const COBERTURA_DIFF_DEFEITO: i64 = 85;
pub const FALHAS_SEGUIDAS_DEFEITO: i64 = 3;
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
pub const PROJETOS_ALL: [&str; 3] = ["kaizenflow", "atlas", "outro"];
pub const RAMOS_ALL: [&str; 3] = ["main", "agent/x", ""];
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

pub fn user_name(c: &Map<String, Value>) -> String {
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

pub fn orcamento(c: &Map<String, Value>) -> Value {
    let Some(o) = c.get("orcamento").and_then(Value::as_object) else {
        return Value::Null;
    };
    let usd = |k: &str| {
        numero(o.get(k))
            .filter(|x| *x > 0.0)
            .map(Value::from)
            .unwrap_or(Value::Null)
    };
    let f = inteiro(o.get("falhasSeguidas"))
        .filter(|n| *n >= 1)
        .unwrap_or(FALHAS_SEGUIDAS_DEFEITO);
    json!({"spUsd": usd("spUsd"), "diaUsd": usd("diaUsd"), "falhasSeguidas": f})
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

fn destino_defeito(d: &str) -> [(&'static str, &'static str); 4] {
    match d {
        "vault" => [
            ("commit", "auto"),
            ("push", "auto"),
            ("pr", "auto"),
            ("merge", "nunca"),
        ],
        "kaizen-flow" => [
            ("commit", "auto"),
            ("push", "auto"),
            ("pr", "auto"),
            ("merge", "auto"),
        ],
        _ => [
            ("commit", "auto"),
            ("push", "auto"),
            ("pr", "auto"),
            ("merge", "nunca"),
        ],
    }
}

pub fn destino(c: &Map<String, Value>, project: &str) -> String {
    let sobre = c
        .get("destinos")
        .and_then(Value::as_object)
        .and_then(|d| d.get(project))
        .and_then(Value::as_str);
    if let Some(d) = sobre.filter(|d| ["vault", "kaizen-flow", "repo"].contains(d)) {
        return d.to_string();
    }
    match project {
        "kaizenflow" | "kaizen-flow" => "kaizen-flow",
        "atlas" | "foodlister" => "repo",
        _ => "vault",
    }
    .to_string()
}

pub fn autorizacoes(c: &Map<String, Value>, project: &str) -> Value {
    let m: Map<String, Value> = destino_defeito(&destino(c, project))
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    Value::Object(m)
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

pub fn metodo_autorizacoes(c: &Map<String, Value>, ramo: &str) -> Value {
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
        "qualidade": qualidade(&c), "orcamento": orcamento(&c), "protected_files": protected_files(&c),
        "hooks": hooks(repo),
        "destino": por(&|p| json!(destino(&c, p)), &PROJETOS_ALL),
        "autorizacoes": por(&|p| autorizacoes(&c, p), &PROJETOS_ALL),
        "desenvolvimento": desenvolvimento(&c),
        "metodo_autorizacoes": por(&|r| metodo_autorizacoes(&c, r), &RAMOS_ALL),
    })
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
        "orcamento" => orcamento(&c),
        "protected_files" => json!(protected_files(&c)),
        "hooks" => json!(hooks(repo)),
        "destino" => json!(destino(&c, project)),
        "autorizacoes" => autorizacoes(&c, project),
        "desenvolvimento" => desenvolvimento(&c),
        "metodo_autorizacoes" => metodo_autorizacoes(&c, ramo),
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
        assert_eq!(orcamento(&c), Value::Null);
        assert_eq!(protected_files(&c).len(), 5);
        assert_eq!(desenvolvimento(&c), Value::Null);
        assert_eq!(destino(&c, "x"), "vault");
        assert_eq!(autorizacoes(&c, "x")["pr"], "auto");
        assert_eq!(autorizacoes(&c, "x")["merge"], "nunca");
        assert_eq!(autorizacoes(&c, "kaizenflow")["merge"], "auto");
    }

    #[test]
    fn tipos_errados_caem_no_defeito() {
        let c = mapa(
            json!({"spRoot": 5, "herdr": {"maxPanesPorTab": true}, "qualidade": {"coberturaDiff": 101}, "orcamento": {"falhasSeguidas": 1.5}}),
        );
        assert_eq!(sp_root(&c), DEFAULT_SP_ROOT);
        assert_eq!(herdr(&c)["maxPanesPorTab"], 2);
        assert_eq!(cobertura_diff(&c), json!(85));
        assert_eq!(orcamento(&c)["falhasSeguidas"], 3);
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
        assert_eq!(metodo_autorizacoes(&c, "main")["pr"], "pergunta");
        assert_eq!(metodo_autorizacoes(&c, "agent/x")["pr"], "auto");
        assert_eq!(metodo_autorizacoes(&Map::new(), "x"), Value::Null);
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
}
