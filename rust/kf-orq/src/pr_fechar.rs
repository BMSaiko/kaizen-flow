//! `kf pr-fechar`: porte de `pr_fechar.py` (vigia o PR e faz merge só com checks verdes).
//! Os gates do perfil (`kf-config` + `kf-sp`) e o estado `bloqueado` do SP correm em processo
//! nativo, sem ponte Python: `gates_nativos` e `bloquear_nativo`.

use crate::pr_watch::{classify, fetch, pr_ref, watch, FetchFn, GhError, Opcoes};
use crate::proc;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Opts<'a> {
    pub sp: Option<&'a str>,
    pub auditoria: Option<&'a str>,
    pub review: Option<&'a str>,
    pub tentativa: i64,
    pub max_tentativas: i64,
}

/// Efeitos injetáveis (testes): vigia, gates, bloquear e merge.
pub struct Efeitos<'a> {
    pub fetch: &'a mut FetchFn<'a>,
    pub watch: &'a mut dyn FnMut(&str, &str) -> i32,
    pub gates: &'a mut dyn FnMut(&str) -> Option<String>,
    pub bloquear: &'a mut dyn FnMut(&str, &str),
    pub merge: &'a mut dyn FnMut(&str, &str, &str) -> (i32, String),
}

fn s<'v>(v: &'v Value, k: &str) -> &'v str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn lista(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default()
}

fn prova_fases(perfil: &Value, auditoria: Option<&str>, review: Option<&str>) -> Option<&'static str> {
    let fases = lista(perfil, "fases");
    if fases.iter().any(|f| f == "auditar") {
        let txt = auditoria.and_then(|p| std::fs::read_to_string(p).ok());
        if !txt.is_some_and(|t| t.lines().any(|l| l == "sem achados")) {
            return Some("auditar: relatório em falta ou com achados");
        }
    }
    if fases.iter().any(|f| f == "review") {
        let ok = review
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v.get("veredicto").and_then(Value::as_str) == Some("APROVADO"));
        if !ok {
            return Some("review (auditar ciclo): sem veredicto APROVADO");
        }
    }
    None
}

fn vermelho(pr: &str, motivo: &str, o: &Opts, bloquear: &mut dyn FnMut(&str, &str)) -> (i32, String) {
    if o.tentativa < o.max_tentativas {
        return (13, format!("vermelho corrigível (tentativa {}/{}): {motivo}; corrigir, push e repetir; sem merge", o.tentativa, o.max_tentativas));
    }
    let m = format!("{motivo}; PR {pr}; {} tentativas esgotadas", o.max_tentativas);
    if let Some(sp) = o.sp {
        bloquear(sp, &m);
    }
    (11, format!("{m}; sem merge"))
}

fn det(d: Result<Value, GhError>) -> String {
    match d {
        Ok(v) => Some(classify(&v).1).filter(|x| !x.is_empty()).unwrap_or_else(|| "sem detalhe".into()),
        Err(_) => "sem detalhe".into(),
    }
}

/// Devolve (rc, mensagem). `repo` serve a `gh` e à config.
pub fn fechar(pr: &str, repo: &str, cfg: &Map<String, Value>, o: &Opts, ef: &mut Efeitos) -> (i32, String) {
    let d = kf_config::desenvolvimento(cfg);
    if d.is_null() || s(&d, "metodo") != "worktree-pr" {
        return (64, "projeto sem método worktree-pr".into());
    }
    let bloq = |ef: &mut Efeitos, m: &str| {
        if let Some(sp) = o.sp {
            (ef.bloquear)(sp, m);
        }
    };
    let rc = (ef.watch)(pr, repo);
    if rc != 0 {
        return match rc {
            6 => {
                bloq(ef, &format!("conflito com a base; PR {pr}"));
                (12, "conflito com a base; sem merge".into())
            }
            3 | 4 => (rc, "vigia parou (limite de duração ou gh falhou); sem merge".into()),
            5 => {
                let m = format!("checks vermelhos: {}", det((ef.fetch)(pr, Some(repo))));
                vermelho(pr, &m, o, ef.bloquear)
            }
            _ => (11, "PR fechado ou erro; sem merge".into()),
        };
    }
    match (ef.fetch)(pr, Some(repo)) {
        Err(e) => return (4, format!("gh falhou: {}", e.0)),
        Ok(v) => {
            let (est, dt) = classify(&v);
            if est == "merged" {
                return (0, "já merged".into());
            }
            if est != "pronto" {
                let sufixo = if dt.is_empty() { String::new() } else { format!(" - {dt}") };
                bloq(ef, &format!("{est}{sufixo}; PR {pr}"));
                return (11, format!("{est}{sufixo}; sem merge"));
            }
        }
    }
    if s(&d, "pr_merge") != "auto-se-verde" {
        return (10, format!("pronto, mas pr_merge={}; sem merge", s(&d, "pr_merge")));
    }
    let perfil = kf_config::qualidade(cfg);
    if !perfil.is_null() {
        if let Some(g) = (ef.gates)(repo) {
            return vermelho(pr, &format!("gate bloqueante vermelho: {g}"), o, ef.bloquear);
        }
        if let Some(m) = prova_fases(&perfil, o.auditoria, o.review) {
            bloq(ef, m);
            return (11, format!("{m}; sem merge"));
        }
    }
    let est = s(&d, "merge_estrategia").to_string();
    let (mrc, out) = (ef.merge)(pr, &est, repo);
    if mrc != 0 {
        return (11, format!("gh pr merge falhou: {out}"));
    }
    (0, format!("merged ({est})"))
}

