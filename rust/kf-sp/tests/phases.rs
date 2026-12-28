use kf_sp::phases::{missing, order_error, run, CANONICAL, REQUIRED};
use kf_sp::sp_journal::{begin, finish, paths, reverted, skip};
use std::path::Path;

struct Tmp(tempfile::TempDir);

impl std::ops::Deref for Tmp {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for Tmp {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}

fn tmp(_tag: &str) -> Tmp {
    Tmp(tempfile::tempdir().unwrap())
}

fn skip_all_before(d: &Tmp, slug: &str, fase: &str) {
    let idx = CANONICAL.iter().position(|p| *p == fase).unwrap();
    for p in REQUIRED {
        let pi = CANONICAL.iter().position(|q| *q == p).unwrap();
        if pi < idx {
            skip(d, slug, p, p, "teste").unwrap();
        }
    }
}

#[test]
fn missing_lista_fases_sem_fim_nem_skip() {
    let d = tmp("missing");
    begin(&d, "s", "fazer", "p1", true).unwrap();
    finish(&d, "s", "fazer", "p1").unwrap();
    assert_eq!(missing(&d, "s"), ["fechar"]);
}

#[test]
fn missing_sem_journal_devolve_tudo() {
    let d = tmp("sem-journal");
    assert_eq!(missing(&d, "s"), REQUIRED);
    assert_eq!(missing(&d, "s"), REQUIRED);
}

#[test]
fn begin_recusa_se_fase_obrigatoria_anterior_esta_em_falta() {
    let d = tmp("ordem-recusa");
    let err = begin(&d, "s", "verificar", "p1", true).unwrap_err();
    assert!(
        err.contains("fazer"),
        "mensagem nomeia a fase em falta: {err}"
    );
    assert!(
        err.contains("kf sp-journal skip"),
        "mensagem sugere o comando: {err}"
    );
}

#[test]
fn begin_ok_quando_fases_anteriores_foram_saltadas() {
    let d = tmp("ordem-skip");
    skip_all_before(&d, "s", "fechar");
    begin(&d, "s", "verificar", "p1", true).unwrap();
}

#[test]
fn begin_ok_quando_fases_anteriores_foram_feitas() {
    let d = tmp("ordem-fim");
    for p in ["entender", "plano", "fazer"] {
        begin(&d, "s", p, "p1", true).unwrap();
        finish(&d, "s", p, "p1").unwrap();
    }
    begin(&d, "s", "verificar", "p1", true).unwrap();
}

#[test]
fn begin_recusa_mesmo_com_fase_anterior_aberta_sem_fim() {
    let d = tmp("ordem-aberta");
    begin(&d, "s", "fazer", "p1", true).unwrap();
    let err = begin(&d, "s", "verificar", "p1", true).unwrap_err();
    assert!(err.contains("fazer"), "{err}");
}

#[test]
fn fase_freeform_nao_sujeita_a_ordem() {
    let d = tmp("freeform");
    begin(&d, "s", "minha-fase", "p1", true).unwrap();
    begin(&d, "s", "step6", "p1", true).unwrap();
}

#[test]
fn skip_regista_evento_com_motivo() {
    let d = tmp("skip-evento");
    skip(&d, "s", "entender", "p1", "decisão do BMS").unwrap();
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["evento"], "skip");
    assert_eq!(line["motivo"], "decisão do BMS");
    assert_eq!(line["fase"], "entender");
}

#[test]
fn cli_skip_sem_motivo_recusa() {
    let d = tmp("cli-skip-sem-motivo");
    let root = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "skip",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "entender",
        "--passo",
        "p1",
    ]);
    assert_ne!(rc, 0);
    assert!(err.contains("--motivo"), "{err}");
}

#[test]
fn cli_skip_com_motivo_regista() {
    let d = tmp("cli-skip-ok");
    let root = d.to_string_lossy().into_owned();
    let (_, _, rc) = run_journal(&[
        "skip",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "entender",
        "--passo",
        "p1",
        "--motivo",
        "teste",
    ]);
    assert_eq!(rc, 0);
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["evento"], "skip");
}

fn quiet_errlog() {
    static ERRLOG: std::sync::Once = std::sync::Once::new();
    ERRLOG.call_once(|| {
        std::env::set_var(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
    });
}

fn run_journal(args: &[&str]) -> (String, String, i32) {
    quiet_errlog();
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    kf_sp::sp_journal::run(&v)
}

#[test]
fn order_error_consistente_com_commit_dir() {
    let d = tmp("ordem-commit-dir");
    let cd = d.join("cd");
    std::fs::create_dir_all(&cd).unwrap();
    skip(&cd, "s", "fazer", "p1", "teste").unwrap();
    let root = d.to_string_lossy().into_owned();
    let cd_s = cd.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--commit-dir",
        cd_s.as_str(),
        "--fase",
        "verificar",
        "--passo",
        "p1",
    ]);
    assert_eq!(rc, 0, "journal no commit-dir é visto: {err}");
    let (_, err2, rc2) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "verificar",
        "--passo",
        "p1",
    ]);
    assert_ne!(rc2, 0, "sem --commit-dir a fase anterior falta: {err2}");
}

