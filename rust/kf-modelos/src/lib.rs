//! Modelo/effort por papel (porte de `core/scripts/modelos.py`): leitura, cadeia, níveis do michi,
//! `render`/`set`/`sync` com EOL preservado. Contrato JSON v1 em `core/scripts/fixtures/bibliotecas/SCHEMA.md`.

mod hook_rewrites;
pub use hook_rewrites::applies_hook_rewrites;

use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const VERSAO: i64 = 1;
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const NIVEIS: [&str; 4] = ["simples", "default", "complexo", "critico"];
const MICHI_DEFAULT: [(&str, &str); 3] = [
    ("simples", "michi-leve"),
    ("default", "michi-exec"),
    ("complexo", "michi-complexo"),
];
const NIVEIS_FIXTURE: [&str; 6] = ["", "simples", "default", "complexo", "critico", "inventado"];

pub type Res<T> = Result<T, String>;

fn str_de(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn lista(v: Option<&Value>) -> Vec<&str> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn papeis(data: &Value) -> &Map<String, Value> {
    static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    data["papeis"].as_object().unwrap_or(&EMPTY)
}

pub fn load(path: &Path) -> Res<Value> {
    let raw =
        std::fs::read(path).map_err(|_| format!("config não encontrada: {}", path.display()))?;
    let data: Value = serde_json::from_slice(&raw)
        .map_err(|e| format!("config inválida ({}): {e}", path.display()))?;
    if !data.get("papeis").is_some_and(Value::is_object) {
        return Err(format!("config sem 'papeis': {}", path.display()));
    }
    Ok(data)
}

pub fn papel<'a>(data: &'a Value, nome: &str) -> Res<&'a Value> {
    let ps = papeis(data);
    match ps.get(nome) {
        Some(p) if p.is_object() && str_de(p.get("model")).is_some() => Ok(p),
        _ => Err(format!(
            "papel desconhecido: {nome} (há: {})",
            ps.keys().cloned().collect::<Vec<_>>().join(", ")
        )),
    }
}

/// Modelo principal seguido do `fallback`, sem repetidos.
pub fn cadeia(data: &Value, nome: &str) -> Res<Vec<String>> {
    let p = papel(data, nome)?;
    let mut out = vec![str_de(p.get("model")).unwrap_or_default().to_string()];
    for m in lista(p.get("fallback")) {
        if !out.iter().any(|x| x == m) {
            out.push(m.to_string());
        }
    }
    Ok(out)
}

/// Avisos por modelo fora de `aliases` e de `conhecidos`; sem nenhuma das listas não avisa.
pub(crate) fn notice_ids(data: &Value) -> Vec<String> {
    let mut validos: Vec<&str> = data
        .get("aliases")
        .and_then(Value::as_object)
        .map(|m| m.values().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    validos.extend(lista(data.get("conhecidos")));
    if validos.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for (nome, p) in papeis(data) {
        if !p.is_object() {
            continue;
        }
        let mut ms = vec![];
        if let Some(m) = str_de(p.get("model")) {
            ms.push(m);
        }
        ms.extend(
            lista(p.get("fallback"))
                .into_iter()
                .filter(|m| !m.is_empty()),
        );
        for m in ms {
            if !validos.contains(&m) {
                out.push(format!("aviso: papel '{nome}' usa o modelo desconhecido '{m}' (não está em aliases nem em conhecidos)"));
            }
        }
    }
    out
}

/// Nível michi -> `({model, effort}, aviso)`; nível desconhecido -> default.
pub fn michi(data: &Value, nivel: &str) -> Res<(Value, Option<String>)> {
    let mut mapa: Vec<(String, String)> = MICHI_DEFAULT
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    if let Some(m) = data.get("michi_modelo").and_then(Value::as_object) {
        for (k, v) in m {
            let v = v.as_str().unwrap_or("").to_string();
            match mapa.iter_mut().find(|(c, _)| c == k) {
                Some(e) => e.1 = v,
                None => mapa.push((k.clone(), v)),
            }
        }
    }
    let mut aviso = None;
    let mut nivel = nivel.to_string();
    if !mapa.iter().any(|(k, _)| *k == nivel) {
        let chaves: Vec<&str> = mapa.iter().map(|(k, _)| k.as_str()).collect();
        aviso = Some(format!(
            "aviso: nível michi '{nivel}' desconhecido ({}); a usar default",
            chaves.join(", ")
        ));
        nivel = "default".into();
    }
    let mut nome = mapa
        .iter()
        .find(|(k, _)| *k == nivel)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    if !papeis(data).contains_key(&nome) {
        aviso = Some(format!(
            "aviso: papel '{nome}' em falta em modelos.json; a usar michi-exec"
        ));
        nome = "michi-exec".into();
    }
    let p = papel(data, &nome)?;
    Ok((
        json!({"model": p["model"], "effort": str_de(p.get("effort")).unwrap_or("low")}),
        aviso,
    ))
}

/// Nível seguinte (ordem de `michi_modelo`; sem config `NIVEIS`); vazio = default; último/desconhecido -> None.
pub(crate) fn proximo_nivel(nivel: &str, data: Option<&Value>) -> Option<String> {
    let custom: Vec<String> = data
        .and_then(|d| d.get("michi_modelo"))
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let ordem: Vec<String> = if custom.is_empty() {
        NIVEIS.iter().map(|s| s.to_string()).collect()
    } else {
        custom
    };
    let nivel = if nivel.is_empty() { "default" } else { nivel };
    let i = ordem.iter().position(|n| n == nivel)?;
    ordem.get(i + 1).cloned()
}

pub fn cli_args(data: &Value, nome: &str) -> Res<Vec<String>> {
    let p = papel(data, nome)?;
    let mut out = vec![
        "--model".to_string(),
        str_de(p.get("model")).unwrap_or_default().to_string(),
    ];
    if let Some(e) = str_de(p.get("effort")) {
        out.extend(["--effort".to_string(), e.to_string()]);
    }
    Ok(out)
}

/// Alias -> ID; ID desconhecido devolve-se igual, com aviso se não parecer um ID.
/// Limite de contexto dos modelos locais (`local_limits.context`, ou o antigo `pi.contexto_efetivo`); `None` se ausente.
pub fn contexto_efetivo(data: &Value) -> Res<Option<i64>> {
    let (section, key) = match data.get("local_limits").filter(|l| l.is_object()) {
        Some(_) => ("local_limits", "context"),
        None => ("pi", "contexto_efetivo"),
    };
    let Some(v) = data.get(section).and_then(|s| s.get(key)) else {
        return Ok(None);
    };
    match v.as_i64() {
        Some(n) if n > 0 => Ok(Some(n)),
        _ => Err(format!(
            "{section}.{key} tem de ser um inteiro > 0 (tokens), não {}",
            py_repr(v)
        )),
    }
}

const CLAUDE_ALIASES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// Alias do Claude Code para um ID (`opus`), para a sessão local o poder trocar; sem alias, o próprio ID.
pub fn session_alias<'a>(data: &'a Value, model: &'a str) -> &'a str {
    CLAUDE_ALIASES
        .into_iter()
        .find(|a| data["aliases"][*a].as_str() == Some(model))
        .unwrap_or(model)
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => {
            if *b {
                "True".into()
            } else {
                "False".into()
            }
        }
        Value::String(s) => format!("'{s}'"),
        outro => outro.to_string(),
    }
}

fn verdadeiro(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        _ => None,
    }
}

/// Comando base do `pi`; `env` sobrepõe (`KF_PI_PROVIDER`/`KF_PI_MODEL`), vazio conta como ausente.
pub fn pi_cmd(data: &Value, nome: &str, env: &dyn Fn(&str) -> Option<String>) -> Res<Vec<String>> {
    let pi = data.get("pi").and_then(Value::as_object);
    let provider = env("KF_PI_PROVIDER")
        .filter(|s| !s.is_empty())
        .or_else(|| verdadeiro(pi.and_then(|p| p.get("provider"))));
    let modelo = env("KF_PI_MODEL").filter(|s| !s.is_empty()).or_else(|| {
        verdadeiro(
            pi.and_then(|p| p.get("papeis"))
                .and_then(Value::as_object)
                .and_then(|m| m.get(nome)),
        )
    });
    match (provider, modelo) {
        (Some(p), Some(m)) => {
            let m = if p == "basalt" { local_alias(data, &m) } else { m };
            Ok(vec!["pi".into(), "--provider".into(), p, "--model".into(), m])
        }
        _ => Err(format!("perfil do pi em falta para '{nome}': definir pi.provider e pi.papeis.{nome} em modelos.json ou KF_PI_PROVIDER/KF_PI_MODEL")),
    }
}

