use crate::merge_policy::{assess, Decision, GhError, GhReader, GitHubReader};
use crate::pr_watch::{classify, pr_ref, watch, Opcoes};
use crate::proc;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Opts<'a> {
    pub sp: Option<&'a str>,
    pub auditoria: Option<&'a str>,
    pub verdict: Option<&'a str>,
    pub tentativa: i64,
    pub max_tentativas: i64,
}

pub(crate) struct Efeitos<'a> {
    pub reader: &'a mut dyn GitHubReader,
    pub watch: &'a mut dyn FnMut(&str, &str) -> i32,
    pub gates: &'a mut dyn FnMut(&str) -> Option<String>,
    pub bloquear: &'a mut dyn FnMut(&str, &str),
    pub merge: &'a mut dyn FnMut(&str, &str, &str) -> (i32, String),
    pub risk: &'a mut dyn FnMut(&str, &str) -> Option<String>,
}

fn s<'v>(v: &'v Value, k: &str) -> &'v str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn lista(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn phase_proofs(
    perfil: &Value,
    auditoria: Option<&str>,
    verdict: Option<&str>,
) -> Option<&'static str> {
    let fases = lista(perfil, "fases");
    if fases.iter().any(|f| f == "auditar") {
        let txt = auditoria.and_then(|p| std::fs::read_to_string(p).ok());
        if !txt.is_some_and(|t| t.lines().any(|l| l == "sem achados")) {
            return Some("auditar: relatório em falta ou com achados");
        }
        if let Some(path) = verdict.filter(|p| Path::new(p).exists()) {
            let ok = std::fs::read_to_string(path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .is_some_and(|v| v.get("veredicto").and_then(Value::as_str) == Some("APROVADO"));
            if !ok {
                return Some("auditar ciclo: sem veredicto APROVADO");
            }
        }
    }
    None
}

fn vermelho(
    pr: &str,
    motivo: &str,
    o: &Opts,
    bloquear: &mut dyn FnMut(&str, &str),
) -> (i32, String) {
    if o.tentativa < o.max_tentativas {
        return (13, format!("vermelho corrigível (tentativa {}/{}): {motivo}; corrigir, push e repetir; sem merge", o.tentativa, o.max_tentativas));
    }
    let m = format!(
        "{motivo}; PR {pr}; {} tentativas esgotadas",
        o.max_tentativas
    );
    if let Some(sp) = o.sp {
        bloquear(sp, &m);
    }
    (11, format!("{m}; sem merge"))
}

fn motivo_recusa(reader: &mut dyn GitHubReader, pr: &str, repo: &str) -> Result<String, GhError> {
    let v = reader.pull_request(pr, Some(repo))?;
    let (est, dt) = classify(&v);
    let vermelhos = if dt.is_empty() {
        "checks vermelhos: sem detalhe".to_string()
    } else {
        format!("checks vermelhos: {dt}")
    };
    if est == "erro" {
        return Ok(vermelhos);
    }
    let rollups = reader.commit_rollups(pr, Some(repo))?;
    let threads = reader.review_threads(pr, Some(repo))?;
    match assess(&v, &rollups, &threads).decision {
        Decision::Refused(r) => Ok(r),
        Decision::Allowed => Ok(vermelhos),
    }
}

