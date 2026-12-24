use kf_sp::phases::{escalao_de_texto, missing, order_error, required_for, run, CANONICAL};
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
    for p in required_for("grande") {
        let pi = CANONICAL.iter().position(|q| *q == p).unwrap();
        if pi < idx {
            skip(d, slug, p, p, "teste").unwrap();
        }
    }
}

#[test]
fn escalao_pequena_exige_conjunto_reduzido() {
    let req = required_for("pequena");
    assert!(!req.contains(&"entender"));
    assert!(!req.contains(&"plano"));
    assert!(req.contains(&"fazer"));
    assert!(req.contains(&"verificar"));
    assert!(req.contains(&"ship"));
    assert_eq!(req.len(), CANONICAL.len() - 2);
}

#[test]
fn escalao_grande_ou_desconhecido_exige_sequencia_completa() {
    for tier in ["grande", "desconhecido", ""] {
        assert_eq!(required_for(tier), CANONICAL, "escalão {tier}");
    }
}

#[test]
fn missing_lista_fases_sem_fim_nem_skip() {
    let d = tmp("missing");
    begin(&d, "s", "entender", "p1", true).unwrap();
    finish(&d, "s", "entender", "p1").unwrap();
    skip(&d, "s", "plano", "p1", "teste").unwrap();
    let falta = missing(&d, "s", "grande");
    assert_eq!(falta[0], "fazer");
    assert!(!falta.contains(&"entender".to_string()));
    assert!(!falta.contains(&"plano".to_string()));
    assert_eq!(falta.len(), CANONICAL.len() - 2);
}

#[test]
fn missing_sem_journal_devolve_tudo() {
    let d = tmp("sem-journal");
    assert_eq!(missing(&d, "s", "grande"), CANONICAL);
    assert_eq!(missing(&d, "s", "media"), required_for("media"));
    assert_eq!(missing(&d, "s", "pequena"), required_for("pequena"));
}

#[test]
fn missing_pequena_ignora_entender_e_plano() {
    let d = tmp("missing-pequena");
    skip(&d, "s", "fazer", "p1", "teste").unwrap();
    let falta = missing(&d, "s", "pequena");
    assert!(!falta.contains(&"entender".to_string()));
    assert!(!falta.contains(&"plano".to_string()));
    assert!(falta.contains(&"verificar".to_string()));
    assert_eq!(falta.len(), CANONICAL.len() - 3);
}

