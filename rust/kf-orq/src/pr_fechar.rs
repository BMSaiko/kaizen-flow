//! `kf pr-fechar`: porte de `pr_fechar.py` (vigia o PR e faz merge só com checks verdes).
//! Os gates do perfil e o estado `bloqueado` do SP vivem em Python: chamados por processo via
//! `pr_fechar_ponte.py` (env `KF_PR_FECHAR_PONTE`, senão `<repo>/core/scripts` ou `<repo>/scripts`).

use crate::pr_watch::{classify, fetch, pr_ref, watch, FetchFn, GhError, Opcoes};
use crate::proc;
use serde_json::{Map, Value};
use std::path::Path;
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

fn ponte(repo: &str) -> Option<String> {
    if let Ok(p) = std::env::var("KF_PR_FECHAR_PONTE") {
        return Some(p);
    }
    ["core/scripts", "scripts"].iter().map(|d| Path::new(repo).join(d).join("pr_fechar_ponte.py")).find(|p| p.exists()).map(|p| p.to_string_lossy().into_owned())
}

fn gates_ponte(repo: &str) -> Option<String> {
    let Some(p) = ponte(repo) else { return Some("ponte pr_fechar_ponte.py não encontrada".into()) };
    match proc::run(&["python3", "-I", &p, "gates", repo], None, Duration::from_secs(3600)) {
        Ok(r) if r.rc == 0 => Some(r.stdout.trim().to_string()).filter(|x| !x.is_empty()),
        Ok(r) => Some(format!("ponte gates rc={}: {}", r.rc, r.stderr.trim())),
        Err(e) => Some(format!("ponte gates: {e}")),
    }
}

fn bloquear_ponte(repo: &str, slug: &str, motivo: &str) {
    let Some(p) = ponte(repo) else { return };
    match proc::run(&["python3", "-I", &p, "bloquear", slug, motivo], None, Duration::from_secs(60)) {
        Ok(r) if r.rc == 0 => {}
        Ok(r) => eprintln!("aviso: bloqueado não registado ({})", r.stderr.trim()),
        Err(e) => eprintln!("aviso: bloqueado não registado ({e})"),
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
    let mut gates = |rp: &str| gates_ponte(rp);
    let repo2 = repo.clone();
    let mut bloq = move |slug: &str, m: &str| bloquear_ponte(&repo2, slug, m);
    let mut merge = |p: &str, e: &str, rp: &str| gh_merge(p, e, rp);
    let mut ef = Efeitos { fetch: &mut f1, watch: &mut vigia, gates: &mut gates, bloquear: &mut bloq, merge: &mut merge };
    let (rc, msg) = fechar(&r, &repo, &cfg, &o, &mut ef);
    println!("PR {r}: {msg}");
    (String::new(), String::new(), rc)
}