pub(crate) fn fechar(
    pr: &str,
    repo: &str,
    cfg: &Map<String, Value>,
    o: &Opts,
    ef: &mut Efeitos,
) -> (i32, String) {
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
            3 | 4 => (
                rc,
                "vigia parou (limite de duração ou gh falhou); sem merge".into(),
            ),
            5 => {
                let m = motivo_recusa(ef.reader, pr, repo)
                    .unwrap_or_else(|_| "checks vermelhos: sem detalhe".into());
                vermelho(pr, &m, o, ef.bloquear)
            }
            _ => (11, "PR fechado ou erro; sem merge".into()),
        };
    }
    match ef.reader.pull_request(pr, Some(repo)) {
        Err(e) => return (4, format!("gh falhou: {}", e.0)),
        Ok(v) => {
            let (est, dt) = classify(&v);
            if est == "merged" {
                return (0, "já merged".into());
            }
            if est != "pronto" {
                let sufixo = if dt.is_empty() {
                    String::new()
                } else {
                    format!(" - {dt}")
                };
                bloq(ef, &format!("{est}{sufixo}; PR {pr}"));
                return (11, format!("{est}{sufixo}; sem merge"));
            }
            let rollups = match ef.reader.commit_rollups(pr, Some(repo)) {
                Ok(r) => r,
                Err(e) => return (4, format!("gh falhou: {}", e.0)),
            };
            let threads = match ef.reader.review_threads(pr, Some(repo)) {
                Ok(t) => t,
                Err(e) => return (4, format!("gh falhou: {}", e.0)),
            };
            let a = assess(&v, &rollups, &threads);
            if let Decision::Refused(reason) = &a.decision {
                let m = if a.had_previous_passing_ci {
                    format!("{reason}; had previous passing CI")
                } else {
                    reason.clone()
                };
                bloq(ef, &m);
                return (11, format!("{m}; sem merge"));
            }
        }
    }
    if s(&d, "pr_merge") != "auto-se-verde" {
        return (
            10,
            format!("pronto, mas pr_merge={}; sem merge", s(&d, "pr_merge")),
        );
    }
    let perfil = kf_config::qualidade(cfg);
    if !perfil.is_null() {
        if let Some(g) = (ef.gates)(repo) {
            return vermelho(
                pr,
                &format!("gate bloqueante vermelho: {g}"),
                o,
                ef.bloquear,
            );
        }
        if let Some(m) = phase_proofs(&perfil, o.auditoria, o.verdict) {
            bloq(ef, m);
            return (11, format!("{m}; sem merge"));
        }
    }
    if let Some(m) = (ef.risk)(pr, repo) {
        bloq(ef, &format!("{m}; PR {pr}"));
        return (11, format!("{m}; sem merge"));
    }
    let est = s(&d, "merge_estrategia").to_string();
    let (mrc, out) = (ef.merge)(pr, &est, repo);
    if mrc != 0 {
        return (11, format!("gh pr merge falhou: {out}"));
    }
    (0, format!("merged ({est})"))
}

const GATE_TIMEOUT: Duration = Duration::from_secs(300);

fn gates_nativos(repo: &str, cfg: &Map<String, Value>) -> Option<String> {
    let perfil = kf_config::qualidade(cfg);
    let gates: Vec<kf_sp::gates::Gate> = lista(&perfil, "bloqueantes")
        .into_iter()
        .map(|cmd| kf_sp::gates::Gate { cmd })
        .collect();
    if let Some(m) = kf_sp::gates::problems(&gates).into_iter().next() {
        return Some(m);
    }
    gates
        .into_iter()
        .find(
            |g| match proc::run(&["sh", "-c", &g.cmd], Some(repo), GATE_TIMEOUT) {
                Ok(r) => r.rc != 0,
                Err(_) => true,
            },
        )
        .map(|g| g.cmd)
}

fn sp_root() -> PathBuf {
    std::env::var("SP_FILA_ROOT")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .map(|h| Path::new(&h).join(".claude").join("sp-fila"))
                .unwrap_or_default()
        })
}

fn procurar_sp(raiz: &Path, slug: &str) -> Option<PathBuf> {
    let mut filas: Vec<PathBuf> = std::fs::read_dir(raiz)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("fila.json").is_file())
        .collect();
    filas.sort();
    filas
        .into_iter()
        .map(|d| d.join(format!("{slug}.json")))
        .find(|p| p.is_file())
}

fn iso_agora() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let d = kf_sp::sp_list::Data::de_epoca(s);
    let r = s % 86_400;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        d.0,
        d.1,
        d.2,
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

