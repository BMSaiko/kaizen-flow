use kf_sp::fases::{required_for, run, missing, order_error, CANONICAL};
use kf_sp::sp_journal::{begin, finish, paths, reverted, skip};
use std::path::{Path, PathBuf};

struct Tmp(PathBuf);

impl std::ops::Deref for Tmp {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<Path> for Tmp {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("kf-fases-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn skip_all_before(d: &Tmp, slug: &str, fase: &str) {
    let idx = CANONICAL.iter().position(|p| *p == fase).unwrap();
    for p in required_for("default") {
        let pi = CANONICAL.iter().position(|q| *q == p).unwrap();
        if pi < idx {
            skip(d, slug, p, "p0", "teste").unwrap();
        }
    }
}

#[test]
fn nivel_simples_exige_conjunto_reduzido() {
    let req = required_for("simples");
    assert!(!req.contains(&"dr"));
    assert!(!req.contains(&"grill"));
    assert!(req.contains(&"dp"));
    assert!(req.contains(&"commit"));
    assert_eq!(req.len(), CANONICAL.len() - 2);
}

#[test]
fn nivel_default_complexo_critico_exigem_sequencia_completa() {
    for nivel in ["default", "complexo", "critico", "desconhecido", ""] {
        assert_eq!(required_for(nivel), CANONICAL, "nivel {nivel}");
    }
}

#[test]
fn missing_lista_fases_sem_fim_nem_skip() {
    let d = tmp("missing");
    begin(&d, "s", "dr", "p1", true).unwrap();
    finish(&d, "s", "dr", "p1").unwrap();
    skip(&d, "s", "grill", "p1", "teste").unwrap();
    let falta = missing(&d, "s", "default");
    assert_eq!(falta[0], "dp");
    assert!(!falta.contains(&"dr".to_string()));
    assert!(!falta.contains(&"grill".to_string()));
    assert_eq!(falta.len(), CANONICAL.len() - 2);
}

#[test]
fn missing_sem_journal_devolve_tudo() {
    let d = tmp("sem-journal");
    assert_eq!(missing(&d, "s", "default"), CANONICAL.to_vec());
}

#[test]
fn missing_simples_ignora_dr_e_grill() {
    let d = tmp("missing-simples");
    skip(&d, "s", "dp", "p1", "teste").unwrap();
    let falta = missing(&d, "s", "simples");
    assert!(!falta.contains(&"dr".to_string()));
    assert!(!falta.contains(&"grill".to_string()));
    assert!(falta.contains(&"da".to_string()));
    assert_eq!(falta.len(), CANONICAL.len() - 3);
}

#[test]
fn begin_recusa_se_fase_obrigatoria_anterior_esta_em_falta() {
    let d = tmp("ordem-recusa");
    let err = begin(&d, "s", "da", "p1", true).unwrap_err();
    assert!(err.contains("dr"), "mensagem nomeia a fase em falta: {err}");
    assert!(err.contains("kf sp-journal skip"), "mensagem sugere o comando: {err}");
}

#[test]
fn begin_ok_quando_fases_anteriores_foram_saltadas() {
    let d = tmp("ordem-skip");
    skip_all_before(&d, "s", "da");
    begin(&d, "s", "da", "p1", true).unwrap();
}

#[test]
fn begin_ok_quando_fases_anteriores_foram_feitas() {
    let d = tmp("ordem-fim");
    for p in ["dr", "grill", "dp"] {
        begin(&d, "s", p, "p1", true).unwrap();
        finish(&d, "s", p, "p1").unwrap();
    }
    begin(&d, "s", "da", "p1", true).unwrap();
}

#[test]
fn begin_recusa_mesmo_com_fase_anterior_aberta_sem_fim() {
    let d = tmp("ordem-aberta");
    skip(&d, "s", "dr", "p1", "teste").unwrap();
    skip(&d, "s", "grill", "p1", "teste").unwrap();
    begin(&d, "s", "dp", "p1", true).unwrap();
    let err = begin(&d, "s", "da", "p1", true).unwrap_err();
    assert!(err.contains("dp"), "{err}");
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
    skip(&d, "s", "dr", "p1", "decisão do BMS").unwrap();
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["evento"], "skip");
    assert_eq!(line["motivo"], "decisão do BMS");
    assert_eq!(line["fase"], "dr");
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
        "dr",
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
        "dr",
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

fn run_journal(args: &[&str]) -> (String, String, i32) {
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    kf_sp::sp_journal::run(&v)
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
        "dr",
        "--motivo",
        "teste",
    ]);
    assert_eq!(rc, 0, "{err}");
    let raw = std::fs::read_to_string(paths(&d, "s").1).unwrap();
    let line: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
    assert_eq!(line["evento"], "skip");
    assert_eq!(line["passo"], "dr");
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
        "dp",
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
        "dp",
        "--passo",
        "p1",
    ]);
    assert_ne!(rc2, 0, "sem --sp o michi é default e dp exige dr/grill");
    assert!(err2.contains("dr"), "{err2}");
}

#[test]
fn revertido_anula_fim_para_missing_e_ordem() {
    let d = tmp("revertido-anula");
    begin(&d, "s", "dr", "p1", true).unwrap();
    finish(&d, "s", "dr", "p1").unwrap();
    reverted(&d, "s", "dr", "p1").unwrap();
    assert!(
        missing(&d, "s", "default").contains(&"dr".to_string()),
        "fase revertida volta a faltar"
    );
    let err = order_error(&d, "s", "default", "grill", "p1").unwrap();
    assert!(err.contains("dr"), "{err}");
    skip(&d, "s", "dr", "p1", "refeito").unwrap();
    assert!(!missing(&d, "s", "default").contains(&"dr".to_string()));
}

#[test]
fn cli_fase_check_incompleto_rc_nao_zero() {
    let d = tmp("fase-check-incompleto");
    let root = d.to_string_lossy().into_owned();
    skip(&d, "s", "dr", "p1", "teste").unwrap();
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_ne!(rc, 0);
    assert!(!out.contains("dr"));
    assert!(out.contains("grill"), "lista as fases em falta: {out}");
}

#[test]
fn cli_fase_check_completo_rc_zero() {
    let d = tmp("fase-check-completo");
    let root = d.to_string_lossy().into_owned();
    for p in CANONICAL {
        skip(&d, "s", p, "p1", "teste").unwrap();
    }
    let (out, _, rc) = run_fase_check(&["--slug", "s", "--raiz", root.as_str()]);
    assert_eq!(rc, 0);
    assert!(out.contains("todas"), "{out}");
}

fn run_fase_check(args: &[&str]) -> (String, String, i32) {
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    run(&v)
}