const LOOPBACK: [&str; 3] = ["127.0.0.1", "localhost", "::1"];

/// Equivalente a `urlparse(url)`: (scheme, hostname minúsculo) — o suficiente para o teste de loopback.
fn esquema_e_host(url: &str) -> (String, Option<String>) {
    let url = url.trim_start_matches(|c: char| c.is_ascii_control() || c == ' ');
    let Some((esq, resto)) = url.split_once(':') else {
        return (String::new(), None);
    };
    let ok = esq.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && esq
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if !ok {
        return (String::new(), None);
    }
    let esq = esq.to_ascii_lowercase();
    let Some(r) = resto.strip_prefix("//") else {
        return (esq, None);
    };
    let fim = r.find(['/', '?', '#']).unwrap_or(r.len());
    let auth = &r[..fim];
    let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    let host = if let Some(i) = auth.strip_prefix('[').and_then(|a| a.find(']')) {
        auth[1..=i].to_string()
    } else {
        auth.split(':').next().unwrap_or("").to_string()
    };
    (
        esq,
        if host.is_empty() {
            None
        } else {
            Some(host.to_ascii_lowercase())
        },
    )
}

/// Variáveis de ambiente do `claude` para o perfil `endpoints.<nome>` (só loopback).
pub fn endpoint_env(
    data: &Value,
    nome: Option<&str>,
    modelo: Option<&str>,
) -> Res<Map<String, Value>> {
    let mut env = Map::new();
    let Some(nome) = nome.filter(|n| !n.is_empty()) else {
        return Ok(env);
    };
    let Some(perfis) = data
        .get("endpoints")
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty())
    else {
        return Ok(env);
    };
    let url = perfis
        .get(nome)
        .and_then(Value::as_object)
        .and_then(|p| p.get("base_url"))
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty());
    let Some(url) = url else {
        let ha: Vec<&str> = perfis.keys().map(String::as_str).collect();
        return Err(format!(
            "endpoint desconhecido: {nome} (há: {})",
            ha.join(", ")
        ));
    };
    let (esq, host) = esquema_e_host(url);
    if !(esq == "http" || esq == "https") || !host.as_deref().is_some_and(|h| LOOPBACK.contains(&h))
    {
        return Err(format!(
            "endpoint '{nome}': base_url tem de ser loopback (127.0.0.1/localhost/::1), não {url}"
        ));
    }
    env.insert("ANTHROPIC_BASE_URL".into(), json!(url));
    let alvo = modelo
        .and_then(|m| {
            perfis[nome]
                .get("models")
                .and_then(Value::as_object)
                .and_then(|ms| ms.get(m))
        })
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    if let Some(a) = alvo {
        env.insert("ANTHROPIC_MODEL".into(), json!(a));
    }
    Ok(env)
}

pub fn resolve(data: &Value, modelo: &str) -> (String, Option<String>) {
    let aliases = data.get("aliases").and_then(Value::as_object);
    if let Some(v) = aliases.and_then(|a| a.get(modelo)).and_then(Value::as_str) {
        return (v.to_string(), None);
    }
    if modelo.starts_with("claude-") {
        return (modelo.to_string(), None);
    }
    let nomes = aliases
        .map(|a| a.keys().cloned().collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    (
        modelo.to_string(),
        Some(format!(
            "aviso: '{modelo}' não é alias ({nomes}) nem ID claude-*; gravado tal como está"
        )),
    )
}

/// Papel -> comando de arranque por harness, seguindo a cadeia (model + fallback);
/// sem config, sem papel ou sem entrada no mapa -> `sessao` com aviso (rc 0).
pub fn resolve_papel(
    data: Option<&Value>,
    papel: &str,
    harness: Option<&str>,
) -> Res<(String, Option<String>)> {
    let Some(data) = data else {
        return Ok((
            "sessao".into(),
            Some(format!(
                "aviso: papel '{papel}' sem modelos.json; a usar o modelo da sessao"
            )),
        ));
    };
    let p = match papeis(data).get(papel).filter(|p| p.is_object()) {
        Some(p) => p,
        None => {
            return Ok((
                "sessao".into(),
                Some(format!(
                    "aviso: papel '{papel}' desconhecido; a usar o modelo da sessao"
                )),
            ))
        }
    };
    let mut cadeia = vec![str_de(p.get("model")).unwrap_or("")];
    cadeia.extend(lista(p.get("fallback")));
    let modelos = data.get("modelos").and_then(Value::as_object);
    for m in cadeia.iter().filter(|m| !m.is_empty()) {
        let Some(entry) = modelos
            .and_then(|mm| mm.get(&**m))
            .filter(|e| e.is_object())
        else {
            continue;
        };
        let eh = str_de(entry.get("harness"));
        if let Some(h) = harness {
            if eh != Some(h) {
                continue;
            }
        }
        let model: &str = str_de(entry.get("model")).unwrap_or(m);
        let cmd = match eh {
            Some("claude") => {
                let effort = str_de(p.get("effort")).unwrap_or("low");
                format!("claude --model {model} --effort {effort}")
            }
            Some("pi") => {
                let provider = str_de(entry.get("provider")).unwrap_or("");
                let model = if provider == "basalt" {
                    local_alias(data, model)
                } else {
                    model.to_string()
                };
                format!("pi --provider {provider} --model {model}")
            }
            _ => continue,
        };
        return Ok((cmd, None));
    }
    let motivo = match harness {
        Some(h) => format!(
            "aviso: papel '{papel}' sem modelo para o harness '{h}'; a usar o modelo da sessao"
        ),
        None => format!(
            "aviso: papel '{papel}' sem entrada no mapa de modelos; a usar o modelo da sessao"
        ),
    };
    Ok(("sessao".into(), Some(motivo)))
}

fn eol_de(raw: &[u8]) -> &'static [u8] {
    if raw.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    }
}

fn achar(h: &[u8], n: &[u8], de: usize) -> Option<usize> {
    if n.is_empty() || h.len() < n.len() || de > h.len() - n.len() {
        return None;
    }
    (de..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}

fn separar<'a>(fm: &'a [u8], eol: &[u8]) -> Vec<&'a [u8]> {
    let mut out = vec![];
    let mut ini = 0;
    while let Some(i) = achar(fm, eol, ini) {
        out.push(&fm[ini..i]);
        ini = i + eol.len();
    }
    out.push(&fm[ini..]);
    out
}

fn set_key(fm: &[u8], key: &str, valor: &str, eol: &[u8]) -> Vec<u8> {
    let linha = format!("{key}: {valor}").into_bytes();
    let prefixo = format!("{key}:").into_bytes();
    let mut linhas: Vec<Vec<u8>> = separar(fm, eol).into_iter().map(|l| l.to_vec()).collect();
    match linhas.iter().position(|l| l.starts_with(&prefixo)) {
        Some(i) => linhas[i] = linha,
        None => linhas.push(linha),
    }
    linhas.join(eol)
}

/// Ficheiro com `model:`/`effort:` do papel no frontmatter; resto intacto.
pub fn render(raw: &[u8], p: &Value) -> Res<Vec<u8>> {
    let eol = eol_de(raw);
    let mut abre = b"---".to_vec();
    abre.extend_from_slice(eol);
    if !raw.starts_with(&abre) {
        return Err("ficheiro sem frontmatter".into());
    }
    let mut fecho = eol.to_vec();
    fecho.extend_from_slice(b"---");
    let fim = achar(raw, &fecho, abre.len() - eol.len()).ok_or("frontmatter sem fecho")?;
    let mut fm = set_key(
        &raw[abre.len()..fim],
        "model",
        p["model"].as_str().unwrap_or(""),
        eol,
    );
    if let Some(e) = str_de(p.get("effort")) {
        fm = set_key(&fm, "effort", e, eol);
    }
    let mut out = abre;
    out.extend(fm);
    out.extend_from_slice(&raw[fim..]);
    Ok(out)
}

fn target_path(root: &Path, rel: &str) -> PathBuf {
    let direct = root.join(rel);
    if direct.exists() {
        return direct;
    }
    match rel.strip_prefix(".claude/").map(|r| root.join(r)) {
        Some(core) if core.exists() => core,
        _ => direct,
    }
}