fn anotar_bloqueio(sp: &Path, motivo: &str) -> std::io::Result<()> {
    let mut texto = std::fs::read_to_string(sp)?;
    texto.push_str(&format!("\n- Bloqueado {}: {motivo}\n", iso_agora()));
    std::fs::write(sp, texto)
}

fn bloquear_nativo(slug: &str, motivo: &str) {
    if slug.is_empty() {
        return;
    }
    let aviso = |e: &str| eprintln!("aviso: bloqueado não registado ({e})");
    let Some(p) = procurar_sp(&sp_root(), slug) else {
        let central = kf_sp::sp_resolve::central_sps();
        match central.iter().find(|s| s.slug == slug) {
            Some(sp) => {
                if let Err(e) = anotar_bloqueio(&sp.path, motivo) {
                    aviso(&e.to_string());
                }
            }
            None => aviso(&format!("slug desconhecido: {slug}")),
        }
        return;
    };
    let Ok(txt) = std::fs::read_to_string(&p) else {
        return aviso("estado ilegível");
    };
    let Ok(mut v) = serde_json::from_str::<Value>(&txt) else {
        return aviso("estado ilegível");
    };
    let Some(o) = v.as_object_mut() else {
        return aviso("estado ilegível");
    };
    o.insert("estado".into(), Value::String("bloqueado".into()));
    o.insert("msg".into(), Value::String(motivo.into()));
    o.insert("fim".into(), Value::Null);
    o.insert("atualizado".into(), Value::String(iso_agora()));
    let tmp = p.with_file_name(format!(
        "{}.{}.tmp",
        p.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let write = std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default())
        .and_then(|()| std::fs::rename(&tmp, &p));
    if let Err(e) = write {
        let _ = std::fs::remove_file(&tmp);
        aviso(&e.to_string());
    }
}

fn gh_merge(pr: &str, est: &str, repo: &str) -> (i32, String) {
    let flag = format!("--{est}");
    match proc::run(
        &["gh", "pr", "merge", pr, &flag, "--delete-branch"],
        Some(repo),
        Duration::from_secs(120),
    ) {
        Ok(r) => {
            let t = if r.stderr.trim().is_empty() {
                r.stdout.trim()
            } else {
                r.stderr.trim()
            };
            (r.rc, t.to_string())
        }
        Err(e) => (1, e),
    }
}

pub const USO: &str = "uso: kf pr-fechar [-h] [--repo REPO] [--intervalo INTERVALO] [--max-min MAX_MIN] [--sp SP] [--auditoria-relatorio AUDITORIA_RELATORIO] [--veredicto VEREDICTO] [--tentativa TENTATIVA] [--max-tentativas MAX_TENTATIVAS] pr\n";

struct Args {
    pr: String,
    repo: Option<String>,
    sp: Option<String>,
    audit_report: Option<String>,
    verdict: Option<String>,
    interval: i64,
    max_minutes: i64,
    attempt: i64,
    max_attempts: i64,
}

fn usage_error(message: String) -> (String, String, i32) {
    (
        String::new(),
        format!("{USO}kf pr-fechar: error: {message}\n"),
        2,
    )
}

fn set_option(args: &mut Args, name: &str, value: &str) -> Result<(), String> {
    let number = || {
        value
            .parse::<i64>()
            .map_err(|_| format!("argument {name}: invalid int value: '{value}'"))
    };
    match name {
        "--repo" => args.repo = Some(value.to_string()),
        "--sp" => args.sp = Some(value.to_string()),
        "--auditoria-relatorio" => args.audit_report = Some(value.to_string()),
        "--veredicto" => args.verdict = Some(value.to_string()),
        "--intervalo" => args.interval = number()?,
        "--max-min" => args.max_minutes = number()?,
        "--tentativa" => args.attempt = number()?,
        _ => args.max_attempts = number()?,
    }
    Ok(())
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args {
        pr: String::new(),
        repo: None,
        sp: None,
        audit_report: None,
        verdict: None,
        interval: 60,
        max_minutes: 120,
        attempt: 1,
        max_attempts: 3,
    };
    let mut pr = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo"
            | "--sp"
            | "--auditoria-relatorio"
            | "--veredicto"
            | "--intervalo"
            | "--max-min"
            | "--tentativa"
            | "--max-tentativas" => {
                let Some(v) = it.next() else {
                    return Err(format!("argument {a}: expected one argument"));
                };
                set_option(&mut parsed, a, v)?;
            }
            x if x.starts_with("--") => return Err(format!("unrecognized arguments: {x}")),
            x => {
                if pr.is_some() {
                    return Err(format!("unrecognized arguments: {x}"));
                }
                pr = Some(x.to_string());
            }
        }
    }
    parsed.pr = pr.ok_or("the following arguments are required: pr")?;
    Ok(parsed)
}

