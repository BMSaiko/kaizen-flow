//! Porte de `core/scripts/pr_watch.py`: vigia um PR por polling (`gh pr view`, só leitura).
//! rc: 0 merged/pronto (ou --uma-vez), 2 fechado, 3 limite de duração, 4 gh falhou, 5 erro, 6 conflito, 64 PR inválido.

use crate::merge_policy::{
    assess, CommitRollup, Decision, GhError, GhReader, GitHubReader, ReviewThread,
};
use crate::proc;
use regex::Regex;
use serde_json::Value;
use std::time::{Duration, Instant};

const CAMPOS: &str = "state,mergeable,mergeStateStatus,reviewDecision,statusCheckRollup";
const FALHAS: [&str; 6] = [
    "FAILURE",
    "ERROR",
    "TIMED_OUT",
    "CANCELLED",
    "ACTION_REQUIRED",
    "STARTUP_FAILURE",
];
const OK: [&str; 3] = ["SUCCESS", "SKIPPED", "NEUTRAL"];

/// Valor de `chave` como texto não vazio (o `d.get(k) or ""` do Python); outros tipos contam como vazio.
fn txt<'a>(d: &'a Value, chave: &str) -> &'a str {
    d.get(chave).and_then(Value::as_str).unwrap_or("")
}

fn up(d: &Value, chave: &str) -> String {
    txt(d, chave).to_uppercase()
}

/// Aceita nº ou URL `.../pull/N`; rejeita o que o `gh` trataria como flag.
pub(crate) fn pr_ref(valor: &str) -> Result<String, String> {
    let v = valor.trim();
    let num = v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty();
    let url = Regex::new(r"^https://\S+/pull/\d+/?$").unwrap().is_match(v);
    if num || url {
        Ok(v.to_string())
    } else {
        Err(format!("PR inválido: '{valor}' (nº ou URL .../pull/N)"))
    }
}

pub fn sp_of_pr(pr: &str, root: &std::path::Path) -> Result<String, String> {
    head_branch(pr, &root.to_string_lossy())
        .ok_or_else(|| "PR branch unknown; use --sp <slug>".to_string())
        .and_then(|b| kf_sp::phase_proof::sp_on_branch(root, &b))
}

fn head_branch(pr: &str, repo: &str) -> Option<String> {
    let s = proc::run(
        &["gh", "pr", "view", pr, "--json", "headRefName"],
        Some(repo),
        Duration::from_secs(60),
    )
    .ok()
    .filter(|s| s.rc == 0)?;
    let v: Value = serde_json::from_str(&s.stdout).ok()?;
    v["headRefName"]
        .as_str()
        .filter(|b| !b.is_empty())
        .map(String::from)
}

pub(crate) fn fetch(pr: &str, repo: Option<&str>) -> Result<Value, GhError> {
    let s = proc::run(
        &["gh", "pr", "view", pr, "--json", CAMPOS],
        repo,
        Duration::from_secs(60),
    )
    .map_err(GhError)?;
    if s.rc != 0 {
        let m = s.stderr.trim();
        return Err(GhError(if m.is_empty() {
            "gh falhou".into()
        } else {
            m.into()
        }));
    }
    serde_json::from_str(&s.stdout).map_err(|e| GhError(format!("JSON inválido: {e}")))
}

fn nome(c: &Value) -> String {
    let n = txt(c, "name");
    if !n.is_empty() {
        return n.into();
    }
    let n = txt(c, "context");
    if n.is_empty() {
        "?".into()
    } else {
        n.into()
    }
}

#[derive(PartialEq, Clone, Copy)]
enum V {
    Ok,
    Erro,
    Pendente,
}

fn veredicto(c: &Value) -> V {
    if txt(c, "__typename") == "StatusContext"
        || (c.get("state").is_some() && c.get("status").is_none())
    {
        let s = up(c, "state");
        if FALHAS.contains(&s.as_str()) {
            return V::Erro;
        }
        return if s == "SUCCESS" { V::Ok } else { V::Pendente };
    }
    if up(c, "status") != "COMPLETED" {
        return V::Pendente;
    }
    let concl = up(c, "conclusion");
    if FALHAS.contains(&concl.as_str()) {
        return V::Erro;
    }
    if OK.contains(&concl.as_str()) {
        V::Ok
    } else {
        V::Pendente
    }
}