/// Aplica os papéis aos ficheiros de `alvos` (relativos à raiz do repo); devolve os que diferiam.
pub fn sync(path: &Path, check: bool) -> Res<Vec<String>> {
    let data = load(path)?;
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root: PathBuf = abs
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut diff = vec![];
    for (nome, ficheiros) in data
        .get("alvos")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let p = papel(&data, nome)?;
        for rel in ficheiros
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let f = target_path(&root, rel);
            let raw = std::fs::read(&f).map_err(|_| format!("alvo não encontrado: {rel}"))?;
            let mut target = p.clone();
            target["model"] = json!(session_alias(&data, p["model"].as_str().unwrap_or("")));
            let novo = render(&raw, &target).map_err(|e| format!("{rel}: {e}"))?;
            if novo != raw {
                diff.push(rel.to_string());
                if !check {
                    std::fs::write(&f, novo).map_err(|e| format!("{rel}: {e}"))?;
                }
            }
        }
    }
    Ok(diff)
}

/// Grava como o Python (`indent=2`, UTF-8 direto) preservando o EOL do ficheiro anterior.
pub fn save(path: &Path, data: &Value) -> Res<()> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let eol = eol_de(&raw);
    let body = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    let mut out: Vec<u8> = vec![];
    for b in body.bytes() {
        if b == b'\n' {
            out.extend_from_slice(eol)
        } else {
            out.push(b)
        }
    }
    out.extend_from_slice(eol);
    std::fs::write(path, out).map_err(|e| e.to_string())
}

pub fn set(
    path: &Path,
    nome: &str,
    modelo: &str,
    effort: Option<&str>,
) -> Res<(String, Vec<String>, Vec<String>)> {
    let mut data = load(path)?;
    papel(&data, nome)?;
    if let Some(e) = effort {
        if !EFFORTS.contains(&e) {
            return Err(format!(
                "effort inválido: {e} (válidos: {})",
                EFFORTS.join("|")
            ));
        }
    }
    let (model, aviso) = resolve(&data, modelo);
    let p = data["papeis"][nome]
        .as_object_mut()
        .ok_or_else(|| format!("papel desconhecido: {nome}"))?;
    p.insert("model".into(), json!(model));
    if let Some(e) = effort {
        p.insert("effort".into(), json!(e));
    }
    let linha = format!(
        "{nome}: {model} / {}",
        p.get("effort").and_then(Value::as_str).unwrap_or("")
    );
    save(path, &data)?;
    Ok((linha, aviso.into_iter().collect(), sync(path, false)?))
}

fn erro_json<T: Into<Value>>(r: Res<T>) -> Value {
    match r {
        Ok(v) => json!({"valor": v.into(), "erro": null}),
        Err(e) => json!({"valor": null, "erro": e}),
    }
}

fn nivel_nome(n: &str) -> String {
    if n.is_empty() {
        "(vazio)".into()
    } else {
        n.into()
    }
}

/// Todas as operações sobre `<raiz>/.claude/modelos.json` (forma do `esperado.json`).
pub fn all(raiz: &Path) -> Res<Value> {
    let cfg = raiz.join(".claude").join("modelos.json");
    let data = load(&cfg)?;
    let mut nomes: Vec<String> = papeis(&data).keys().cloned().collect();
    nomes.push("inexistente".into());
    let por_nome = |f: &dyn Fn(&str) -> Value| -> Value {
        Value::Object(nomes.iter().map(|n| (n.clone(), f(n))).collect())
    };
    let por_nivel = |f: &dyn Fn(&str) -> Value| -> Value {
        Value::Object(
            NIVEIS_FIXTURE
                .iter()
                .map(|n| (nivel_nome(n), f(n)))
                .collect(),
        )
    };
    let mut out = Map::new();
    out.insert("v".into(), json!(VERSAO));
    out.insert("avisos_ids".into(), json!(notice_ids(&data)));
    out.insert(
        "papel".into(),
        por_nome(&|n| erro_json(papel(&data, n).cloned())),
    );
    out.insert(
        "cadeia".into(),
        por_nome(&|n| erro_json(cadeia(&data, n).map(Value::from))),
    );
    out.insert(
        "cli_args".into(),
        por_nome(&|n| erro_json(cli_args(&data, n).map(Value::from))),
    );
    out.insert(
        "michi".into(),
        por_nivel(&|n| match michi(&data, n) {
            Ok((v, a)) => json!([v, a]),
            Err(e) => json!({"erro": e}),
        }),
    );
    out.insert(
        "proximo_nivel".into(),
        por_nivel(&|n| json!(proximo_nivel(n, Some(&data)))),
    );
    out.insert(
        "proximo_nivel_sem_config".into(),
        por_nivel(&|n| json!(proximo_nivel(n, None))),
    );
    let res: Map<String, Value> = ["sonnet", "claude-x", "coisa"]
        .iter()
        .map(|m| {
            (m.to_string(), {
                let (a, b) = resolve(&data, m);
                json!([a, b])
            })
        })
        .collect();
    out.insert("resolve".into(), Value::Object(res));
    let sem_env = |_: &str| None;
    let ambiente = |k: &str| match k {
        "KF_PI_PROVIDER" => Some("p-env".to_string()),
        "KF_PI_MODEL" => Some("m-env".to_string()),
        _ => None,
    };
    out.insert(
        "contexto_efetivo".into(),
        erro_json(contexto_efetivo(&data).map(|c| json!(c))),
    );
    out.insert(
        "pi_cmd".into(),
        por_nome(&|n| erro_json(pi_cmd(&data, n, &sem_env).map(Value::from))),
    );
    out.insert(
        "pi_cmd_env".into(),
        erro_json(pi_cmd(&data, "inexistente", &ambiente).map(Value::from)),
    );
    let perfis: Vec<String> = data
        .get("endpoints")
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let mut ep = Map::new();
    for n in perfis.iter().map(String::as_str).chain(["inexistente", ""]) {
        for m in ["sonnet", "coisa"] {
            ep.insert(
                format!("{n}|{m}"),
                erro_json(endpoint_env(&data, Some(n), Some(m)).map(Value::Object)),
            );
        }
    }
    out.insert("endpoint_env".into(), Value::Object(ep));
    out.insert(
        "sync_check".into(),
        erro_json(sync(&cfg, true).map(Value::from)),
    );
    Ok(Value::Object(out))
}

fn opcao<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn resposta(valor: Value, avisos: Vec<String>) -> (String, String, i32) {
    (
        format!(
            "{}\n",
            json!({"v": VERSAO, "valor": valor, "avisos": avisos})
        ),
        String::new(),
        0,
    )
}

fn falha(msg: String) -> (String, String, i32) {
    (
        format!("{}\n", json!({"v": VERSAO, "erro": msg})),
        format!("{msg}\n"),
        2,
    )
}

/// `kf modelos <list|get|cadeia|michi|proximo|args|resolve|set|sync|all> --config <f> --json` -> (stdout, stderr, rc).
/// Modo CLI (saída idêntica ao `modelos.py`); sem stdin.
pub fn run(args: &[String]) -> (String, String, i32) {
    run_stdin(args, None)
}

/// Envelope JSON só com `--json` e stdin com JSON v1;
/// qualquer outro caso é o modo CLI, com saída idêntica ao `modelos.py`.
pub fn run_stdin(args: &[String], stdin: Option<&str>) -> (String, String, i32) {
    let envelope = args.iter().any(|a| a == "--json")
        && stdin
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get("v").and_then(Value::as_i64))
            == Some(1);
    if envelope {
        run_json(args)
    } else {
        run_cli(args)
    }
}