fn current_repo() -> String {
    std::env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| ".".into())
}

fn risk_message(pr: &str, repo: &str) -> Option<String> {
    let gh = kf_guard::risk::gh_in(repo);
    match kf_guard::risk::assess(&gh, Some(pr), None) {
        Ok(found) => found.map(|f| f.message()),
        Err(e) => Some(format!("cannot check risk paths: {e}")),
    }
}

fn close_with_github(
    pr: &str,
    repo: &str,
    cfg: &Map<String, Value>,
    o: &Opts,
    wo: &Opcoes,
) -> (i32, String) {
    let t0 = Instant::now();
    let mut reader = GhReader;
    let mut vigia_reader = GhReader;
    let mut vigia = |p: &str, rp: &str| {
        watch(
            p,
            Some(rp),
            wo,
            &mut vigia_reader,
            &mut |d| std::thread::sleep(d),
            &mut || t0.elapsed(),
            &mut |l| println!("{l}"),
        )
    };
    let cfg_g = cfg.clone();
    let mut gates = |rp: &str| gates_nativos(rp, &cfg_g);
    let mut bloq = |slug: &str, m: &str| bloquear_nativo(slug, m);
    let mut merge = |p: &str, e: &str, rp: &str| gh_merge(p, e, rp);
    let mut ef = Efeitos {
        reader: &mut reader,
        watch: &mut vigia,
        gates: &mut gates,
        bloquear: &mut bloq,
        merge: &mut merge,
        risk: &mut risk_message,
    };
    fechar(pr, repo, cfg, o, &mut ef)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(message) => return usage_error(message),
    };
    let r = match pr_ref(&a.pr) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{e}\n"), 64),
    };
    let repo = a.repo.unwrap_or_else(current_repo);
    let cfg = kf_config::ler(Path::new(&repo));
    let o = Opts {
        sp: a.sp.as_deref(),
        auditoria: a.audit_report.as_deref(),
        verdict: a.verdict.as_deref(),
        tentativa: a.attempt,
        max_tentativas: a.max_attempts,
    };
    let wo = Opcoes {
        interval: Duration::from_secs(a.interval.max(10) as u64),
        max_seconds: (a.max_minutes * 60).max(0) as u64,
        max_falhas: 5,
        uma_vez: false,
    };
    let (rc, msg) = close_with_github(&r, &repo, &cfg, &o, &wo);
    println!("PR {r}: {msg}");
    (String::new(), String::new(), rc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge_policy::testing::MockReader;
    use crate::merge_policy::{CommitRollup, ReviewThread};
    use serde_json::json;
    use std::cell::RefCell;

    fn pr(checks: Vec<Value>) -> Value {
        json!({"state": "OPEN", "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": "APPROVED", "statusCheckRollup": checks})
    }

    fn ok() -> Value {
        json!({"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "u"})
    }

    fn bad() -> Value {
        json!({"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "https://x/run/1"})
    }

    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn repo_dir(name: &str, cfg: Value) -> (PathBuf, Map<String, Value>) {
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let d = kf_test::scratch(&format!("pr-fechar-{name}-{n}"));
        std::fs::write(d.join("kaizen.config.json"), cfg.to_string()).unwrap();
        let c = kf_config::ler(&d);
        (d, c)
    }

    fn dev(extra: Value) -> Value {
        let mut m = json!({"metodo": "worktree-pr"});
        for (k, v) in extra.as_object().unwrap() {
            m[k] = v.clone();
        }
        json!({"desenvolvimento": m})
    }

    struct Saida {
        rc: i32,
        msg: String,
        merges: Vec<String>,
        bloqueios: Vec<(String, String)>,
    }

    fn corre(cfg: Value, dados: Value, o: Opts, gate: Option<&str>, merge_rc: i32) -> Saida {
        corre_com(
            cfg,
            dados,
            o,
            gate,
            merge_rc,
            Review {
                watch_passes: false,
                rollups: vec![],
                threads: vec![],
            },
        )
    }

    struct Review {
        watch_passes: bool,
        rollups: Vec<CommitRollup>,
        threads: Vec<ReviewThread>,
    }

    fn corre_com(
        cfg: Value,
        dados: Value,
        o: Opts,
        gate: Option<&str>,
        merge_rc: i32,
        review: Review,
    ) -> Saida {
        let Review {
            watch_passes,
            rollups,
            threads,
        } = review;
        let (d, c) = repo_dir("run", cfg);
        let merges = RefCell::new(vec![]);
        let bloqueios = RefCell::new(vec![]);
        let mut reader =
            MockReader::constant(dados.clone()).with_policy(rollups.clone(), threads.clone());
        let mut vigia_reader = MockReader::constant(dados).with_policy(rollups, threads);
        let wo = Opcoes {
            interval: Duration::from_secs(10),
            max_seconds: 7200,
            max_falhas: 5,
            uma_vez: false,
        };
        let t = std::cell::Cell::new(Duration::ZERO);
        let mut vigia = |p: &str, rp: &str| {
            if watch_passes {
                return 0;
            }
            watch(
                p,
                Some(rp),
                &wo,
                &mut vigia_reader,
                &mut |x| t.set(t.get() + x),
                &mut || t.get(),
                &mut |_| {},
            )
        };
        let g = gate.map(String::from);
        let listed = c.get("riskStub").and_then(Value::as_str).map(String::from);
        let mut risk = |_: &str, _: &str| listed.clone();
        let mut gates = |_: &str| g.clone();
        let mut bloq =
            |s: &str, m: &str| bloqueios.borrow_mut().push((s.to_string(), m.to_string()));
        let mut merge = |_: &str, e: &str, _: &str| {
            merges.borrow_mut().push(e.to_string());
            (
                merge_rc,
                if merge_rc == 0 {
                    String::new()
                } else {
                    "boom".into()
                },
            )
        };
        let mut ef = Efeitos {
            reader: &mut reader,
            watch: &mut vigia,
            gates: &mut gates,
            bloquear: &mut bloq,
            merge: &mut merge,
            risk: &mut risk,
        };
        let (rc, msg) = fechar("7", d.to_str().unwrap(), &c, &o, &mut ef);
        Saida {
            rc,
            msg,
            merges: merges.into_inner(),
            bloqueios: bloqueios.into_inner(),
        }
    }

    fn opts() -> Opts<'static> {
        Opts {
            sp: None,
            auditoria: None,
            verdict: None,
            tentativa: 1,
            max_tentativas: 3,
        }
    }

    #[test]
    fn green_merges_with_strategy() {
        let s = corre(
            dev(json!({"merge_estrategia": "rebase"})),
            pr(vec![ok()]),
            opts(),
            None,
            0,
        );
        assert_eq!((s.rc, s.merges), (0, vec!["rebase".to_string()]));
    }

    #[test]
    fn red_checks_are_fixable_rc13_without_merge() {
        let s = corre(dev(json!({})), pr(vec![bad()]), opts(), None, 0);
        assert_eq!(s.rc, 13);
        assert!(
            s.merges.is_empty() && s.msg.contains("corrigível") && s.msg.contains("tentativa 1/3")
        );
    }

    #[test]
    fn persistent_red_blocks_sp_with_url() {
        let o = Opts {
            sp: Some("s"),
            tentativa: 3,
            ..opts()
        };
        let s = corre(dev(json!({})), pr(vec![bad()]), o, None, 0);
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty());
        assert_eq!(s.bloqueios.len(), 1);
        assert_eq!(s.bloqueios[0].0, "s");
        assert!(s.bloqueios[0].1.contains("PR 7; 3 tentativas esgotadas"));
    }

    #[test]
    fn fixed_on_next_attempt_merges() {
        let a = corre(dev(json!({})), pr(vec![bad()]), opts(), None, 0);
        assert_eq!(a.rc, 13);
        let b = corre(
            dev(json!({})),
            pr(vec![ok()]),
            Opts {
                tentativa: 2,
                ..opts()
            },
            None,
            0,
        );
        assert_eq!((b.rc, b.merges), (0, vec!["squash".to_string()]));
    }

    #[test]
    fn local_gate_red_with_green_ci_does_not_merge() {
        let cfg = json!({"desenvolvimento": {"metodo": "worktree-pr"}, "qualidade": {"bloqueantes": ["x"]}});
        let s = corre(cfg, pr(vec![ok()]), opts(), Some("npm test"), 0);
        assert_eq!(s.rc, 13);
        assert!(s.merges.is_empty() && s.msg.contains("npm test"));
    }

    #[test]
    fn blocking_gate_red_blocks_sp_when_attempts_exhausted() {
        let cfg = json!({"desenvolvimento": {"metodo": "worktree-pr"}, "qualidade": {"bloqueantes": ["x"]}});
        let o = Opts {
            sp: Some("meu-sp"),
            tentativa: 3,
            ..opts()
        };
        let s = corre(cfg, pr(vec![ok()]), o, Some("npm test"), 0);
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty() && s.msg.contains("npm test"));
        assert_eq!(
            s.bloqueios,
            vec![(
                "meu-sp".to_string(),
                "gate bloqueante vermelho: npm test; PR 7; 3 tentativas esgotadas".to_string()
            )]
        );
    }

    #[test]
    fn conflict_is_rc12() {
        let d = json!({"state": "OPEN", "mergeable": "CONFLICTING", "statusCheckRollup": [ok()]});
        let s = corre(
            dev(json!({})),
            d,
            Opts {
                sp: Some("s"),
                ..opts()
            },
            None,
            0,
        );
        assert_eq!(s.rc, 12);
        assert!(s.merges.is_empty());
        assert_eq!(s.bloqueios[0].1, "conflito com a base; PR 7");
    }

    #[test]
    fn review_required_does_not_merge() {
        let mut d = pr(vec![ok()]);
        d["reviewDecision"] = json!("REVIEW_REQUIRED");
        let s = corre_com(
            dev(json!({})),
            d,
            opts(),
            None,
            0,
            Review {
                watch_passes: true,
                rollups: vec![],
                threads: vec![],
            },
        );
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty());
    }

    #[test]
    fn issue_346_blocked_with_red_protected_stage_refuses() {
        let mut d = pr(vec![ok()]);
        d["mergeStateStatus"] = json!("BLOCKED");
        d["headRefOid"] = json!("head");
        let rollups = vec![CommitRollup {
            oid: "head".into(),
            state: Some("FAILURE".into()),
        }];
        let o = Opts {
            sp: Some("s"),
            tentativa: 3,
            ..opts()
        };
        let s = corre_com(
            dev(json!({})),
            d,
            o,
            None,
            0,
            Review {
                watch_passes: false,
                rollups,
                threads: vec![],
            },
        );
        assert_ne!(s.rc, 0);
        assert!(s.merges.is_empty());
        assert!(s.msg.contains("head rollup FAILURE"), "{}", s.msg);
    }

    #[test]
    fn final_assess_human_thread_blocks_without_merge() {
        let threads = vec![ReviewThread {
            author: "alice".into(),
            title: "please fix".into(),
            resolved: false,
        }];
        let o = Opts {
            sp: Some("s"),
            ..opts()
        };
        let s = corre_com(
            dev(json!({})),
            pr(vec![ok()]),
            o,
            None,
            0,
            Review {
                watch_passes: true,
                rollups: vec![],
                threads,
            },
        );
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty());
        assert!(
            s.msg.contains("unresolved human review thread"),
            "{}",
            s.msg
        );
    }

    #[test]
    fn risk_paths_stop_the_automatic_merge() {
        let mut cfg = dev(json!({"pr_merge": "auto-se-verde"}));
        cfg["riskStub"] = json!("PR #7 touches risk paths (guard/a.rs)");
        let s = corre(cfg, pr(vec![ok()]), opts(), None, 0);
        assert_eq!(s.rc, 11, "{}", s.msg);
        assert!(s.msg.contains("guard/a.rs"), "{}", s.msg);
        assert!(s.merges.is_empty());
    }

    #[test]
    fn pr_merge_ask_does_not_merge() {
        let s = corre(
            dev(json!({"pr_merge": "pergunta"})),
            pr(vec![ok()]),
            opts(),
            None,
            0,
        );
        assert_eq!(s.rc, 10);
        assert!(s.merges.is_empty());
    }

    #[test]
    fn missing_method_is_rc64() {
        let s = corre(json!({}), pr(vec![ok()]), opts(), None, 0);
        assert_eq!(s.rc, 64);
    }

    #[test]
    fn gh_merge_failure_is_rc11() {
        let s = corre(dev(json!({})), pr(vec![ok()]), opts(), None, 1);
        assert_eq!(s.rc, 11);
        assert!(s.msg.contains("boom"));
    }

    #[test]
    fn already_merged_is_rc0() {
        let s = corre(dev(json!({})), json!({"state": "MERGED"}), opts(), None, 0);
        assert_eq!((s.rc, s.msg.as_str()), (0, "já merged"));
        assert!(s.merges.is_empty());
    }

    fn perfil(fases: &[&str]) -> Value {
        json!({"fases": fases})
    }

    #[test]
    fn quality_profile_requires_audit_and_approved_verdict() {
        let d = kf_test::scratch("pr-fechar-prova");
        let pent = d.join("p.txt");
        let rev = d.join("r.json");
        let both = perfil(&["auditar"]);
        assert!(phase_proofs(&both, None, None)
            .unwrap()
            .starts_with("auditar"));
        std::fs::write(&pent, "sem achados\n").unwrap();
        std::fs::write(&rev, r#"{"veredicto": "CORRIGIR"}"#).unwrap();
        let (p, r) = (pent.to_str(), rev.to_str());
        assert!(phase_proofs(&both, p, r)
            .unwrap()
            .starts_with("auditar ciclo"));
        std::fs::write(&rev, r#"{"veredicto": "APROVADO"}"#).unwrap();
        assert_eq!(phase_proofs(&both, p, r), None);
        assert_eq!(phase_proofs(&perfil(&[]), None, None), None);
        std::fs::write(&pent, "com achados\n").unwrap();
        assert!(phase_proofs(&both, p, r).unwrap().starts_with("auditar"));
    }

    #[test]
    fn profile_with_empty_phases_merges_on_green_gates() {
        let cfg = json!({"desenvolvimento": {"metodo": "worktree-pr"}, "qualidade": {"bloqueantes": ["x"], "fases": []}});
        let s = corre(cfg, pr(vec![ok()]), opts(), None, 0);
        assert_eq!((s.rc, s.merges), (0, vec!["squash".to_string()]));
    }

    #[test]
    fn profile_green_without_proof_blocks_sp() {
        let cfg = json!({"desenvolvimento": {"metodo": "worktree-pr"}, "qualidade": {"bloqueantes": ["x"]}});
        let s = corre(
            cfg,
            pr(vec![ok()]),
            Opts {
                sp: Some("s"),
                ..opts()
            },
            None,
            0,
        );
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty());
        assert!(s.bloqueios[0].1.starts_with("auditar"));
    }

    #[test]
    fn block_of_sp_outside_a_queue_is_noted_in_the_sp() {
        let dir = kf_test::scratch("block_noted");
        let sp = dir.join("x.md");
        std::fs::write(&sp, "# x\n").unwrap();
        anotar_bloqueio(&sp, "risk path").unwrap();
        let text = std::fs::read_to_string(&sp).unwrap();
        assert!(text.starts_with("# x\n"), "{text}");
        assert!(text.contains(": risk path\n"), "{text}");
    }

    #[test]
    fn block_without_sp_or_unknown_sp_does_not_panic() {
        bloquear_nativo("", "m");
        bloquear_nativo("slug-inexistente-xyz", "m");
    }

    #[test]
    fn native_gates_report_first_red_command() {
        let (d, c) = repo_dir(
            "gates",
            json!({"qualidade": {"bloqueantes": ["true", "false", "exit 3"]}}),
        );
        assert_eq!(
            gates_nativos(d.to_str().unwrap(), &c),
            Some("false".to_string())
        );
        let (d2, c2) = repo_dir("gates-ok", json!({"qualidade": {"bloqueantes": ["true"]}}));
        assert_eq!(gates_nativos(d2.to_str().unwrap(), &c2), None);
    }

    #[test]
    fn native_gates_without_profile_are_green() {
        let (d, c) = repo_dir(
            "gates-none",
            json!({"desenvolvimento": {"metodo": "worktree-pr"}}),
        );
        assert_eq!(gates_nativos(d.to_str().unwrap(), &c), None);
    }

    #[test]
    fn usage_errors_are_rc2_or_64() {
        for a in [
            vec!["--admin"],
            vec![],
            vec!["7", "--tentativa", "x"],
            vec!["7", "8"],
        ] {
            let v: Vec<String> = a.iter().map(|x| x.to_string()).collect();
            assert_eq!(run(&v).2, 2, "{a:?}");
        }
        assert_eq!(run(&["abc".to_string()]).2, 64);
    }

    #[test]
    fn a_missing_verdict_passes_and_a_rejected_one_blocks() {
        let cfg = || {
            let mut c = dev(json!({}));
            c["qualidade"] = json!({"bloqueantes": ["x"], "fases": ["auditar"]});
            c
        };
        let d = kf_test::scratch("pr-fechar-rejected");
        let report = d.join("p.txt");
        std::fs::write(&report, "sem achados\n").unwrap();
        let with_report = || Opts {
            auditoria: report.to_str(),
            ..opts()
        };
        let run = |checks, gate| corre(cfg(), pr(checks), with_report(), gate, 0);
        assert_eq!(run(vec![ok()], None).rc, 0);
        assert!(run(vec![ok()], Some("x")).merges.is_empty());
        assert!(run(vec![bad()], None).merges.is_empty());
        let verdict = d.join("r.json");
        std::fs::write(&verdict, r#"{"veredicto": "CORRIGIR"}"#).unwrap();
        let o = Opts {
            verdict: verdict.to_str(),
            ..with_report()
        };
        let s = corre(cfg(), pr(vec![ok()]), o, None, 0);
        assert_eq!(s.rc, 11);
        assert!(s.merges.is_empty());
    }
}