/// Timeout de um gate (`sp-gates.DEFAULT_TIMEOUT`).
const GATE_TIMEOUT: Duration = Duration::from_secs(300);

/// Porte de `pr_fechar._gates_bloqueantes` com os gates do SP vazios: problemas (inline, `kf_sp::gates`)
/// e depois cada comando bloqueante do perfil em `repo` (`sh -c`, como `shell=True`); devolve o 1.º vermelho.
fn gates_nativos(repo: &str, cfg: &Map<String, Value>) -> Option<String> {
    let perfil = kf_config::qualidade(cfg);
    let gates: Vec<kf_sp::gates::Gate> =
        lista(&perfil, "bloqueantes").into_iter().map(|cmd| kf_sp::gates::Gate { cmd }).collect();
    if let Some(m) = kf_sp::gates::problems(&gates).into_iter().next() {
        return Some(m);
    }
    gates.into_iter().find(|g| match proc::run(&["sh", "-c", &g.cmd], Some(repo), GATE_TIMEOUT) {
        Ok(r) => r.rc != 0,
        Err(_) => true, // não arrancou: conta como vermelho, como o `subprocess` do Python
    }).map(|g| g.cmd)
}

/// Raiz do estado da fila (`sp_painel_estado.raiz`).
fn raiz_sp() -> PathBuf {
    std::env::var("SP_FILA_ROOT").ok().filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(|h| Path::new(&h).join(".claude").join("sp-fila"))
            .unwrap_or_default()
    })
}

/// Caminho do `<slug>.json` na 1.ª fila (por nome) que o regista.
fn procurar_sp(raiz: &Path, slug: &str) -> Option<PathBuf> {
    let mut filas: Vec<PathBuf> = std::fs::read_dir(raiz)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("fila.json").is_file())
        .collect();
    filas.sort();
    filas.into_iter().map(|d| d.join(format!("{slug}.json"))).find(|p| p.is_file())
}

/// `AAAA-MM-DDTHH:MM:SS` em UTC (o Python usa hora local; o campo é informativo e o registo é best-effort).
fn iso_agora() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let d = kf_sp::sp_list::Data::de_epoca(s);
    let r = s % 86_400;
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", d.0, d.1, d.2, r / 3600, r % 3600 / 60, r % 60)
}