fn run_json(args: &[String]) -> (String, String, i32) {
    let Some(cmd) = args.first().filter(|a| !a.starts_with("--")) else {
        return (String::new(), "uso: kf modelos <list|get|cadeia|michi|proximo|args|resolve|set|sync|all> --config <f> --json\n".into(), 2);
    };
    // argumento posicional (papel/nível/modelo): o primeiro depois do comando que não é opção nem valor de opção
    let pos: Option<&str> = {
        let mut it = args[1..].iter();
        let mut r = None;
        while let Some(a) = it.next() {
            if a.starts_with("--") {
                if a != "--json" && a != "--check" {
                    it.next();
                }
            } else {
                r = Some(a.as_str());
                break;
            }
        }
        r
    };
    if cmd == "all" {
        let Some(raiz) = opcao(args, "--raiz") else {
            return (String::new(), "kf modelos all: falta --raiz\n".into(), 2);
        };
        return match all(Path::new(raiz)) {
            Ok(v) => (format!("{v}\n"), String::new(), 0),
            Err(e) => falha(e),
        };
    }
    let Some(cfg) = opcao(args, "--config") else {
        return (String::new(), "kf modelos: falta --config\n".into(), 2);
    };
    let cfg = Path::new(cfg);
    let (data, extra) = match load(cfg) {
        Ok(d) => {
            let a = notice_ids(&d);
            (d, a)
        }
        Err(e) => return falha(e),
    };
    let falta = || falha(format!("kf modelos {cmd}: falta o argumento"));
    let r: Res<(Value, Vec<String>)> = match cmd.as_str() {
        "list" => Ok((Value::Object(papeis(&data).clone()), vec![])),
        "get" => pos.map_or(Err(falta().1), |p| {
            papel(&data, p).map(|v| (v.clone(), vec![]))
        }),
        "cadeia" => pos.map_or(Err(falta().1), |p| {
            cadeia(&data, p).map(|v| (json!(v), vec![]))
        }),
        "args" => pos.map_or(Err(falta().1), |p| {
            cli_args(&data, p).map(|v| (json!(v), vec![]))
        }),
        "michi" => michi(&data, pos.unwrap_or("")).map(|(v, a)| (v, a.into_iter().collect())),
        "contexto" => contexto_efetivo(&data).map(|c| (json!(c), vec![])),
        "pi-cmd" => pi_cmd(&data, pos.unwrap_or("michi-exec"), &|k| {
            std::env::var(k).ok()
        })
        .map(|v| (json!(v), vec![])),
        "endpoint" => {
            endpoint_env(&data, pos, opcao(args, "--modelo")).map(|m| (Value::Object(m), vec![]))
        }
        "proximo" => Ok((json!(proximo_nivel(pos.unwrap_or(""), Some(&data))), vec![])),
        "resolve" => pos.map_or(Err(falta().1), |m| {
            let (v, a) = resolve(&data, m);
            Ok((json!(v), a.into_iter().collect()))
        }),
        "set" => match (pos, args.iter().filter(|a| !a.starts_with("--")).nth(2)) {
            (Some(p), Some(m)) => set(cfg, p, m, opcao(args, "--effort"))
                .map(|(l, av, s)| (json!({"linha": l, "sync": s}), av)),
            _ => Err(falta().1),
        },
        "sync" => {
            let check = args.iter().any(|a| a == "--check");
            sync(cfg, check).map(|d| (json!({"diff": d, "check": check}), vec![]))
        }
        outro => Err(format!("kf modelos: comando desconhecido: {outro}\n")),
    };
    match r {
        Ok((v, mut avisos)) => {
            let mut todos = extra;
            todos.append(&mut avisos);
            let rc = if cmd == "sync"
                && args.iter().any(|a| a == "--check")
                && v["diff"].as_array().is_some_and(|d| !d.is_empty())
            {
                1
            } else {
                0
            };
            let (o, e, _) = resposta(v, todos);
            (o, e, rc)
        }
        Err(e) => falha(e.trim_end().to_string()),
    }
}

/// `modelos.local_alias`: traduz um nome kaizen para o alias do servidor no perfil local ativo.
pub fn local_alias(data: &Value, nome: &str) -> String {
    let locais = data.get("locais").and_then(Value::as_object);
    let perfis = locais
        .and_then(|l| l.get("perfis"))
        .and_then(Value::as_object);
    let ativo = locais
        .and_then(|l| l.get("ativo"))
        .and_then(Value::as_str)
        .unwrap_or("");
    match perfis
        .and_then(|ps| ps.get(ativo))
        .and_then(Value::as_object)
    {
        Some(mapa) => mapa
            .get(nome)
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| nome.to_string()),
        None => nome.to_string(),
    }
}

fn free_state() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".local/state/omarchy/agents/usage/openrouter-free.json")
}

/// `modelos.uso_free`: fração (0-1) do limite diário free do OpenRouter; None sem registo.
pub(crate) fn uso_free(path: &Path) -> Option<f64> {
    let raw = std::fs::read(path).ok()?;
    let v: Value = serde_json::from_slice(&raw).ok()?;
    v.get("limits")?.get(0)?.get("percent")?.as_f64()
}

/// `modelos.resolve_model`: nome de modelo -> comando de lançamento (claude|pi) + aviso.
pub(crate) fn resolve_model(data: &Value, modelo: &str) -> Res<(Vec<String>, Option<String>)> {
    let mut modelos = data
        .get("modelos")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if !modelos.contains_key(modelo) && modelo.starts_with("basalt:") {
        let alias = modelo.split_once(':').map(|x| x.1).unwrap_or("");
        modelos.insert(
            modelo.to_string(),
            json!({"harness": "pi", "provider": "basalt", "model": alias}),
        );
    }
    let m = modelos.get(modelo).ok_or_else(|| {
        format!(
            "modelo desconhecido: {modelo} (conhecidos: {})",
            modelos.keys().cloned().collect::<Vec<_>>().join(", ")
        )
    })?;
    let harness = m.get("harness").and_then(Value::as_str);
    let model = m.get("model").and_then(Value::as_str).unwrap_or("");
    match harness {
        Some("claude") => {
            let effort = m.get("effort").and_then(Value::as_str).unwrap_or("low");
            Ok((
                vec![
                    "claude".into(),
                    "--model".into(),
                    model.into(),
                    "--effort".into(),
                    effort.into(),
                ],
                None,
            ))
        }
        Some("pi") => {
            let provider = m
                .get("provider")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("modelo '{modelo}': harness 'pi' requer 'provider'"))?;
            let mut aviso = None;
            let livre = m.get("free").map(|v| match v {
                Value::Bool(b) => *b,
                outro => verdadeiro(Some(outro)).is_some(),
            });
            if livre.unwrap_or(false) {
                aviso = Some("aviso: modelo free (OpenRouter)".to_string());
                if let Some(uso) = uso_free(&free_state()) {
                    if uso >= 0.95 {
                        aviso = Some(format!(
                            "aviso: quota free do OpenRouter a {:.0}% (limite diário perto)",
                            uso * 100.0
                        ));
                    }
                }
            }
            let alvo = if provider == "basalt" {
                local_alias(data, model)
            } else {
                model.to_string()
            };
            Ok((
                vec![
                    "pi".into(),
                    "--provider".into(),
                    provider.into(),
                    "--model".into(),
                    alvo,
                ],
                aviso,
            ))
        }
        outro => Err(format!(
            "modelo '{modelo}': harness desconhecido '{}' (esperado: claude|pi)",
            outro.unwrap_or("None")
        )),
    }
}

/// `modelos.local_servidor`: o bloco `locais` (servidor + perfis) ou erro.
pub(crate) fn local_servidor(data: &Value) -> Res<&Value> {
    let locais = data.get("locais");
    let ok = locais.and_then(Value::as_object).is_some_and(|l| {
        l.get("servidor")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
            && l.get("perfis").and_then(Value::as_object).is_some()
    });
    match (ok, locais) {
        (true, Some(l)) => Ok(l),
        _ => Err("modelos.json sem `locais` (servidor + perfis)".into()),
    }
}

/// `modelos.local_pi_provider`: provider `basalt` do pi para o perfil.
pub(crate) fn local_pi_provider(locais: &Value, perfil: &str, servidos: &[String]) -> Res<Value> {
    let mapa = locais
        .get("perfis")
        .and_then(Value::as_object)
        .and_then(|ps| ps.get(perfil))
        .ok_or_else(|| format!("perfil desconhecido: {perfil}"))?;
    let modelos: Vec<Value> = match mapa.as_object() {
        Some(m) if !m.is_empty() => m
            .iter()
            .map(|(kf, alias)| json!({"id": alias, "name": kf}))
            .collect(),
        _ => servidos.iter().map(|a| json!({"id": a})).collect(),
    };
    Ok(json!({
        "baseUrl": locais.get("servidor").cloned().unwrap_or(Value::Null),
        "api": "openai-completions",
        "apiKey": "local",
        "models": modelos,
    }))
}