#[test]
fn begin_recusa_se_fase_obrigatoria_anterior_esta_em_falta() {
    let d = tmp("ordem-recusa");
    let err = begin(&d, "s", "verificar", "p1", true).unwrap_err();
    assert!(
        err.contains("entender"),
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
    skip_all_before(&d, "s", "verificar");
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
    skip(&d, "s", "entender", "p1", "teste").unwrap();
    skip(&d, "s", "plano", "p1", "teste").unwrap();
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
    skip(&cd, "s", "entender", "p1", "teste").unwrap();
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
        "plano",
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
        "plano",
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
fn cli_inicio_simples_com_sp_injetavel_rc_zero() {
    let d = tmp("cli-inicio-simples");
    let root = d.to_string_lossy().into_owned();
    let sp_file = d.join("sp-simples.md");
    std::fs::write(&sp_file, "---\nslug: s\nmichi_modelo: simples\n---\n").unwrap();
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
    let (_, err2, rc2) = run_journal(&[
        "inicio",
        "--slug",
        "s-def",
        "--raiz",
        root.as_str(),
        "--fase",
        "fazer",
        "--passo",
        "p1",
    ]);
    assert_ne!(rc2, 0, "sem --sp o michi é default e dp exige dr/grill");
    assert!(err2.contains("entender"), "{err2}");
}

#[test]
fn revertido_anula_fim_para_missing_e_ordem() {
    let d = tmp("revertido-anula");
    begin(&d, "s", "entender", "p1", true).unwrap();
    finish(&d, "s", "entender", "p1").unwrap();
    reverted(&d, "s", "entender", "p1").unwrap();
    assert!(
        missing(&d, "s", "grande").contains(&"entender".to_string()),
        "fase revertida volta a faltar"
    );
    let err = order_error(&d, None, "s", "default", "plano").unwrap();
    assert!(err.contains("entender"), "{err}");
    skip(&d, "s", "entender", "p1", "refeito").unwrap();
    assert!(!missing(&d, "s", "grande").contains(&"entender".to_string()));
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

    skip(&wt, "proj-x-2026-12-14", "entender", "p1", "teste").unwrap();
    let root_main = d.to_string_lossy().into_owned();
    let (_, err, rc) = run_journal(&[
        "inicio",
        "--slug",
        "proj-x-2026-12-14",
        "--raiz",
        root_main.as_str(),
        "--fase",
        "plano",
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
        !out.contains("entender"),
        "fase-check concorda com inicio: {out}"
    );
    assert_ne!(rc2, 0);

    skip(&d, "proj-y-2026-12-14", "entender", "p1", "teste").unwrap();
    let root_wt = wt2.to_string_lossy().into_owned();
    let (_, err2, rc3) = run_journal(&[
        "inicio",
        "--slug",
        "proj-y-2026-12-14",
        "--raiz",
        root_wt.as_str(),
        "--fase",
        "plano",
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
    skip_all_before(&d, "s", "verificar");
    begin(&d, "s", "verificar", "gates", true).unwrap();
    finish(&d, "s", "verificar", "gates").unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    reverted(&d, "s", "verificar", "p2").unwrap();
    assert!(
        !missing(&d, "s", "pequena").contains(&"verificar".to_string()),
        "da satisfeita pelo passo p1 mesmo com p2 revertido"
    );
}

#[test]
fn begin_independente_da_pasta_central() {
    let d = tmp("begin-indep");
    let central = d.join("central");
    std::fs::create_dir_all(central.join("proj/Doing")).unwrap();
    std::fs::write(
        central.join("proj/Doing/s-indep.md"),
        "---\nslug: s-indep\nmichi_modelo: simples\n---\n",
    )
    .unwrap();
    std::env::set_var("KF_SP_ROOT", &central);
    begin(&d, "s-indep", "fazer", "p1", true)
        .expect("simples da central: dp sem dr/grill anteriores");
    let vazio = d.join("vazio");
    std::fs::create_dir_all(&vazio).unwrap();
    std::env::set_var("KF_SP_ROOT", &vazio);
    let err = begin(&d, "s", "verificar", "p1", true).unwrap_err();
    assert!(
        err.contains("entender"),
        "root vazia: default exige dr: {err}"
    );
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
fn escalao_de_texto_ignora_aspas_maiusculas_e_indentacao() {
    let tier = |line: &str| escalao_de_texto(&format!("---\n{line}\n---\n"));
    assert_eq!(tier("michi_modelo: \"simples\""), "pequena");
    assert_eq!(tier("michi_modelo: 'Simples'"), "pequena");
    assert_eq!(tier("michi_modelo: SIMPLES"), "pequena");
    assert_eq!(tier("  michi_modelo: simples"), "pequena");
    assert_eq!(tier("escalao: \"media\""), "media");
    assert_eq!(tier("escalao: 'Media'"), "media");
    assert_eq!(tier("escalao: MEDIA"), "media");
    assert_eq!(tier("  escalao: media"), "media");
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
    skip(&d, "s", "entender", "p1", "teste").unwrap();
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_ne!(rc, 0);
    assert!(!out.contains("entender"));
    assert!(out.contains("plano"), "lista as fases em falta: {out}");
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
    skip_all_before(&d, "s", "verificar");
    begin(&d, "s", "verificar", "p1", true).unwrap();
    finish(&d, "s", "verificar", "p1").unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    let falta = missing(&d, "s", "grande");
    assert!(falta.contains(&"verificar".to_string()), "{falta:?}");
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
        "VERIFICAR",
        "--passo",
        "gates",
    ]);
    assert_ne!(rc, 0, "{err}");
    assert!(err.contains("entender"), "{err}");
    skip_all_before(&d, "s", "verificar");
    let (_, err2, rc2) = run_journal(&[
        "inicio",
        "--slug",
        "s",
        "--raiz",
        root.as_str(),
        "--fase",
        "VERIFICAR",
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
        "VERIFICAR",
        "--passo",
        "gates",
    ]);
    assert_eq!(rc3, 0);
    let falta = missing(&d, "s", "pequena");
    assert!(!falta.contains(&"verificar".to_string()), "{falta:?}");
}

#[test]
fn order_error_sugere_skip_sem_passo() {
    let d = tmp("order-msg");
    let err = order_error(&d, None, "s", "default", "plano").unwrap();
    assert!(!err.contains("--passo"), "{err}");
}

#[test]
fn fase_com_passo_aberto_antes_de_fim_de_outro_falta() {
    let d = tmp("aberto-antes");
    let root = d.to_string_lossy().into_owned();
    skip_all_before(&d, "s", "verificar");
    begin(&d, "s", "verificar", "p1", true).unwrap();
    begin(&d, "s", "verificar", "p2", true).unwrap();
    finish(&d, "s", "verificar", "p1").unwrap();
    let falta = missing(&d, "s", "grande");
    assert!(falta.contains(&"verificar".to_string()), "{falta:?}");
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
