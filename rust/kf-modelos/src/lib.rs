//! Modelo/effort por papel (porte de `core/scripts/modelos.py`): leitura, cadeia, níveis do michi,
//! `render`/`set`/`sync` com EOL preservado. Contrato JSON v1 em `core/scripts/fixtures/bibliotecas/SCHEMA.md`.

use serde_json::{json, Map, Value};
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
    data["papeis"].as_object().expect("load garante papeis")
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
    let mut out = vec![p["model"].as_str().unwrap().to_string()];
    for m in lista(p.get("fallback")) {
        if !out.iter().any(|x| x == m) {
            out.push(m.to_string());
        }
    }
    Ok(out)
}

/// Avisos por modelo fora de `aliases` e de `conhecidos`; sem nenhuma das listas não avisa.
pub fn avisos_ids(data: &Value) -> Vec<String> {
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
pub fn proximo_nivel(nivel: &str, data: Option<&Value>) -> Option<String> {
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
        p["model"].as_str().unwrap().to_string(),
    ];
    if let Some(e) = str_de(p.get("effort")) {
        out.extend(["--effort".to_string(), e.to_string()]);
    }
    Ok(out)
}

/// Alias -> ID; ID desconhecido devolve-se igual, com aviso se não parecer um ID.
/// Limite de contexto real do pi (`pi.contexto_efetivo`); `None` se ausente.
pub fn contexto_efetivo(data: &Value) -> Res<Option<i64>> {
    let Some(v) = data
        .get("pi")
        .and_then(Value::as_object)
        .and_then(|pi| pi.get("contexto_efetivo"))
    else {
        return Ok(None);
    };
    match v.as_i64() {
        Some(n) if n > 0 && !v.is_boolean() => Ok(Some(n)),
        _ => Err(format!(
            "pi.contexto_efetivo tem de ser um inteiro > 0 (tokens), não {}",
            py_repr(v)
        )),
    }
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
        (Some(p), Some(m)) => Ok(vec!["pi".into(), "--provider".into(), p, "--model".into(), m]),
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
            let f = root.join(rel);
            let raw = std::fs::read(&f).map_err(|_| format!("alvo não encontrado: {rel}"))?;
            let novo = render(&raw, p).map_err(|e| format!("{rel}: {e}"))?;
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
    let p = data["papeis"][nome].as_object_mut().unwrap();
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
    out.insert("avisos_ids".into(), json!(avisos_ids(&data)));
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
pub fn run(args: &[String]) -> (String, String, i32) {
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
            let a = avisos_ids(&d);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../core/scripts/fixtures/bibliotecas/modelos")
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
        let d = std::env::temp_dir().join(format!("kf-modelos-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn all_igual_ao_esperado_do_python() {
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
    fn load_erros() {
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
    fn cadeia_sem_repetidos_e_papel_invalido() {
        let d = json!({"papeis": {"a": {"model": "m", "fallback": ["x", "m", "x"]}, "b": {}}});
        assert_eq!(cadeia(&d, "a").unwrap(), ["m", "x"]);
        assert_eq!(
            papel(&d, "b").unwrap_err(),
            "papel desconhecido: b (há: a, b)"
        );
    }

    #[test]
    fn avisos_sem_listas_nao_avisa() {
        assert!(avisos_ids(&json!({"papeis": {"a": {"model": "z"}}})).is_empty());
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

    #[test]
    fn run_michi_e_erro() {
        let cfg = fixtures().join("com-avisos/.claude/modelos.json");
        let c = cfg.to_str().unwrap().to_string();
        let (o, _, rc) = run(&[
            "michi".into(),
            "simples".into(),
            "--config".into(),
            c.clone(),
            "--json".into(),
        ]);
        assert_eq!(rc, 0);
        assert_eq!(
            serde_json::from_str::<Value>(&o).unwrap()["valor"]["model"],
            "claude-haiku-5-5"
        );
        let (o, _, rc) = run(&[
            "get".into(),
            "nada".into(),
            "--config".into(),
            c,
            "--json".into(),
        ]);
        assert_eq!(rc, 2);
        assert!(serde_json::from_str::<Value>(&o).unwrap()["erro"]
            .as_str()
            .unwrap()
            .starts_with("papel desconhecido: nada"));
    }
}