/// `modelos.local_listar`: aliases que o servidor (OpenAI-compatível) serve; [] se não responde.
/// Só http (Basalt é LAN); https/erro -> [] como no Python.
pub(crate) fn local_list(url: &str) -> Vec<String> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
    use std::time::{Duration, Instant};
    let Some(rest) = url.strip_prefix("http://") else {
        return Vec::new();
    };
    // Python: `url.rstrip("/") + "/models"` — o caminho pedido é sempre o da URL + `/models`.
    let rest = rest.trim_end_matches('/');
    let (authority, caminho) = match rest.find('/') {
        Some(i) => (&rest[..i], format!("{}{}", &rest[i..], "/models")),
        None => (rest, "/models".to_string()),
    };
    let (host, porta) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().unwrap_or(80)),
        None => (authority, 80),
    };
    let host = host.trim_matches(|c| c == '[' || c == ']');
    // `urlopen` resolve DNS: tentar cada endereço devolvido por `to_socket_addrs` dentro do prazo.
    let addrs: Vec<SocketAddr> = match (host, porta).to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(_) => return Vec::new(),
    };
    if addrs.is_empty() {
        return Vec::new();
    }
    // Prazo total de 5 s como o `timeout=5.0` do Python: connect + leitura partilham o prazo.
    let prazo = Instant::now() + Duration::from_secs(5);
    let mut ligado: Option<TcpStream> = None;
    for addr in &addrs {
        let restante = prazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            break;
        }
        if let Ok(s) = TcpStream::connect_timeout(addr, restante) {
            ligado = Some(s);
            break;
        }
    }
    let Some(mut stream) = ligado else {
        return Vec::new();
    };
    let req = format!(
        "GET {caminho} HTTP/1.1\r\nHost: {authority}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return Vec::new();
    }
    let mut resp = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let restante = prazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            return Vec::new();
        }
        let _ = stream.set_read_timeout(Some(restante));
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => resp.extend_from_slice(&buf[..n]),
            Err(_) => return Vec::new(),
        }
    }
    let Ok(texto) = String::from_utf8(resp) else {
        return Vec::new();
    };
    let Some((cab, corpo)) = texto.split_once("\r\n\r\n") else {
        return Vec::new();
    };
    // `urlopen` levanta HTTPError em estado != 200 -> [] como o Python.
    if cab.lines().next().and_then(|l| l.split_whitespace().nth(1)) != Some("200") {
        return Vec::new();
    }
    let chunked = cab.lines().skip(1).any(|l| {
        l.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.trim().eq_ignore_ascii_case("chunked")
        })
    });
    let corpo = if chunked {
        deschunkar(corpo)
    } else {
        corpo.to_string()
    };
    let Ok(v) = serde_json::from_str::<Value>(&corpo) else {
        return Vec::new();
    };
    v.get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn deschunkar(corpo: &str) -> String {
    let mut out = String::new();
    let mut resto = corpo;
    loop {
        let Some(fim) = resto.find("\r\n") else {
            return out;
        };
        let tam = resto[..fim].split(';').next().unwrap_or("").trim();
        let Ok(tam) = usize::from_str_radix(tam, 16) else {
            return out;
        };
        if tam == 0 {
            return out;
        }
        let ini = fim + 2;
        if resto.len() < ini + tam {
            return out;
        }
        out.push_str(&resto[ini..ini + tam]);
        resto = &resto[ini + tam..];
        if resto.starts_with("\r\n") {
            resto = &resto[2..];
        }
    }
}

/// `json.dumps` do Python por defeito (ensure_ascii=True, separadores `, ` e `: `).
fn dumps_py(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_str(s),
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(dumps_py).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", py_str(k), dumps_py(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn py_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) > 0x7e => {
                let n = c as u32;
                if n > 0xffff {
                    let n = n - 0x10000;
                    out.push_str(&format!(
                        "\\u{:04x}\\u{:04x}",
                        0xd800 + (n >> 10),
                        0xdc00 + (n & 0x3ff)
                    ));
                } else {
                    out.push_str(&format!("\\u{:04x}", n));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn posicao(rest: &[String], saltar: usize) -> Option<&str> {
    rest.iter()
        .skip(saltar)
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
}

fn opcao_valor<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn cli_list(data: &Value) -> Res<(String, String, i32)> {
    let mut out = String::new();
    if let Some(papeis) = data.get("papeis").and_then(Value::as_object) {
        for (nome, p) in papeis {
            let model = p.get("model").and_then(Value::as_str).unwrap_or("");
            let effort = p.get("effort").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("{nome:<12} {model:<22} {effort}\n"));
        }
    }
    Ok((out, String::new(), 0))
}

fn cli_get(data: &Value, rest: &[String]) -> Res<(String, String, i32)> {
    let nome = posicao(rest, 0).ok_or("falta o argumento: papel".to_string())?;
    let p = papel(data, nome)?;
    if rest.iter().any(|a| a == "--cadeia") {
        return Ok((
            format!("{}\n", cadeia(data, nome)?.join("\n")),
            String::new(),
            0,
        ));
    }
    if rest.iter().any(|a| a == "--json") {
        return Ok((format!("{}\n", dumps_py(p)), String::new(), 0));
    }
    Ok((
        format!("{}\n", p.get("model").and_then(Value::as_str).unwrap_or("")),
        String::new(),
        0,
    ))
}

fn cli_michi(data: &Value, rest: &[String]) -> Res<(String, String, i32)> {
    let nivel = posicao(rest, 0).unwrap_or("");
    let (r, aviso) = michi(data, nivel)?;
    let mut err = String::new();
    if let Some(a) = aviso {
        err.push_str(&format!("{a}\n"));
    }
    let out = if rest.iter().any(|a| a == "--json") {
        format!("{}\n", dumps_py(&r))
    } else {
        format!("{}\n", r.get("model").and_then(Value::as_str).unwrap_or(""))
    };
    Ok((out, err, 0))
}

fn cli_args_cmd(data: &Value, rest: &[String]) -> Res<(String, String, i32)> {
    let papel = posicao(rest, 0).ok_or("falta o argumento: papel".to_string())?;
    Ok((
        format!("{}\n", cli_args(data, papel)?.join(" ")),
        String::new(),
        0,
    ))
}

fn cli_resolve_model(data: &Value, rest: &[String]) -> Res<(String, String, i32)> {
    let modelo = posicao(rest, 0).ok_or("falta o argumento: modelo".to_string())?;
    let (cmd, aviso) = resolve_model(data, modelo)?;
    let mut err = String::new();
    if let Some(a) = aviso {
        err.push_str(&format!("{a}\n"));
    }
    let out = if rest.iter().any(|a| a == "--json") {
        format!(
            "{}\n",
            dumps_py(&Value::Array(cmd.into_iter().map(Value::from).collect()))
        )
    } else {
        format!("{}\n", cmd.join(" "))
    };
    Ok((out, err, 0))
}

fn cli_resolve(data: &Value, rest: &[String]) -> Res<(String, String, i32)> {
    let papel = posicao(rest, 0).ok_or("falta o argumento: papel".to_string())?;
    let harness = opcao_valor(rest, "--harness");
    let (cmd, aviso) = resolve_papel(Some(data), papel, harness)?;
    let mut err = String::new();
    if let Some(a) = aviso {
        err.push_str(&format!("{a}\n"));
    }
    Ok((format!("{cmd}\n"), err, 0))
}

fn cli_set(_data: &Value, cfg: &Path, rest: &[String]) -> Res<(String, String, i32)> {
    let effort = opcao_valor(rest, "--effort");
    let sem_effort: Vec<String> = rest
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            let anterior = *i > 0 && rest[*i - 1] == "--effort";
            !(a.as_str() == "--effort" || anterior)
        })
        .map(|(_, a)| a.clone())
        .collect();
    let papel = posicao(&sem_effort, 0).ok_or("falta o argumento: papel".to_string())?;
    let modelo = posicao(&sem_effort, 1).ok_or("falta o argumento: modelo".to_string())?;
    let (linha, avisos, diffs) = set(cfg, papel, modelo, effort)?;
    let mut err = String::new();
    for a in avisos {
        err.push_str(&format!("{a}\n"));
    }
    let mut out = format!("{linha}\n");
    for rel in diffs {
        out.push_str(&format!("sync: {rel}\n"));
    }
    Ok((out, err, 0))
}

fn cli_sync(cfg: &Path, rest: &[String]) -> Res<(String, String, i32)> {
    let check = rest.iter().any(|a| a == "--check");
    let diff = sync(cfg, check)?;
    let mut out = String::new();
    for rel in &diff {
        out.push_str(&format!(
            "{}: {rel}\n",
            if check { "difere" } else { "sync" }
        ));
    }
    if check && !diff.is_empty() {
        return Ok((
            out,
            "frontmatter diverge de modelos.json: correr `kf modelos sync`\n".into(),
            1,
        ));
    }
    Ok((out, String::new(), 0))
}

fn cli_local(data: &Value, cfg: &Path, rest: &[String]) -> Res<(String, String, i32)> {
    let locais = local_servidor(data)?;
    let local = LocalSetup {
        locais,
        perfis: locais
            .get("perfis")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default(),
        servidor: locais.get("servidor").and_then(Value::as_str).unwrap_or(""),
    };
    let servidos = local_list(local.servidor);
    match posicao(rest, 0).unwrap_or("") {
        "status" => Ok(local_status(&local, &servidos)),
        "use" => local_use(data, cfg, &local, &servidos, posicao(rest, 1).unwrap_or("")),
        acao => Err(format!("acao inválida: '{acao}' (esperado: status|use)")),
    }
}