fn ou<'a>(a: &'a str, b: &'a str, c: &'a str) -> &'a str {
    if !a.is_empty() {
        a
    } else if !b.is_empty() {
        b
    } else {
        c
    }
}

/// (estado, detalhe). Prioridade: merged, closed, erro, conflito, pendente, aguarda-review, pronto.
pub fn classify(d: &Value) -> (&'static str, String) {
    match up(d, "state").as_str() {
        "MERGED" => return ("merged", String::new()),
        "CLOSED" => return ("closed", String::new()),
        _ => {}
    }
    let vazio = Vec::new();
    let checks = d
        .get("statusCheckRollup")
        .and_then(Value::as_array)
        .unwrap_or(&vazio);
    let vs: Vec<(&Value, V)> = checks.iter().map(|c| (c, veredicto(c))).collect();
    let falhados: Vec<String> = vs
        .iter()
        .filter(|(_, v)| *v == V::Erro)
        .map(|(c, _)| {
            format!(
                "{} ({})",
                nome(c),
                ou(txt(c, "detailsUrl"), txt(c, "targetUrl"), "sem url")
            )
        })
        .collect();
    if !falhados.is_empty() {
        return ("erro", falhados.join("; "));
    }
    let mergeable = up(d, "mergeable");
    if mergeable == "CONFLICTING" {
        return ("conflito", "o ramo tem conflitos com a base".into());
    }
    if vs.iter().any(|(_, v)| *v == V::Pendente) || mergeable == "UNKNOWN" {
        return ("pendente", String::new());
    }
    let rev = up(d, "reviewDecision");
    if rev == "REVIEW_REQUIRED" || rev == "CHANGES_REQUESTED" {
        return ("aguarda-review", rev.to_lowercase());
    }
    ("pronto", "checks verdes, sem conflitos".into())
}

pub(crate) const NO_CHECKS_GRACE_SECS: u64 = 180;

pub(crate) fn has_no_checks(d: &Value) -> bool {
    d.get("statusCheckRollup")
        .and_then(Value::as_array)
        .is_none_or(|a| a.is_empty())
}

fn paragem(est: &str) -> Option<i32> {
    match est {
        "merged" | "pronto" => Some(0),
        "closed" => Some(2),
        "erro" => Some(5),
        "conflito" => Some(6),
        _ => None,
    }
}

pub struct Opcoes {
    pub interval: Duration,
    pub max_seconds: u64,
    pub max_falhas: u32,
    pub uma_vez: bool,
}

pub(crate) fn read_facts(
    reader: &mut dyn GitHubReader,
    pr: &str,
    repo: Option<&str>,
) -> Result<(Value, Vec<CommitRollup>, Vec<ReviewThread>), GhError> {
    let d = reader.pull_request(pr, repo)?;
    let state = txt(&d, "state").to_uppercase();
    if state == "MERGED" || state == "CLOSED" {
        return Ok((d, Vec::new(), Vec::new()));
    }
    let rollups = reader.commit_rollups(pr, repo)?;
    let threads = reader.review_threads(pr, repo)?;
    Ok((d, rollups, threads))
}