#[test]
fn cli_skip_sem_passo_passo_por_omissao() {
    let d = tmp("cli-skip-sem-passo");
    let root = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "skip",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "entender",
        "--motivo",
        "teste",
    ]);
    assert_eq!(rc, 0, "{err}");
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["evento"], "skip");
    assert_eq!(line["passo"], "entender");
}

#[test]
fn cli_inicio_fazer_needs_no_earlier_phase_whatever_the_tier() {
    let d = tmp("cli-inicio-tier");
    let root = d.to_string_lossy().into_owned();
    let sp_file = d.join("sp.md");
    std::fs::write(&sp_file, "---\nslug: s\nescalao: grande\n---\n").unwrap();
    let (_, err, rc) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "fazer",
        "--passo",
        "p1",
        "--sp",
        sp_file.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0, "{err}");
}

#[test]
fn revertido_anula_fim_para_missing_e_ordem() {
    let d = tmp("revertido-anula");
    begin(&d, "s", "fazer", "p1", true).unwrap();
    finish(&d, "s", "fazer", "p1").unwrap();
    reverted(&d, "s", "fazer", "p1").unwrap();
    assert!(
        missing(&d, "s").contains(&"fazer".to_string()),
        "fase revertida volta a faltar"
    );
    let err = order_error(&d, None, "s", "verificar").unwrap();
    assert!(err.contains("fazer"), "{err}");
    skip(&d, "s", "fazer", "p1", "refeito").unwrap();
    assert!(!missing(&d, "s").contains(&"fazer".to_string()));
}

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn order_error_consistente_entre_roots() {
    let d = tmp("ordem-roots");
    git(&d, &["init", "-b", "master"]);
    git(&d, &["config", "user.email", "t@t"]);
    git(&d, &["config", "user.name", "t"]);
    std::fs::write(d.join("f.md"), "x").unwrap();
    git(&d, &["add", "f.md"]);
    git(&d, &["commit", "-m", "init"]);
    let wt = d.join("wt");
    git(
        &d,
        &["worktree", "add", "-b", "agent/x", wt.to_str().unwrap()],
    );
    git(&d, &["config", "sbwt.x.slug", "proj-x-2026-12-14"]);
    let wt2 = d.join("wt2");
    git(
        &d,
        &["worktree", "add", "-b", "agent/y", wt2.to_str().unwrap()],
    );
    git(&d, &["config", "sbwt.y.slug", "proj-y-2026-12-14"]);

    skip(&wt, "proj-x-2026-12-14", "fazer", "p1", "teste").unwrap();
    let root_main = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "inicio",
        "--slug",
        "proj-x-2026-12-14",
        "--raiz",
        root_main.as_str(),
        "--fase",
        "verificar",
        "--passo",
        "p1",
    ]);
    assert_eq!(
        rc, 0,
        "skip no journal da worktree é visto a partir do main: {err}"
    );
    let (out, _, rc2) =
        run_fase_check(&["--slug", "proj-x-2026-12-14", "--raiz", root_main.as_str()]);
    assert!(
        !out.contains("EM FALTA: fazer"),
        "fase-check concorda com inicio: {out}"
    );
    assert_ne!(rc2, 0);

    skip(&d, "proj-y-2026-12-14", "fazer", "p1", "teste").unwrap();
    let root_wt = wt2.to_string_lossy().into_owned();
    let (_, err2, rc3) = run_journal(&[
        "inicio",
        "--slug",
        "proj-y-2026-12-14",
        "--raiz",
        root_wt.as_str(),
        "--fase",
        "verificar",
        "--passo",
        "p1",
    ]);
    assert_eq!(
        rc3, 0,
        "skip no journal do main é visto a partir da worktree: {err2}"
    );
}

#[test]
fn revertido_de_um_passo_nao_anula_outro_passo_da_fase() {
    let d = tmp("revertido-passo");
    skip_all_before(&d, "s", "fechar");
    begin(&d, "s", "verificar", "gates", true).unwrap();
    finish(&d, "s", "verificar", "gates").unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    reverted(&d, "s", "verificar", "p2").unwrap();
    finish(&d, "s", "fechar", "pr").unwrap();
    assert!(
        !missing(&d, "s").contains(&"fechar".to_string()),
        "da satisfeita pelo passo p1 mesmo com p2 revertido"
    );
}

#[test]
fn begin_independente_da_pasta_central() {
    let d = tmp("begin-indep");
    let vazio = d.join("vazio");
    std::fs::create_dir_all(&vazio).unwrap();
    std::env::set_var("KF_SP_ROOT", &vazio);
    begin(&d, "s-indep", "fazer", "p1", true).expect("no earlier phase is required");
    let err = begin(&d, "s", "verificar", "p1", true).unwrap_err();
    assert!(err.contains("fazer"), "{err}");
}