struct LocalSetup<'a> {
    locais: &'a Value,
    perfis: serde_json::Map<String, Value>,
    servidor: &'a str,
}

fn local_status(local: &LocalSetup, servidos: &[String]) -> (String, String, i32) {
    let servidor = local.servidor;
    let mut out = if servidos.is_empty() {
        format!("servidor {servidor}: SEM resposta\n")
    } else {
        format!(
            "servidor {servidor}: a responder, {} modelos\n",
            servidos.len()
        )
    };
    let ativo = local.locais.get("ativo").and_then(Value::as_str);
    for (nome, mapa) in &local.perfis {
        let marca = if Some(nome.as_str()) == ativo {
            "*"
        } else {
            " "
        };
        let conteudo = match mapa.as_object() {
            Some(m) if !m.is_empty() => m
                .iter()
                .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join(", "),
            _ => "todos os do servidor".to_string(),
        };
        out.push_str(&format!("{marca} {nome}: {conteudo}\n"));
    }
    let err = missing_aliases(&local.perfis, servidos)
        .iter()
        .map(|a| format!("aviso: alias '{a}' do perfil não existe no servidor\n"))
        .collect();
    (out, err, 0)
}

fn missing_aliases(perfis: &serde_json::Map<String, Value>, servidos: &[String]) -> Vec<String> {
    if servidos.is_empty() {
        return Vec::new();
    }
    let falta: BTreeSet<String> = perfis
        .values()
        .filter_map(Value::as_object)
        .flat_map(|m| m.values())
        .filter_map(Value::as_str)
        .filter(|a| !servidos.iter().any(|s| s == a))
        .map(str::to_string)
        .collect();
    falta.into_iter().collect()
}

fn is_empty_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(b) => !*b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
    }
}

fn local_use(
    data: &Value,
    cfg: &Path,
    local: &LocalSetup,
    servidos: &[String],
    perfil: &str,
) -> Res<(String, String, i32)> {
    let Some(mapa) = local.perfis.get(perfil) else {
        return Err(format!(
            "perfil desconhecido: {perfil} (há: {})",
            local.perfis.keys().cloned().collect::<Vec<_>>().join(", ")
        ));
    };
    if servidos.is_empty() && is_empty_value(mapa) {
        return Err(
            "perfil sem mapa e servidor sem resposta: não há lista de modelos para o pi".into(),
        );
    }
    let mut data2 = data.clone();
    data2["locais"]["ativo"] = json!(perfil);
    save(cfg, &data2)?;
    let pi_models = pi_models_path();
    let provider = local_pi_provider(local.locais, perfil, servidos)?;
    let n = write_pi_provider(&pi_models, provider)?;
    Ok((
        format!(
            "perfil local: {perfil} ({n} modelos no pi, {})\n",
            pi_models.display()
        ),
        String::new(),
        0,
    ))
}

fn pi_models_path() -> PathBuf {
    match std::env::var("PI_MODELS") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join(".pi")
                .join("agent")
                .join("models.json")
        }
    }
}