/// `reader`, `sleep`, `clock` (tempo decorrido) e `out` são injetáveis para os testes.
pub(crate) fn watch(
    pr: &str,
    repo: Option<&str>,
    o: &Opcoes,
    reader: &mut dyn GitHubReader,
    sleep: &mut dyn FnMut(Duration),
    clock: &mut dyn FnMut() -> Duration,
    out: &mut dyn FnMut(String),
) -> i32 {
    let inicio = clock();
    let mut ultimo: Option<(String, String)> = None;
    let mut falhas = 0;
    loop {
        let (d, rollups, threads) = match read_facts(reader, pr, repo) {
            Ok(f) => {
                falhas = 0;
                f
            }
            Err(e) => {
                falhas += 1;
                if falhas >= o.max_falhas {
                    out(format!(
                        "PR {pr}: gh falhou {falhas}x seguidas ({}); a parar",
                        e.0
                    ));
                    return 4;
                }
                sleep(o.interval);
                continue;
            }
        };
        let (mut est, mut det) = classify(&d);
        if est == "pronto"
            && has_no_checks(&d)
            && (clock() - inicio).as_secs() < NO_CHECKS_GRACE_SECS
        {
            (est, det) = ("pendente", String::new());
        }
        if matches!(est, "pronto" | "pendente" | "aguarda-review") {
            let a = assess(&d, &rollups, &threads);
            if let Decision::Refused(reason) = &a.decision {
                est = "erro";
                det = if a.had_previous_passing_ci {
                    format!("{reason}; had previous passing CI")
                } else {
                    reason.clone()
                };
            }
        }
        let chave = (
            est.to_string(),
            if est != "pendente" {
                det.clone()
            } else {
                String::new()
            },
        );
        if ultimo.as_ref() != Some(&chave) {
            out(format!(
                "PR {pr}: {est}{}",
                if det.is_empty() {
                    String::new()
                } else {
                    format!(" - {det}")
                }
            ));
            ultimo = Some(chave);
        }
        if let Some(rc) = paragem(est) {
            return rc;
        }
        if o.uma_vez {
            return 0;
        }
        if (clock() - inicio).as_secs() >= o.max_seconds {
            out(format!(
                "PR {pr}: limite de duração atingido ({}s); a parar (último: {est})",
                o.max_seconds
            ));
            return 3;
        }
        sleep(o.interval);
    }
}

pub const USO: &str = "uso: kf pr-watch [-h] [--repo REPO] [--intervalo INTERVALO] [--max-min MAX_MIN] [--uma-vez] pr\n";