/// Porte de `pr_fechar._bloquear` (via `sp_painel_estado.transitar`): põe `bloqueado` + motivo no estado
/// do SP, escrita atómica. Best-effort: sem transição completa (locking/teto), falha só avisa — o rc 11 trava o merge.
fn bloquear_nativo(slug: &str, motivo: &str) {
    if slug.is_empty() {
        return;
    }
    let aviso = |e: &str| eprintln!("aviso: bloqueado não registado ({e})");
    let Some(p) = procurar_sp(&raiz_sp(), slug) else {
        aviso(&format!("slug desconhecido: {slug}"));
        return;
    };
    let Ok(txt) = std::fs::read_to_string(&p) else { return aviso("estado ilegível") };
    let Ok(mut v) = serde_json::from_str::<Value>(&txt) else { return aviso("estado ilegível") };
    let Some(o) = v.as_object_mut() else { return aviso("estado ilegível") };
    o.insert("estado".into(), Value::String("bloqueado".into()));
    o.insert("msg".into(), Value::String(motivo.into()));
    o.insert("fim".into(), Value::Null); // `bloqueado` não é estado final
    o.insert("atualizado".into(), Value::String(iso_agora()));
    // `guardar`: temporário com o pid + replace (indent=1 no Python; aqui 2 espaços, só cosmético)
    let tmp = p.with_file_name(format!("{}.{}.tmp", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let write = std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).and_then(|()| std::fs::rename(&tmp, &p));
    if let Err(e) = write {
        let _ = std::fs::remove_file(&tmp);
        aviso(&e.to_string());
    }
}

fn gh_merge(pr: &str, est: &str, repo: &str) -> (i32, String) {
    let flag = format!("--{est}");
    match proc::run(&["gh", "pr", "merge", pr, &flag, "--delete-branch"], Some(repo), Duration::from_secs(120)) {
        Ok(r) => {
            let t = if r.stderr.trim().is_empty() { r.stdout.trim() } else { r.stderr.trim() };
            (r.rc, t.to_string())
        }
        Err(e) => (1, e),
    }
}

const USO: &str = "uso: pr_fechar.py [-h] [--repo REPO] [--intervalo INTERVALO] [--max-min MAX_MIN] [--sp SP] [--auditoria-relatorio AUDITORIA_RELATORIO] [--review-estado REVIEW_ESTADO] [--tentativa TENTATIVA] [--max-tentativas MAX_TENTATIVAS] pr\n";

/// CLI: `kf pr-fechar <nº|URL> [--repo C] [--intervalo S] [--max-min M] [--sp SLUG] [--auditoria-relatorio F] [--review-estado F] [--tentativa N] [--max-tentativas M]`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let erro = |m: String| (String::new(), format!("{USO}pr_fechar.py: error: {m}\n"), 2);
    let (mut pr, mut repo, mut sp, mut aud, mut rev) = (None, None, None, None, None);
    let (mut intervalo, mut max_min, mut tentativa, mut max_t) = (60i64, 120i64, 1i64, 3i64);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo" | "--sp" | "--auditoria-relatorio" | "--review-estado" | "--intervalo" | "--max-min" | "--tentativa" | "--max-tentativas" => {
                let Some(v) = it.next() else { return erro(format!("argument {a}: expected one argument")) };
                match a.as_str() {
                    "--repo" => repo = Some(v.clone()),
                    "--sp" => sp = Some(v.clone()),
                    "--auditoria-relatorio" => aud = Some(v.clone()),
                    "--review-estado" => rev = Some(v.clone()),
                    _ => {
                        let Ok(n) = v.parse::<i64>() else { return erro(format!("argument {a}: invalid int value: '{v}'")) };
                        match a.as_str() {
                            "--intervalo" => intervalo = n,
                            "--max-min" => max_min = n,
                            "--tentativa" => tentativa = n,
                            _ => max_t = n,
                        }
                    }
                }
            }
            x if x.starts_with("--") => return erro(format!("unrecognized arguments: {x}")),
            x => {
                if pr.is_some() {
                    return erro(format!("unrecognized arguments: {x}"));
                }
                pr = Some(x.to_string());
            }
        }
    }
    let Some(pr) = pr else { return erro("the following arguments are required: pr".into()) };
    let r = match pr_ref(&pr) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{e}\n"), 64),
    };
    let repo = repo.unwrap_or_else(|| std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into()));
    let cfg = kf_config::ler(Path::new(&repo));
    let o = Opts { sp: sp.as_deref(), auditoria: aud.as_deref(), review: rev.as_deref(), tentativa, max_tentativas: max_t };
    let wo = Opcoes { interval: Duration::from_secs(intervalo.max(10) as u64), max_seconds: (max_min * 60).max(0) as u64, max_falhas: 5, uma_vez: false };
    let t0 = Instant::now();
    let mut f1 = |p: &str, rp: Option<&str>| fetch(p, rp);
    let mut f2 = |p: &str, rp: Option<&str>| fetch(p, rp);
    let mut vigia = |p: &str, rp: &str| {
        watch(p, Some(rp), &wo, &mut f2, &mut |d| std::thread::sleep(d), &mut || t0.elapsed(), &mut |l| println!("{l}"))
    };
    let cfg_g = cfg.clone();
    let mut gates = |rp: &str| gates_nativos(rp, &cfg_g);
    let mut bloq = |slug: &str, m: &str| bloquear_nativo(slug, m);
    let mut merge = |p: &str, e: &str, rp: &str| gh_merge(p, e, rp);
    let mut ef = Efeitos { fetch: &mut f1, watch: &mut vigia, gates: &mut gates, bloquear: &mut bloq, merge: &mut merge };
    let (rc, msg) = fechar(&r, &repo, &cfg, &o, &mut ef);
    println!("PR {r}: {msg}");
    (String::new(), String::new(), rc)
}