fn write_pi_provider(pi_models: &Path, provider: Value) -> Res<usize> {
    let mut pim: Value = std::fs::read(pi_models)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_else(|| json!({}));
    pim["providers"]["basalt"] = provider;
    if let Some(p) = pi_models.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let n = pim["providers"]["basalt"]["models"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    std::fs::write(
        pi_models,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&pim).unwrap_or_default()
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok(n)
}

/// Modo CLI: saída idêntica ao `python modelos.py` (mesmos args, rc, stdout, stderr).
fn run_cli(args: &[String]) -> (String, String, i32) {
    let mut argv: Vec<String> = Vec::new();
    let mut cfg: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--config" {
            cfg = it.next().map(PathBuf::from);
        } else {
            argv.push(a.clone());
        }
    }
    let Some(cmd) = argv.first() else {
        return (
            String::new(),
            "uso: kf modelos [--config F] <list|get|michi|args|resolve-model|set|sync|local>\n"
                .into(),
            2,
        );
    };
    let cfg = cfg.unwrap_or_else(|| {
        std::env::current_dir()
            .unwrap_or_default()
            .join(".claude")
            .join("modelos.json")
    });
    let data = match load(&cfg) {
        Ok(d) => d,
        Err(e) => {
            if cmd == "resolve" {
                return (
                    "sessao\n".into(),
                    format!("aviso: {e}; a usar o modelo da sessao\n"),
                    0,
                );
            }
            return (String::new(), format!("{e}\n"), 2);
        }
    };
    let mut avisos_err = String::new();
    for a in notice_ids(&data) {
        avisos_err.push_str(&format!("{a}\n"));
    }
    let rest = &argv[1..];
    let r: Res<(String, String, i32)> = match cmd.as_str() {
        "list" => cli_list(&data),
        "get" => cli_get(&data, rest),
        "michi" => cli_michi(&data, rest),
        "args" => cli_args_cmd(&data, rest),
        "resolve-model" => cli_resolve_model(&data, rest),
        "resolve" => cli_resolve(&data, rest),
        "set" => cli_set(&data, &cfg, rest),
        "sync" => cli_sync(&cfg, rest),
        "local" => cli_local(&data, &cfg, rest),
        outro => Err(format!("comando desconhecido: {outro}")),
    };
    match r {
        Ok((out, err, rc)) => (out, format!("{avisos_err}{err}"), rc),
        Err(e) => (String::new(), format!("{avisos_err}{e}\n"), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../core/scripts/fixtures/bibliotecas/modelos") // auditar: ok fixtures partilhadas vivem em core/scripts, fora do crate
    }

    fn copiar(origem: &Path, destino: &Path) {
        std::fs::create_dir_all(destino).unwrap();
        for e in std::fs::read_dir(origem).unwrap() {
            let e = e.unwrap();
            let d = destino.join(e.file_name());
            if e.path().is_dir() {
                copiar(&e.path(), &d)
            } else {
                std::fs::copy(e.path(), d).unwrap();
            }
        }
    }

    fn tmp(nome: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-modelos-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn all_igual_ao_esperado() {
        let mut vistas = 0;
        for e in std::fs::read_dir(fixtures()).unwrap() {
            let dir = e.unwrap().path();
            let esperado: Value =
                serde_json::from_slice(&std::fs::read(dir.join("esperado.json")).unwrap()).unwrap();
            assert_eq!(all(&dir).unwrap(), esperado, "caso {}", dir.display());
            vistas += 1;
        }
        assert_eq!(vistas, 4);
    }

    #[test]
    fn local_listar_pedir_caminho_models() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&req);
                let corpo = if req.starts_with("GET /models ") {
                    r#"{"data":[{"id":"a"},{"id":"b"}]}"#
                } else {
                    r#"{"erro":"aqui so responde em /models"}"#
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}", corpo.len());
            }
        });
        assert_eq!(
            local_list(&format!("http://{addr}")),
            vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(
            local_list(&format!("http://{addr}/")),
            vec!["a".to_string(), "b".to_string()]
        );
        // hostname (não IP literal) como o `urlopen` do Python resolve via DNS.
        assert_eq!(
            local_list(&format!("http://localhost:{}", addr.port())),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn local_listar_sem_resposta_devolve_vazio_com_timeout() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(30)));
                let mut buf = [0u8; 1024];
                let _ = std::io::Read::read(&mut s, &mut buf);
                std::thread::sleep(std::time::Duration::from_secs(20));
            }
        });
        let t0 = std::time::Instant::now();
        assert!(local_list(&format!("http://{addr}")).is_empty());
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(12),
            "sem timeout de 5 s como o Python"
        );
    }

    fn responder_http(s: &mut std::net::TcpStream, estado: &str, extra: &str, corpo: &str) {
        use std::io::Write;
        let _ = write!(
            s,
            "HTTP/1.1 {estado}\r\nContent-Type: application/json\r\n{extra}Connection: close\r\n\r\n{corpo}"
        );
    }

    #[test]
    fn local_listar_estado_erro_devolve_vazio() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 1024];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 || String::from_utf8_lossy(&buf[..n]).contains("\r\n\r\n") {
                        break;
                    }
                }
                responder_http(
                    &mut s,
                    "500 Internal Server Error",
                    "",
                    r#"{"data":[{"id":"x"}]}"#,
                );
            }
        });
        assert!(
            local_list(&format!("http://{addr}")).is_empty(),
            "estado != 200 -> [] como o urlopen do Python"
        );
    }

    #[test]
    fn local_listar_chunked_devolve_ids() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 1024];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 || String::from_utf8_lossy(&buf[..n]).contains("\r\n\r\n") {
                        break;
                    }
                }
                responder_http(
                    &mut s,
                    "200 OK",
                    "Transfer-Encoding: chunked\r\n",
                    "14\r\n{\"data\":[{\"id\":\"a\"},\r\nc\r\n{\"id\":\"b\"}]}\r\n0\r\n\r\n",
                );
            }
        });
        assert_eq!(
            local_list(&format!("http://{addr}")),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn local_list_slow_server_ends_within_total_deadline() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 1024];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 || String::from_utf8_lossy(&buf[..n]).contains("\r\n\r\n") {
                        break;
                    }
                }
                use std::io::Write;
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
                for b in b"0123456789abcdef" {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let _ = s.write_all(&[*b]);
                }
            }
        });
        let t0 = std::time::Instant::now();
        assert!(local_list(&format!("http://{addr}")).is_empty());
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(8),
            "prazo total 5 s mesmo com 1 byte a cada 2 s"
        );
    }

    #[test]
    fn load_errors() {
        let d = tmp("load");
        std::fs::create_dir_all(&d).unwrap();
        assert!(load(&d.join("x.json"))
            .unwrap_err()
            .starts_with("config não encontrada"));
        std::fs::write(d.join("a.json"), "{").unwrap();
        assert!(load(&d.join("a.json"))
            .unwrap_err()
            .starts_with("config inválida"));
        std::fs::write(d.join("b.json"), "{}").unwrap();
        assert!(load(&d.join("b.json"))
            .unwrap_err()
            .starts_with("config sem 'papeis'"));
    }

    #[test]
    fn chain_without_duplicates_and_invalid_role() {
        let d = json!({"papeis": {"a": {"model": "m", "fallback": ["x", "m", "x"]}, "b": {}}});
        assert_eq!(cadeia(&d, "a").unwrap(), ["m", "x"]);
        assert_eq!(
            papel(&d, "b").unwrap_err(),
            "papel desconhecido: b (há: a, b)"
        );
    }

    #[test]
    fn notices_without_lists_does_not_warn() {
        assert!(notice_ids(&json!({"papeis": {"a": {"model": "z"}}})).is_empty());
    }

    #[test]
    fn proximo_nivel_defeitos() {
        assert_eq!(proximo_nivel("", None).as_deref(), Some("complexo"));
        assert_eq!(proximo_nivel("critico", None), None);
        assert_eq!(proximo_nivel("x", None), None);
        let d = json!({"michi_modelo": {"b": "p", "a": "q"}});
        assert_eq!(proximo_nivel("b", Some(&d)).as_deref(), Some("a"));
    }

    #[test]
    fn render_acrescenta_e_preserva_eol() {
        let p = json!({"model": "m", "effort": "high"});
        assert_eq!(
            render(b"---\nname: x\n---\ncorpo\n", &p).unwrap(),
            b"---\nname: x\nmodel: m\neffort: high\n---\ncorpo\n"
        );
        assert_eq!(
            render(b"---\r\nmodel: a\r\n---\r\nc", &p).unwrap(),
            b"---\r\nmodel: m\r\neffort: high\r\n---\r\nc"
        );
        assert_eq!(render(b"sem", &p).unwrap_err(), "ficheiro sem frontmatter");
        assert_eq!(
            render(b"---\nx: 1\n", &p).unwrap_err(),
            "frontmatter sem fecho"
        );
    }

    #[test]
    fn sync_idempotente_e_set_preserva_eol() {
        let raiz = tmp("sync");
        copiar(&fixtures().join("com-avisos"), &raiz);
        let cfg = raiz.join(".claude/modelos.json");
        assert_eq!(sync(&cfg, true).unwrap(), ["agents/rev.md"]);
        assert_eq!(sync(&cfg, false).unwrap(), ["agents/rev.md"]);
        assert_eq!(
            std::fs::read(raiz.join("agents/rev.md"))
                .unwrap()
                .windows(2)
                .filter(|w| *w == b"\r\n")
                .count(),
            5
        );
        assert!(sync(&cfg, false).unwrap().is_empty());
        let (linha, avisos, s) = set(&cfg, "revisor", "sonnet", Some("max")).unwrap();
        assert_eq!(linha, "revisor: claude-sonnet-5-5 / max");
        assert!(avisos.is_empty());
        assert_eq!(s, ["agents/rev.md"]);
        assert!(set(&cfg, "revisor", "sonnet", Some("zzz"))
            .unwrap_err()
            .starts_with("effort inválido"));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[cfg(unix)]
    #[test]
    fn sync_through_symlinked_config_reaches_core_layout() {
        let root = tmp("sync-core");
        let core = root.join("core");
        let vault = root.join("vault/.claude");
        std::fs::create_dir_all(core.join(".claude")).unwrap();
        std::fs::create_dir_all(core.join("commands")).unwrap();
        std::fs::create_dir_all(&vault).unwrap();
        let target = core.join("commands/sp.md");
        std::fs::write(&target, "---\nmodel: old\neffort: medium\n---\nbody\n").unwrap();
        std::fs::write(
            core.join(".claude/modelos.json"),
            r#"{"papeis":{"a":{"model":"m","effort":"low"}},"alvos":{"a":[".claude/commands/sp.md"]}}"#,
        )
        .unwrap();
        let cfg = vault.join("modelos.json");
        std::os::unix::fs::symlink(core.join(".claude/modelos.json"), &cfg).unwrap();
        assert_eq!(sync(&cfg, true).unwrap(), [".claude/commands/sp.md"]);
        sync(&cfg, false).unwrap();
        assert!(sync(&cfg, true).unwrap().is_empty());
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "---\nmodel: m\neffort: low\n---\nbody\n"
        );
        std::fs::remove_file(&target).unwrap();
        assert!(sync(&cfg, true)
            .unwrap_err()
            .starts_with("alvo não encontrado"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sync_writes_the_session_alias_and_local_limits_win() {
        let root = tmp("sync-alias");
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        std::fs::write(root.join(".claude/a.md"), "---\nmodel: old\n---\n").unwrap();
        let cfg = root.join(".claude/modelos.json");
        std::fs::write(
            &cfg,
            r#"{"papeis":{"a":{"model":"claude-opus-5-6"}},"alvos":{"a":[".claude/a.md"]},
                "aliases":{"mine":"claude-opus-5-6","opus":"claude-opus-5-6"},
                "local_limits":{"context":262144},"pi":{"contexto_efetivo":1}}"#,
        )
        .unwrap();
        sync(&cfg, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join(".claude/a.md")).unwrap(),
            "---\nmodel: opus\n---\n"
        );
        let data = load(&cfg).unwrap();
        assert_eq!(session_alias(&data, "other"), "other");
        assert_eq!(contexto_efetivo(&data).unwrap(), Some(262144));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn run_michi_e_erro() {
        let cfg = fixtures().join("com-avisos/.claude/modelos.json");
        let c = cfg.to_str().unwrap().to_string();
        let (o, _, rc) = run_stdin(
            &[
                "michi".into(),
                "simples".into(),
                "--config".into(),
                c.clone(),
                "--json".into(),
            ],
            Some(r#"{"v": 1}"#),
        );
        assert_eq!(rc, 0);
        assert_eq!(
            serde_json::from_str::<Value>(&o).unwrap()["valor"]["model"],
            "claude-haiku-5-5"
        );
        let (o, _, rc) = run_stdin(
            &[
                "get".into(),
                "nada".into(),
                "--config".into(),
                c,
                "--json".into(),
            ],
            Some(r#"{"v": 1}"#),
        );
        assert_eq!(rc, 2);
        assert!(serde_json::from_str::<Value>(&o).unwrap()["erro"]
            .as_str()
            .unwrap()
            .starts_with("papel desconhecido: nada"));
    }

    fn cfg_neutro() -> Value {
        json!({
          "papeis": {
            "michi-exec": {"model": "m1", "effort": "low", "fallback": ["m2"]},
            "revisor": {"model": "r1"}
          },
          "modelos": {
            "m2": {"harness": "claude", "model": "claude-x-5-5", "effort": "low"},
            "r1": {"harness": "pi", "provider": "basalt", "model": "kf-medio"}
          },
          "locais": {"ativo": "k", "perfis": {"k": {"kf-medio": "alias-medio"}}}
        })
    }

    #[test]
    fn resolve_papel_cadeia_e_harness() {
        let d = cfg_neutro();
        let (cmd, av) = resolve_papel(Some(&d), "michi-exec", Some("claude")).unwrap();
        assert_eq!(cmd, "claude --model claude-x-5-5 --effort low");
        assert!(av.is_none());
        let (cmd, _) = resolve_papel(Some(&d), "michi-exec", None).unwrap();
        assert_eq!(cmd, "claude --model claude-x-5-5 --effort low");
    }

    #[test]
    fn resolve_papel_pi_com_alias_local() {
        let d = cfg_neutro();
        let (cmd, av) = resolve_papel(Some(&d), "revisor", Some("pi")).unwrap();
        assert_eq!(cmd, "pi --provider basalt --model alias-medio");
        assert!(av.is_none());
    }

    #[test]
    fn resolve_papel_sem_mapa_devolve_sessao() {
        let d = cfg_neutro();
        let (cmd, av) = resolve_papel(Some(&d), "michi-exec", Some("pi")).unwrap();
        assert_eq!(cmd, "sessao");
        assert!(av.unwrap().contains("harness 'pi'"));
        let (cmd, av) = resolve_papel(None, "michi-exec", None).unwrap();
        assert_eq!(cmd, "sessao");
        assert!(av.is_some());
        let (cmd, av) = resolve_papel(Some(&d), "desconhecido", None).unwrap();
        assert_eq!(cmd, "sessao");
        assert!(av.unwrap().contains("desconhecido"));
    }

    #[test]
    fn resolve_cli_sem_config_devolve_sessao_rc0() {
        let d = tmp("resolve-cli");
        std::fs::create_dir_all(&d).unwrap();
        let cfg = d.join("vazio.json");
        let (out, err, rc) = run(&[
            "resolve".into(),
            "michi-exec".into(),
            "--config".into(),
            cfg.display().to_string(),
        ]);
        assert_eq!(rc, 0);
        assert_eq!(out.trim(), "sessao");
        assert!(err.contains("aviso"));
    }

    #[test]
    fn resolve_cli_com_config_imprime_comando() {
        let d = tmp("resolve-cli-ok");
        std::fs::create_dir_all(&d).unwrap();
        let cfg = d.join("c.json");
        std::fs::write(&cfg, cfg_neutro().to_string()).unwrap();
        let (out, err, rc) = run(&[
            "resolve".into(),
            "revisor".into(),
            "--harness".into(),
            "pi".into(),
            "--config".into(),
            cfg.display().to_string(),
        ]);
        assert_eq!(rc, 0);
        assert_eq!(out.trim(), "pi --provider basalt --model alias-medio");
        assert!(err.is_empty());
    }

    /// Fim do token de comentário/string que começa em `i` (bytes); `None` se não começa token.
    fn token_em(b: &[u8], i: usize) -> Option<usize> {
        let n = b.len();
        if i + 1 < n && b[i] == b'/' && b[i + 1] == b'/' {
            let mut j = i;
            while j < n && b[j] != b'\n' {
                j += 1;
            }
            return Some(j);
        }
        if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
            let mut j = i + 2;
            while j + 1 < n && !(b[j] == b'*' && b[j + 1] == b'/') {
                j += 1;
            }
            return Some((j + 2).min(n));
        }
        if b[i] == b'r' && i + 1 < n && (b[i + 1] == b'"' || b[i + 1] == b'#') {
            let mut h = i + 1;
            while h < n && b[h] == b'#' {
                h += 1;
            }
            let hashes = h - i - 1;
            let mut j = h + 1;
            while j < n {
                if b[j] == b'"' {
                    let mut k = j + 1;
                    let mut c = 0;
                    while k < n && b[k] == b'#' {
                        c += 1;
                        k += 1;
                    }
                    if c == hashes {
                        return Some(k);
                    }
                }
                j += 1;
            }
            return Some(n);
        }
        if b[i] == b'"' {
            let mut j = i + 1;
            while j < n {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'"' {
                    return Some(j + 1);
                }
                j += 1;
            }
            return Some(n);
        }
        if b[i] == b'\'' {
            if i + 2 < n && b[i + 1] == b'\\' && b[i + 2] == b'\'' {
                return Some(i + 3);
            }
            if i + 2 < n && b[i + 2] == b'\'' {
                return Some(i + 3);
            }
            if i + 1 < n && b[i + 1] == b'\'' {
                return Some(i + 2);
            }
            return None;
        }
        None
    }

    /// O código sem os blocos `#[cfg(test)]` (strings e comentários preservados).
    fn sem_blocos_de_teste(src: &str) -> String {
        let b = src.as_bytes();
        let n = b.len();
        let mut out = String::with_capacity(n);
        let mut i = 0;
        while i < n {
            if src[i..].starts_with("#[cfg(test)]") {
                let mut j = i + 11;
                while j < n && b[j] != b'{' {
                    j = token_em(b, j).unwrap_or(j + 1);
                }
                if j >= n {
                    break;
                }
                let mut depth = 0usize;
                let mut k = j;
                while k < n {
                    let c = b[k];
                    if c == b'{' {
                        depth += 1;
                        k += 1;
                        continue;
                    }
                    if c == b'}' {
                        depth -= 1;
                        k += 1;
                        if depth == 0 {
                            break;
                        }
                        continue;
                    }
                    k = token_em(b, k).unwrap_or(k + 1);
                }
                i = k;
                continue;
            }
            match token_em(b, i) {
                Some(fim) => {
                    out.push_str(&src[i..fim]);
                    i = fim;
                }
                None => {
                    let c = src[i..].chars().next().unwrap();
                    out.push(c);
                    i += c.len_utf8();
                }
            }
        }
        out
    }

    /// Tokens `claude-<nome>-<n>` (ao menos um hífen e a terminar em dígito) com o número da linha.
    fn ids_claude_em(code: &str) -> Vec<(usize, String)> {
        let b = code.as_bytes();
        let n = b.len();
        let mut out = vec![];
        let mut i = 0;
        while i + 7 <= n {
            if !code.is_char_boundary(i) {
                i += 1;
                continue;
            }
            if &b[i..i + 7] != b"claude-" {
                i += 1;
                continue;
            }
            let mut j = i + 7;
            while j < n && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == b'-') {
                j += 1;
            }
            let corpo = &code[i + 7..j];
            if !corpo.is_empty()
                && corpo.contains('-')
                && corpo.chars().last().is_some_and(|c| c.is_ascii_digit())
            {
                let linha = 1 + code[..i].matches('\n').count();
                out.push((linha, code[i..j].to_string()));
            }
            i = j.max(i + 1);
        }
        out
    }

    /// Ids concretos (chaves do mapa `modelos` e `model`/`fallback` dos papéis) das fixtures.
    fn ids_dos_fixtures() -> Vec<String> {
        let mut ids = vec![];
        for e in std::fs::read_dir(fixtures()).unwrap() {
            let p = e.unwrap().path().join(".claude").join("modelos.json");
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(d) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            if let Some(ps) = d.get("papeis").and_then(Value::as_object) {
                for v in ps.values() {
                    if let Some(m) = v.get("model").and_then(Value::as_str) {
                        ids.push(m.to_string());
                    }
                    if let Some(fb) = v.get("fallback").and_then(Value::as_array) {
                        ids.extend(fb.iter().filter_map(Value::as_str).map(str::to_string));
                    }
                }
            }
            if let Some(mm) = d.get("modelos").and_then(Value::as_object) {
                for (k, v) in mm {
                    ids.push(k.clone());
                    if let Some(m) = v.get("model").and_then(Value::as_str) {
                        ids.push(m.to_string());
                    }
                }
            }
        }
        ids.sort();
        ids.dedup();
        ids
    }

    #[test]
    fn ids_de_modelo_vivem_som_em_testes_e_config() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let proibidos = ids_dos_fixtures();
        let mut violacoes: Vec<String> = vec![];
        let mut crates: Vec<PathBuf> = std::fs::read_dir(&raiz)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("src").is_dir())
            .collect();
        crates.sort();
        fn recolher(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.is_dir() {
                    recolher(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        for c in crates {
            let mut ficheiros: Vec<PathBuf> = vec![];
            recolher(&c.join("src"), &mut ficheiros);
            ficheiros.sort();
            for f in ficheiros {
                let Ok(raw) = std::fs::read_to_string(&f) else {
                    continue;
                };
                let code = sem_blocos_de_teste(&raw);
                for (linha, id) in ids_claude_em(&code) {
                    violacoes.push(format!("{}:{}: {id}", f.display(), linha));
                }
                for p in proibidos.iter().filter(|p| !p.starts_with("claude-")) {
                    for (linha, _) in code.match_indices(p.as_str()) {
                        let linha = 1 + code[..linha].matches('\n').count();
                        violacoes.push(format!("{}:{}: {p}", f.display(), linha));
                    }
                }
            }
        }
        assert!(
            violacoes.is_empty(),
            "ids de modelo fora de testes/config:\n{}",
            violacoes.join("\n")
        );
    }
}