#[test]
fn skip_recusa_fase_nao_canonica() {
    let d = tmp("skip-typo");
    let root = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "skip",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "gril",
        "--motivo",
        "typo",
    ]);
    assert_ne!(rc, 0);
    assert!(err.contains("gril") || err.contains("canónica"), "{err}");
    assert!(!paths(&d, "s").1.exists());
}

#[test]
fn cli_fase_check_slug_invalido_rc_2() {
    let (_, err, rc) = run_fase_check(&["--slug", "../x"]);
    assert_eq!(rc, 2);
    assert!(err.contains("slug") || err.contains("../x"), "{err}");
}

#[test]
fn cli_fase_check_incompleto_rc_nao_zero() {
    let d = tmp("fase-check-incompleto");
    let root = d.to_string_lossy().into_owned();
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_ne!(rc, 0);
    assert!(out.contains("EM FALTA: fazer, fechar"), "{out}");
}

#[test]
fn cli_fase_check_completo_rc_zero() {
    let d = tmp("fase-check-completo");
    let root = d.to_string_lossy().into_owned();
    for p in CANONICAL {
        skip(&d, "s", p, p, "teste").unwrap();
    }
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_eq!(rc, 0);
    assert!(out.contains("todas"), "{out}");
}

fn run_fase_check(args: &[&str]) -> (String, String, i32) {
    quiet_errlog();
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    run(&v)
}
#[test]
fn fase_com_passo_aberto_nao_conta_satisfeita() {
    let d = tmp("passo-aberto");
    let root = d.to_string_lossy().into_owned();
    skip_all_before(&d, "s", "fechar");
    begin(&d, "s", "verificar", "p1", true).unwrap();
    finish(&d, "s", "verificar", "p1").unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    let falta = missing(&d, "s");
    assert!(falta.contains(&"fechar".to_string()), "{falta:?}");
    let (_, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_ne!(rc, 0);
}

#[test]
fn fase_em_maiusculas_e_canonica() {
    let d = tmp("fase-maiusculas");
    let root = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "FECHAR",
        "--passo",
        "gates",
    ]);
    assert_ne!(rc, 0, "{err}");
    assert!(err.contains("fazer"), "{err}");
    skip_all_before(&d, "s", "fechar");
    let (_, err2, rc2) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "FECHAR",
        "--passo",
        "gates",
    ]);
    assert_eq!(rc2, 0, "{err2}");
    let (_, _, rc3) = run_journal(&[
        "fim",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "FECHAR",
        "--passo",
        "gates",
    ]);
    assert_eq!(rc3, 0);
    finish(&d, "s", "fechar", "pr").unwrap();
    let falta = missing(&d, "s");
    assert!(!falta.contains(&"fechar".to_string()), "{falta:?}");
}

#[test]
fn order_error_sugere_skip_sem_passo() {
    let d = tmp("order-msg");
    let err = order_error(&d, None, "s", "ship").unwrap();
    assert!(!err.contains("--passo"), "{err}");
}

#[test]
fn fase_com_passo_aberto_antes_de_fim_de_outro_falta() {
    let d = tmp("aberto-antes");
    let root = d.to_string_lossy().into_owned();
    skip_all_before(&d, "s", "fechar");
    begin(&d, "s", "verificar", "p1", true).unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    finish(&d, "s", "verificar", "p1").unwrap();
    let falta = missing(&d, "s");
    assert!(falta.contains(&"fechar".to_string()), "{falta:?}");
    let (_, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_ne!(rc, 0);
}

#[test]
fn freeform_mantem_caixa_original() {
    let d = tmp("freeform-caixa");
    begin(&d, "s", "MinhaFase", "p1", true).unwrap();
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["fase"], "MinhaFase");
}

#[test]
fn journal_with_the_five_old_names_satisfies_the_three_phases() {
    let d = tmp("old-names");
    let root = d.to_string_lossy().into_owned();
    for (phase, step) in [
        ("entender", "dr"),
        ("plano", "dp"),
        ("fazer", "da"),
        ("verificar", "gates"),
        ("ship", "pr"),
    ] {
        begin(&d, "s", phase, step, true).unwrap();
        finish(&d, "s", phase, step).unwrap();
    }
    assert_eq!(CANONICAL, ["preparar", "fazer", "fechar"]);
    assert_eq!(REQUIRED, ["fazer", "fechar"]);
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn fechar_needs_both_the_gate_and_the_delivery() {
    for only in [
        ("verificar", "gates"),
        ("ship", "pr"),
        ("fechar", "gates"),
        ("fechar", "pr"),
    ] {
        let d = tmp("half-close");
        skip(&d, "s", "fazer", "fazer", "t").unwrap();
        begin(&d, "s", only.0, only.1, true).unwrap();
        finish(&d, "s", only.0, only.1).unwrap();
        assert_eq!(missing(&d, "s"), ["fechar"], "{only:?}");
    }
    let d = tmp("whole-skip");
    skip(&d, "s", "fazer", "fazer", "t").unwrap();
    skip(&d, "s", "fechar", "fechar", "t").unwrap();
    assert!(missing(&d, "s").is_empty());
}