/// CLI: `kf pr-watch <nº|URL> [--repo CAMINHO] [--intervalo S] [--max-min M] [--uma-vez]`. Devolve (stdout, stderr, rc).
pub fn run(args: &[String]) -> (String, String, i32) {
    let (mut pr, mut repo, mut intervalo, mut max_min, mut uma_vez) =
        (None, None, 60i64, 120i64, false);
    let mut it = args.iter();
    let erro_uso = |m: String| (String::new(), format!("{USO}kf pr-watch: error: {m}\n"), 2);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--uma-vez" => uma_vez = true,
            "--repo" | "--intervalo" | "--max-min" => {
                let Some(v) = it.next() else {
                    return erro_uso(format!("argument {a}: expected one argument"));
                };
                match a.as_str() {
                    "--repo" => repo = Some(v.clone()),
                    _ => match v.parse::<i64>() {
                        Ok(n) if a == "--intervalo" => intervalo = n,
                        Ok(n) => max_min = n,
                        Err(_) => {
                            return erro_uso(format!("argument {a}: invalid int value: '{v}'"))
                        }
                    },
                }
            }
            s if s.starts_with("--") => return erro_uso(format!("unrecognized arguments: {s}")),
            s => {
                if pr.is_some() {
                    return erro_uso(format!("unrecognized arguments: {s}"));
                }
                pr = Some(s.to_string());
            }
        }
    }
    let Some(pr) = pr else {
        return erro_uso("the following arguments are required: pr".into());
    };
    let r = match pr_ref(&pr) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{e}\n"), 64),
    };
    let o = Opcoes {
        interval: Duration::from_secs(intervalo.max(10) as u64),
        max_seconds: (max_min * 60).max(0) as u64,
        max_falhas: 5,
        uma_vez,
    };
    let t0 = Instant::now();
    let mut reader = GhReader;
    let rc = watch(
        &r,
        repo.as_deref(),
        &o,
        &mut reader,
        &mut |d| std::thread::sleep(d),
        &mut || t0.elapsed(),
        &mut |l| println!("{l}"),
    );
    (String::new(), String::new(), rc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge_policy::testing::MockReader;
    use serde_json::json;

    #[test]
    fn ref_valida() {
        assert!(pr_ref("12").is_ok());
        assert!(pr_ref("https://github.com/a/b/pull/3/").is_ok());
        assert!(pr_ref("--admin").is_err());
        assert!(pr_ref("").is_err());
    }

    #[test]
    fn classes() {
        assert_eq!(classify(&json!({"state": "MERGED"})).0, "merged");
        assert_eq!(classify(&json!({"state": "closed"})).0, "closed");
        let e = classify(
            &json!({"state":"OPEN","statusCheckRollup":[{"name":"ci","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"u"}]}),
        );
        assert_eq!(e, ("erro", "ci (u)".to_string()));
        assert_eq!(
            classify(&json!({"state":"OPEN","mergeable":"CONFLICTING"})).0,
            "conflito"
        );
        assert_eq!(
            classify(&json!({"state":"OPEN","mergeable":"UNKNOWN"})).0,
            "pendente"
        );
        assert_eq!(
            classify(&json!({"state":"OPEN","statusCheckRollup":[{"status":"IN_PROGRESS"}]})).0,
            "pendente"
        );
        assert_eq!(
            classify(&json!({"state":"OPEN","reviewDecision":"REVIEW_REQUIRED"})),
            ("aguarda-review", "review_required".to_string())
        );
        assert_eq!(classify(&json!({"state":"OPEN","statusCheckRollup":[{"__typename":"StatusContext","context":"x","state":"SUCCESS"}]})).0, "pronto");
        let ctx = classify(
            &json!({"state":"OPEN","statusCheckRollup":[{"context":"x","state":"FAILURE","targetUrl":"t"}]}),
        );
        assert_eq!(ctx.1, "x (t)");
    }

    fn corre(respostas: Vec<Result<Value, GhError>>, o: Opcoes) -> (i32, Vec<String>) {
        let mut reader = MockReader::queue(respostas);
        let mut linhas = vec![];
        let t = std::cell::Cell::new(Duration::ZERO);
        let rc = watch(
            "1",
            None,
            &o,
            &mut reader,
            &mut |d| t.set(t.get() + d),
            &mut || t.get(),
            &mut |l| linhas.push(l),
        );
        (rc, linhas)
    }

    fn opc() -> Opcoes {
        Opcoes {
            interval: Duration::from_secs(60),
            max_seconds: 7200,
            max_falhas: 5,
            uma_vez: false,
        }
    }

    #[test]
    fn pendente_depois_pronto_sem_repetir() {
        let p = json!({"state":"OPEN","mergeable":"UNKNOWN"});
        let r = json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"}]});
        let (rc, l) = corre(vec![Ok(p.clone()), Ok(p), Ok(r)], opc());
        assert_eq!(rc, 0);
        assert_eq!(
            l,
            vec![
                "PR 1: pendente",
                "PR 1: pronto - checks verdes, sem conflitos"
            ]
        );
    }

    #[test]
    fn empty_check_list_waits_for_the_grace_period() {
        let empty = json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[]});
        let red = json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[{"name":"ci","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"u"}]});
        let (rc, l) = corre(vec![Ok(empty.clone()), Ok(red)], opc());
        assert_eq!(rc, 5);
        assert_eq!(l, vec!["PR 1: pendente", "PR 1: erro - ci (u)"]);
        let (rc, l) = corre((0..4).map(|_| Ok(empty.clone())).collect(), opc());
        assert_eq!(rc, 0);
        assert_eq!(l.len(), 2);
    }

    #[test]
    fn gh_falha_seguido_rc4() {
        let rs = (0..5).map(|_| Err(GhError("x".into()))).collect();
        let (rc, l) = corre(rs, opc());
        assert_eq!(rc, 4);
        assert_eq!(l, vec!["PR 1: gh falhou 5x seguidas (x); a parar"]);
    }

    #[test]
    fn limite_de_duracao_rc3() {
        let p = json!({"state":"OPEN","mergeable":"UNKNOWN"});
        let rs = (0..10).map(|_| Ok(p.clone())).collect();
        let o = Opcoes {
            max_seconds: 120,
            ..opc()
        };
        let (rc, l) = corre(rs, o);
        assert_eq!(rc, 3);
        assert_eq!(
            l.last().unwrap(),
            "PR 1: limite de duração atingido (120s); a parar (último: pendente)"
        );
    }

    #[test]
    fn uma_vez_nao_para_em_pendente() {
        let p = json!({"state":"OPEN","mergeable":"UNKNOWN"});
        let (rc, _) = corre(
            vec![Ok(p)],
            Opcoes {
                uma_vez: true,
                ..opc()
            },
        );
        assert_eq!(rc, 0);
    }

    #[test]
    fn golden_do_python_removido() {
        let c = |s: &str, k: &str| json!({"status":"COMPLETED","conclusion":k,"name":s});
        let casos: Vec<(Value, i32, &str)> = vec![
            (json!({"state":"MERGED"}), 0, "PR 7: merged"),
            (json!({"state":"CLOSED"}), 2, "PR 7: closed"),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[c("a","SUCCESS")]}),
                0,
                "PR 7: pronto - checks verdes, sem conflitos",
            ),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[{"status":"COMPLETED","conclusion":"FAILURE","name":"ci","detailsUrl":"http://x/1"},c("b","TIMED_OUT")]}),
                5,
                "PR 7: erro - ci (http://x/1); b (sem url)",
            ),
            (
                json!({"state":"OPEN","statusCheckRollup":[{"__typename":"StatusContext","context":"ctx","state":"ERROR","targetUrl":"http://t"}]}),
                5,
                "PR 7: erro - ctx (http://t)",
            ),
            (
                json!({"state":"OPEN","statusCheckRollup":[{"status":"COMPLETED","conclusion":"CANCELLED"}]}),
                5,
                "PR 7: erro - ? (sem url)",
            ),
            (
                json!({"state":"OPEN","mergeable":"CONFLICTING"}),
                6,
                "PR 7: conflito - o ramo tem conflitos com a base",
            ),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[{"status":"IN_PROGRESS"}]}),
                0,
                "PR 7: pendente",
            ),
            (
                json!({"state":"OPEN","mergeable":"UNKNOWN"}),
                0,
                "PR 7: pendente",
            ),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"REVIEW_REQUIRED"}),
                0,
                "PR 7: aguarda-review - review_required",
            ),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"CHANGES_REQUESTED"}),
                0,
                "PR 7: aguarda-review - changes_requested",
            ),
            (
                json!({"state":"OPEN","mergeable":"MERGEABLE","statusCheckRollup":[{"status":"COMPLETED","conclusion":"NEUTRAL"},{"status":"COMPLETED","conclusion":"SKIPPED"}]}),
                0,
                "PR 7: pronto - checks verdes, sem conflitos",
            ),
            (
                json!({"state":"OPEN","mergeable":null,"statusCheckRollup":null,"reviewDecision":null}),
                0,
                "PR 7: pendente",
            ),
        ];
        for (d, rc_esp, linha) in casos {
            let o = Opcoes {
                uma_vez: true,
                ..opc()
            };
            let mut reader = MockReader::constant(d.clone());
            let mut linhas: Vec<String> = Vec::new();
            let rc = watch(
                "7",
                None,
                &o,
                &mut reader,
                &mut |_| {},
                &mut || Duration::ZERO,
                &mut |l| linhas.push(l),
            );
            assert_eq!((rc, linhas), (rc_esp, vec![linha.to_string()]), "{d}");
        }
    }

    #[test]
    fn cli_erros() {
        assert_eq!(run(&[]).2, 2);
        assert_eq!(run(&["--x".into()]).2, 2);
        assert_eq!(run(&["--admin".into()]).2, 2);
        assert_eq!(run(&["abc".into()]).2, 64);
    }

    fn corre_com_facts(
        respostas: Vec<Result<Value, GhError>>,
        rollups: Vec<CommitRollup>,
        threads: Vec<ReviewThread>,
        o: Opcoes,
    ) -> (i32, Vec<String>) {
        let mut reader = MockReader::queue(respostas).with_policy(rollups, threads);
        let mut linhas = vec![];
        let t = std::cell::Cell::new(Duration::ZERO);
        let rc = watch(
            "1",
            None,
            &o,
            &mut reader,
            &mut |d| t.set(t.get() + d),
            &mut || t.get(),
            &mut |l| linhas.push(l),
        );
        (rc, linhas)
    }

    fn blocked_green() -> Value {
        json!({"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"BLOCKED","reviewDecision":"APPROVED","statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"u"}],"headRefOid":"head"})
    }

    #[test]
    fn blocked_with_red_head_rollup_refuses() {
        let rollups = vec![CommitRollup {
            oid: "head".into(),
            state: Some("FAILURE".into()),
        }];
        let o = Opcoes {
            uma_vez: true,
            ..opc()
        };
        let (rc, l) = corre_com_facts(vec![Ok(blocked_green())], rollups, vec![], o);
        assert_eq!(rc, 5);
        assert!(
            l[0].contains("merge state BLOCKED with head rollup FAILURE"),
            "{l:?}"
        );
    }

    #[test]
    fn blocked_with_green_or_pending_head_rollup_does_not_refuse() {
        let o = || Opcoes {
            uma_vez: true,
            ..opc()
        };
        let green = vec![CommitRollup {
            oid: "head".into(),
            state: Some("SUCCESS".into()),
        }];
        let (rc, l) = corre_com_facts(vec![Ok(blocked_green())], green, vec![], o());
        assert_eq!(rc, 0);
        assert!(l[0].starts_with("PR 1: pronto"), "{l:?}");
        let pending = vec![CommitRollup {
            oid: "head".into(),
            state: Some("PENDING".into()),
        }];
        let (rc, _) = corre_com_facts(vec![Ok(blocked_green())], pending, vec![], o());
        assert_eq!(rc, 0);
    }

    #[test]
    fn had_previous_passing_ci_surfaces_in_refusal() {
        let rollups = vec![
            CommitRollup {
                oid: "head".into(),
                state: Some("FAILURE".into()),
            },
            CommitRollup {
                oid: "prev".into(),
                state: Some("SUCCESS".into()),
            },
        ];
        let o = Opcoes {
            uma_vez: true,
            ..opc()
        };
        let (rc, l) = corre_com_facts(vec![Ok(blocked_green())], rollups, vec![], o);
        assert_eq!(rc, 5);
        assert!(l[0].contains("had previous passing CI"), "{l:?}");
    }

    #[test]
    fn automation_threads_do_not_block_and_human_threads_do() {
        let base = json!({"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","reviewDecision":"APPROVED","statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"u"}]});
        let o = || Opcoes {
            uma_vez: true,
            ..opc()
        };
        let auto = vec![ReviewThread {
            author: "bugbot[bot]".into(),
            title: String::new(),
            resolved: false,
        }];
        let (rc, l) = corre_com_facts(vec![Ok(base.clone())], vec![], auto, o());
        assert_eq!(rc, 0);
        assert!(l[0].starts_with("PR 1: pronto"), "{l:?}");
        let human = vec![ReviewThread {
            author: "alice".into(),
            title: "please fix".into(),
            resolved: false,
        }];
        let (rc, l) = corre_com_facts(vec![Ok(base.clone())], vec![], human, o());
        assert_eq!(rc, 5);
        assert!(l[0].contains("unresolved human review thread"), "{l:?}");
        let title_auto = vec![ReviewThread {
            author: "alice".into(),
            title: "Security Review findings".into(),
            resolved: false,
        }];
        let (rc, _) = corre_com_facts(vec![Ok(base.clone())], vec![], title_auto, o());
        assert_eq!(rc, 0);
    }
}
