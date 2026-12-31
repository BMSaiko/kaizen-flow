#![cfg(test)]
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kf_orq::pane_backend::{Backend, BackendError, Result as BResult};
use kf_sp::panel_state as pe;
use kf_vault::cmd::handoff_pane::{Io, Res};
use kf_vault::cmd::pane_launch;
use kf_vault::cmd::sp_author as sa;

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("modelos.json"),
            r#"{"papeis":{"sp-autor":{"model":"m-teste","effort":"low"}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("proj-x-2026-11-11.md"),
            "---\nslug: proj-x-2026-11-11\n---\n# Super Prompt\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("semente.md"), "decisões").unwrap();
        Env { dir }
    }
    fn sp(&self) -> PathBuf {
        self.dir.path().join("proj-x-2026-11-11.md")
    }
    fn semente(&self) -> PathBuf {
        self.dir.path().join("semente.md")
    }
    fn models(&self) -> PathBuf {
        self.dir.path().join("modelos.json")
    }
    fn root(&self) -> PathBuf {
        self.dir.path().join("estado")
    }
    fn caixa(&self) -> PathBuf {
        self.dir.path().join("avisos")
    }
    fn cwd(&self) -> String {
        self.dir.path().to_string_lossy().into_owned()
    }
    fn sp_pair(&self, nome: &str) -> (PathBuf, PathBuf) {
        let sp = self.dir.path().join(format!("{nome}.md"));
        std::fs::write(&sp, format!("---\nslug: {nome}\n---\n# Super Prompt\n")).unwrap();
        let s = self.dir.path().join(format!("{nome}.semente"));
        std::fs::write(&s, "x").unwrap();
        (sp, s)
    }
}

#[derive(Default)]
struct Fake {
    opened: RefCell<Vec<(Vec<String>, String)>>,
    titles_map: RefCell<BTreeMap<String, String>>,
    sent: RefCell<Vec<(String, String)>>,
    closed: RefCell<Vec<String>>,
    send_ok: bool,
    close_fails: bool,
}

impl Fake {
    fn ok() -> Fake {
        Fake {
            send_ok: true,
            ..Fake::default()
        }
    }
    fn falha_envio() -> Fake {
        Fake::default()
    }
}

impl Backend for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn open(&self, cmd: &[String], cwd: &str, _: Option<&str>) -> BResult<String> {
        self.opened
            .borrow_mut()
            .push((cmd.to_vec(), cwd.to_string()));
        Ok("p1".into())
    }
    fn list(&self) -> BResult<BTreeMap<String, Option<String>>> {
        Ok(BTreeMap::new())
    }
    fn close(&self, id: &str) -> BResult<bool> {
        if self.close_fails {
            return Err(BackendError("backend morto".into()));
        }
        self.closed.borrow_mut().push(id.to_string());
        Ok(true)
    }
    fn screen(&self, _: &str) -> String {
        String::new()
    }
    fn send(&self, id: &str, text: &str) -> BResult<bool> {
        self.sent
            .borrow_mut()
            .push((id.to_string(), text.to_string()));
        Ok(self.send_ok)
    }
    fn title(&self, id: &str, text: &str) -> BResult<bool> {
        self.titles_map
            .borrow_mut()
            .insert(id.to_string(), text.to_string());
        Ok(true)
    }
    fn titles(&self) -> BTreeMap<String, String> {
        self.titles_map.borrow().clone()
    }
}

struct Wrap(Rc<Fake>);

impl Backend for Wrap {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn open(&self, cmd: &[String], cwd: &str, p: Option<&str>) -> BResult<String> {
        self.0.open(cmd, cwd, p)
    }
    fn list(&self) -> BResult<BTreeMap<String, Option<String>>> {
        self.0.list()
    }
    fn close(&self, id: &str) -> BResult<bool> {
        self.0.close(id)
    }
    fn screen(&self, id: &str) -> String {
        self.0.screen(id)
    }
    fn send(&self, id: &str, text: &str) -> BResult<bool> {
        self.0.send(id, text)
    }
    fn title(&self, id: &str, text: &str) -> BResult<bool> {
        self.0.title(id, text)
    }
    fn titles(&self) -> BTreeMap<String, String> {
        self.0.titles()
    }
}

struct FakeIo {
    screen: String,
}

impl Io for FakeIo {
    fn run(&mut self, _: &[String], _: &[(String, String)]) -> Res<String> {
        Ok(self.screen.clone())
    }
    fn sleep(&mut self, _: f64) {}
}

const LIVRE: &str = "❯ Opus · ctx";
const OCUPADO: &str = "✽ Spelunking… esc to interrupt";

fn io_livre() -> FakeIo {
    FakeIo {
        screen: LIVRE.into(),
    }
}

fn io_ocupado() -> FakeIo {
    FakeIo {
        screen: OCUPADO.into(),
    }
}

fn env_var(map: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let owned: Vec<(String, String)> = map
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    move |k: &str| owned.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone())
}

fn estado(e: &Env, k: &str) -> serde_json::Map<String, serde_json::Value> {
    let q = pe::find_queue(k, Some(&e.root())).unwrap();
    pe::read_sp_of(&q, k, Some(&e.root())).unwrap()
}

fn lancar(
    e: &Env,
    b: &Fake,
    origem: Option<(Option<String>, Option<String>)>,
) -> pane_launch::Launched {
    let mut io = io_livre();
    sa::lancar(
        &e.sp(),
        &e.semente(),
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        origem,
        &mut sa::Station {
            backend: b,
            root: Some(&e.root()),
            io: &mut io,
        },
    )
    .unwrap()
}

fn lancado(e: &Env) -> (Wrap, pane_launch::Launched) {
    let b = Wrap(Rc::new(Fake::ok()));
    b.0.titles_map
        .borrow_mut()
        .insert("7".into(), "michi proj".into());
    let res = lancar(e, &b.0, Some((Some("michi proj".into()), Some("7".into()))));
    b.0.sent.borrow_mut().clear();
    (b, res)
}

fn encher_teto(root: &Path) -> String {
    let q = pe::create_queue(Some("outra"), "sequencial", None, &[], Some(root), None).unwrap();
    for i in 0..pe::MAX_PARALLEL {
        let s = format!("s{i}");
        pe::register(&q, &s, Some(root), None, &vec![]).unwrap();
        assert!(pe::claim_slot(&s, Some(&q), Some(root), None, &vec![]).unwrap());
    }
    q
}

fn run_cli(e: &Env, fake: &Wrap, screen: Option<&str>, args: &[&str]) -> (i32, String, String) {
    let ctx = sa::Ctx {
        models: e.models(),
        root: Some(e.root()),
        caixa: Some(e.caixa()),
        cwd: e.cwd(),
        backend: Some(Box::new(Wrap(fake.0.clone()))),
        io: screen.map(|s| {
            Box::new(FakeIo {
                screen: s.to_string(),
            }) as Box<dyn Io>
        }),
    };
    let mut ctx = ctx;
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut o, mut er) = (String::new(), String::new());
    let rc = sa::execute(
        &argv,
        &mut ctx,
        &mut |l: String| {
            o.push_str(&l);
            o.push('\n');
        },
        &mut er,
    );
    (rc, o, er)
}

struct LogWrap {
    inner: Wrap,
    log: Rc<RefCell<Vec<String>>>,
}

impl Backend for LogWrap {
    fn name(&self) -> &'static str {
        self.inner.name()
    }
    fn open(&self, cmd: &[String], cwd: &str, p: Option<&str>) -> BResult<String> {
        self.log.borrow_mut().push(format!("abrir {cwd}"));
        self.inner.open(cmd, cwd, p)
    }
    fn list(&self) -> BResult<BTreeMap<String, Option<String>>> {
        self.inner.list()
    }
    fn close(&self, id: &str) -> BResult<bool> {
        self.inner.close(id)
    }
    fn screen(&self, id: &str) -> String {
        self.inner.screen(id)
    }
    fn send(&self, id: &str, text: &str) -> BResult<bool> {
        self.inner.send(id, text)
    }
    fn title(&self, id: &str, text: &str) -> BResult<bool> {
        self.inner.title(id, text)
    }
    fn titles(&self) -> BTreeMap<String, String> {
        self.inner.titles()
    }
}

#[test]
fn comando_titulo_chave() {
    let e = Env::new();
    assert_eq!(
        sa::comando(&e.models()).unwrap(),
        vec!["claude", "--model", "m-teste", "--effort", "low"]
    );
    assert_eq!(sa::titulo("x-2026"), "sp-autor x-2026");
    assert_eq!(sa::chave("x-2026"), "sp-autor-x-2026");
    assert_eq!(sa::slug_of(Path::new("a/b/proj-x.md")), "proj-x");
}

#[test]
fn prompt_numa_linha_com_consumo_estado_fechar() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|x| x.into_inner());
    let e = Env::new();
    let sp = e.sp();
    let sem = e.semente();
    let t = sa::prompt(sp.to_str().unwrap(), sem.to_str().unwrap());
    assert!(!t.contains('\n') && !t.contains("Agent"));
    assert!(t.contains(&format!("kf sp-autor --consume \"{}\"", sem.display())));
    assert!(t.contains("kf sp-estado sp-autor-proj-x-2026-11-11 done"));
    assert!(t.contains(sp.to_str().unwrap()));
    assert!(t.contains(&format!("git add \"{}\"", sp.display())));
    assert!(t.contains("git commit") && t.contains("git push"));
    assert!(!t.contains("git add -A &&") && !t.contains("git add . &&"));
    assert!(t.contains("sem fazer o trabalho do SP"));
    assert!(t.contains("sem abrir outros painéis"));
    assert!(t.contains("--fechar proj-x-2026-11-11 --atual"));
    assert!(!t.contains("kill-pane"));
    let i_add = t.find("git add").unwrap();
    let i_av = t.find("--avisar").unwrap();
    let i_est = t.find("kf sp-estado").unwrap();
    let i_f = t.find("--fechar").unwrap();
    assert!(i_add < i_av && i_av < i_est && i_est < i_f);
}

#[test]
fn prompt_sp_central_nao_manda_commitar() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|x| x.into_inner());
    let e = Env::new();
    let sp = e.sp();
    let sem = e.semente();
    let antes = std::env::var("KF_SP_ROOT").ok();
    std::env::set_var("KF_SP_ROOT", e.dir.path());
    let t = sa::prompt(sp.to_str().unwrap(), sem.to_str().unwrap());
    match antes {
        Some(v) => std::env::set_var("KF_SP_ROOT", v),
        None => std::env::remove_var("KF_SP_ROOT"),
    }
    assert!(!t.contains('\n'));
    assert!(!t.contains("git add") && !t.contains("git commit") && !t.contains("git push"));
    assert!(t.contains("fora de qualquer repo"));
    let i_av = t.find("--avisar").unwrap();
    let i_est = t.find("kf sp-estado").unwrap();
    let i_f = t.find("--fechar").unwrap();
    assert!(i_av < i_est && i_est < i_f);
}

#[test]
fn lancar_abre_painel_titulo_envia_e_regista() {
    let e = Env::new();
    let b = Fake::ok();
    let res = lancar(&e, &b, Some((None, None)));
    assert_eq!(res.state, "a-correr");
    let (cmd, cwd) = &b.opened.borrow()[0];
    assert_eq!(cmd[0], "claude");
    assert_eq!(cmd[2], "m-teste");
    assert_eq!(cwd, &e.cwd());
    assert_eq!(b.titles_map.borrow()["p1"], "sp-autor proj-x-2026-11-11");
    assert!(b.sent.borrow()[0].1.contains("kf sp-autor --consume"));
    let st = estado(&e, "sp-autor-proj-x-2026-11-11");
    assert_eq!(st["estado"], "a-correr");
    assert_eq!(st["pane"], "p1");
    assert_eq!(st["modelo"], "m-teste");
    assert!(e.semente().exists());
}

#[test]
fn lancar_reabre_um_painel_ja_terminado() {
    let e = Env::new();
    let b = Fake::ok();
    lancar(&e, &b, Some((None, None)));
    let k = "sp-autor-proj-x-2026-11-11";
    let fila = kf_vault::cmd::pane_launch::queue(Some(&e.root())).unwrap();
    pe::transition(
        k,
        &pe::Change {
            state: "done",
            msg: None,
            now: None,
            force_done: false,
            fields: &vec![],
        },
        Some(&fila),
        Some(&e.root()),
    )
    .unwrap();
    let res = lancar(&e, &b, Some((None, None)));
    assert_eq!(res.state, "a-correr");
    assert_eq!(b.opened.borrow().len(), 2);
    assert_eq!(estado(&e, k)["estado"], "a-correr");
}

#[test]
fn lancar_sem_vaga_fica_pendente() {
    let e = Env::new();
    encher_teto(&e.root());
    let b = Fake::ok();
    let res = lancar(&e, &b, Some((None, None)));
    assert_eq!(res.state, "pendente");
    assert!(b.opened.borrow().is_empty());
}

#[test]
fn lancar_envio_falha_fecha_e_liberta() {
    let e = Env::new();
    let b = Fake::falha_envio();
    let res = lancar(&e, &b, Some((None, None)));
    assert_eq!(res.state, "falhou");
    assert_eq!(*b.closed.borrow(), vec!["p1".to_string()]);
    assert_eq!(pe::free_slots(Some(&e.root())), pe::MAX_PARALLEL);
}

#[test]
fn lancar_semente_inexistente_falha_antes_de_abrir() {
    let e = Env::new();
    let b = Fake::ok();
    let mut io = io_livre();
    let r = sa::lancar(
        &e.sp(),
        &e.dir.path().join("nao.md"),
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        Some((None, None)),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
    );
    assert!(r.is_err() && r.unwrap_err().contains("semente inexistente"));
    assert!(b.opened.borrow().is_empty());
}

#[test]
fn ec_018_falha_mantem_semente_e_relanca() {
    let e = Env::new();
    let sem = e.semente();
    std::fs::write(&sem, "decisões por ler").unwrap();
    let falha = Fake::falha_envio();
    let r = lancar(&e, &falha, Some((None, None)));
    assert_eq!(r.state, "falhou");
    assert_eq!(std::fs::read_to_string(&sem).unwrap(), "decisões por ler");
    let ok = Fake::ok();
    let res = lancar(&e, &ok, Some((None, None)));
    assert_eq!(res.state, "a-correr");
    assert_eq!(ok.opened.borrow().len(), 1);
    assert!(ok.sent.borrow()[0].1.contains(sem.to_str().unwrap()));
}

#[test]
fn lancar_grava_origem_por_titulo() {
    let e = Env::new();
    let b = Fake::ok();
    b.titles_map
        .borrow_mut()
        .insert("7".into(), "michi proj".into());
    lancar(&e, &b, Some((Some("michi proj".into()), Some("7".into()))));
    let st = estado(&e, "sp-autor-proj-x-2026-11-11");
    assert_eq!(st["origem_titulo"], "michi proj");
    assert_eq!(st["origem_pane"], "7");
}

#[test]
fn origin_of_le_o_ambiente() {
    let b = Fake::ok();
    b.titles_map
        .borrow_mut()
        .insert("7".into(), "michi proj".into());
    assert_eq!(
        pane_launch::origin_of(&b, &env_var(&[("HERDR_PANE_ID", "7")])),
        (Some("michi proj".into()), Some("7".into()))
    );
    assert_eq!(
        pane_launch::origin_of(&b, &env_var(&[("TMUX_PANE", "7")])),
        (None, None)
    );
    assert_eq!(pane_launch::origin_of(&b, &env_var(&[])), (None, None));
    assert_eq!(
        pane_launch::origin_of(&b, &env_var(&[("HERDR_PANE_ID", "9")])),
        (None, Some("9".into()))
    );
}

#[test]
fn consume_imprime_e_apaga() {
    let e = Env::new();
    let sem = e.semente();
    let mut vistos = vec![];
    sa::consume(&sem, &mut |t| vistos.push(t)).unwrap();
    assert_eq!(vistos, vec!["decisões".to_string()]);
    assert!(!sem.exists());
}

#[test]
fn consume_inexistente_da_erro() {
    let e = Env::new();
    let r = sa::consume(&e.dir.path().join("nao.md"), &mut |_| {});
    assert!(r.is_err() && r.unwrap_err().contains("semente inexistente"));
}

const SLUG: &str = "proj-x-2026-11-11";

fn avisar_com(e: &Env, b: &Wrap, io: &mut FakeIo, sp: Option<&Path>) -> sa::ARes<String> {
    sa::avisar(
        SLUG,
        sp.map(|p| p.to_str().unwrap()),
        Some(&e.caixa()),
        &mut sa::Station {
            backend: b,
            root: Some(&e.root()),
            io,
        },
    )
}

#[test]
fn avisar_envia_uma_linha_ao_painel_certo() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    let mut io = io_livre();
    assert_eq!(
        avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(),
        "enviado"
    );
    let (pane, texto) = &b.0.sent.borrow()[0];
    assert_eq!(pane, "7");
    assert!(!texto.contains('\n'));
    assert_eq!(
        texto,
        &format!(
            "[sp-autor] SP {SLUG} preenchido: {}. Próximo: kf sp-resumo {SLUG} e aprovação (super-prompt §Gerar 3-5).",
            e.sp().display()
        )
    );
    assert_eq!(estado(&e, &sa::chave(SLUG))["aviso"], "enviado");
}

#[test]
fn avisar_resolve_pelo_titulo_se_o_pane_mudou() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    b.0.titles_map.borrow_mut().remove("7");
    b.0.titles_map
        .borrow_mut()
        .insert("12".into(), "michi proj".into());
    let mut io = io_livre();
    assert_eq!(
        avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(),
        "enviado"
    );
    assert_eq!(b.0.sent.borrow()[0].0, "12");
}

#[test]
fn avisar_pane_reaproveitado_com_outro_titulo_nao_envia() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    b.0.titles_map
        .borrow_mut()
        .insert("7".into(), "outra coisa".into());
    let mut io = io_livre();
    assert_eq!(
        avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(),
        "origem-ausente"
    );
    assert!(b.0.sent.borrow().is_empty());
    assert!(estado(&e, &sa::chave(SLUG))["aviso"]
        .as_str()
        .unwrap()
        .contains("origem ausente"));
}

#[test]
fn avisar_sem_origem_titulo_nao_envia() {
    let e = Env::new();
    let b = Wrap(Rc::new(Fake::ok()));
    lancar(&e, &b.0, Some((None, None)));
    b.0.sent.borrow_mut().clear();
    let mut io = io_livre();
    assert_eq!(avisar_com(&e, &b, &mut io, None).unwrap(), "origem-ausente");
    assert!(b.0.sent.borrow().is_empty());
}

#[test]
fn avisar_painel_morto_nao_envia() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    b.0.titles_map.borrow_mut().remove("7");
    let mut io = io_livre();
    assert_eq!(avisar_com(&e, &b, &mut io, None).unwrap(), "origem-ausente");
    assert!(b.0.sent.borrow().is_empty());
}

#[test]
fn avisar_nunca_envia_ao_proprio_painel() {
    let e = Env::new();
    let b = Wrap(Rc::new(Fake::ok()));
    b.0.titles_map
        .borrow_mut()
        .insert("7".into(), "michi proj".into());
    lancar(
        &e,
        &b.0,
        Some((Some(format!("sp-autor {SLUG}")), Some("p1".into()))),
    );
    b.0.sent.borrow_mut().clear();
    let mut io = io_livre();
    assert_eq!(
        avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(),
        "origem-ausente"
    );
    assert!(b.0.sent.borrow().is_empty());
}

#[test]
fn avisar_origem_ocupada_vai_para_a_caixa() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    let mut io = io_ocupado();
    assert_eq!(avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(), "caixa");
    assert!(b.0.sent.borrow().is_empty());
    assert_eq!(estado(&e, &sa::chave(SLUG))["aviso"], "caixa");
    let caixa = e.caixa();
    let msgs = kf_vault::cmd::notices_hook::recolher_em(Some("7"), Some(&caixa));
    assert_eq!(msgs.len(), 1);
    assert!(msgs[0].contains(SLUG));
    assert!(kf_vault::cmd::notices_hook::recolher_em(Some("7"), Some(&caixa)).is_empty());
}

#[test]
fn fechar_usa_o_pane_do_estado_e_avisa_a_origem() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    let mut io = io_livre();
    let got = sa::fechar(
        SLUG,
        sa::ROLE,
        false,
        Some(&e.caixa()),
        &env_var(&[]),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
    )
    .unwrap();
    assert_eq!(got.as_deref(), Some("p1"));
    assert_eq!(*b.0.closed.borrow(), vec!["p1".to_string()]);
    assert_eq!(b.0.sent.borrow()[0].0, "7");
    assert_eq!(estado(&e, &sa::chave(SLUG))["aviso"], "enviado");
}

#[test]
fn fechar_com_aviso_nao_repete() {
    let e = Env::new();
    let (b, _) = lancado(&e);
    let mut io = io_livre();
    assert_eq!(
        avisar_com(&e, &b, &mut io, Some(&e.sp())).unwrap(),
        "enviado"
    );
    b.0.sent.borrow_mut().clear();
    sa::fechar(
        SLUG,
        sa::ROLE,
        false,
        Some(&e.caixa()),
        &env_var(&[]),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
    )
    .unwrap();
    assert!(b.0.sent.borrow().is_empty());
}

#[test]
fn fechar_sem_estado_nao_fecha_nada() {
    let e = Env::new();
    let b = Fake::ok();
    let mut io = io_livre();
    assert!(sa::fechar(
        "nao-existe",
        sa::ROLE,
        false,
        Some(&e.caixa()),
        &env_var(&[("HERDR_PANE_ID", "w3:pX")]),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io
        }
    )
    .unwrap()
    .is_none());
    assert!(b.closed.borrow().is_empty());
}

#[test]
fn fechar_sem_estado_com_atual_fecha_o_atual() {
    let e = Env::new();
    let b = Fake::ok();
    let mut io = io_livre();
    let got = sa::fechar(
        "nao-existe",
        sa::ROLE,
        true,
        Some(&e.caixa()),
        &env_var(&[("HERDR_PANE_ID", "w3:pX")]),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
    )
    .unwrap();
    assert_eq!(got.as_deref(), Some("w3:pX"));
    assert_eq!(*b.closed.borrow(), vec!["w3:pX".to_string()]);
}

#[test]
fn fechar_erro_do_backend() {
    let e = Env::new();
    let b = Fake {
        close_fails: true,
        ..Fake::ok()
    };
    lancar(&e, &b, Some((None, None)));
    let mut io = io_livre();
    let r = sa::fechar(
        SLUG,
        sa::ROLE,
        false,
        Some(&e.caixa()),
        &env_var(&[]),
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
    );
    assert!(r.is_err() && r.unwrap_err().contains("backend morto"));
}

#[test]
fn manifesto_ignora_comentarios_e_valida() {
    let e = Env::new();
    let m = e.dir.path().join("m.txt");
    std::fs::write(&m, "# c\n\na.md | s1\nb.md|s2\n").unwrap();
    assert_eq!(
        sa::read_manifest(&m).unwrap(),
        vec![
            ("a.md".to_string(), "s1".to_string()),
            ("b.md".to_string(), "s2".to_string())
        ]
    );
    std::fs::write(&m, "so-sp\n").unwrap();
    let err = sa::read_manifest(&m).unwrap_err();
    assert!(err.contains("esperado `sp|semente`") && err.contains(":1"));
}

fn lote_par(e: &Env, nome: &str) -> (String, String) {
    let (sp, s) = e.sp_pair(nome);
    (
        sp.to_string_lossy().into_owned(),
        s.to_string_lossy().into_owned(),
    )
}

#[test]
fn lote_um_de_cada_vez_e_espera_pelo_fim() {
    let e = Env::new();
    let pares = vec![lote_par(&e, "a-2026"), lote_par(&e, "b-2026")];
    let b = Fake::ok();
    let root = e.root();
    let q = pane_launch::queue(Some(&root)).unwrap();
    let mut sleep = |_: f64| {
        for k in ["sp-autor-a-2026", "sp-autor-b-2026"] {
            if let Ok(st) = pe::read_sp_of(&q, k, Some(&root)) {
                if st["estado"] == "a-correr" {
                    let _ = pe::transition(
                        k,
                        &pe::Change {
                            state: "done",
                            msg: None,
                            now: None,
                            force_done: false,
                            fields: &vec![],
                        },
                        Some(&q),
                        Some(&root),
                    );
                }
            }
        }
    };
    let mut io = io_livre();
    let mut saidas = vec![];
    let res = sa::lote(
        &pares,
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        &mut sa::Station {
            backend: &b,
            root: Some(&root),
            io: &mut io,
        },
        &mut sa::Waiting {
            sleep: &mut sleep,
            out: &mut |l| saidas.push(l),
            interval: 1.0,
            limit: 3600,
        },
    )
    .unwrap();
    assert_eq!(
        res,
        vec![
            ("a-2026".to_string(), "done".to_string()),
            ("b-2026".to_string(), "done".to_string())
        ]
    );
    assert_eq!(b.opened.borrow().len(), 2);
    let i_done = saidas
        .iter()
        .position(|x| x == "sp-autor-a-2026 · done")
        .unwrap();
    let i_b = saidas
        .iter()
        .position(|x| x.starts_with("sp-autor-b-2026 · a-correr"))
        .unwrap();
    assert!(i_done < i_b);
}

#[test]
fn lote_painel_falhado_nao_para_o_lote() {
    let e = Env::new();
    let pares = vec![lote_par(&e, "a-2026"), lote_par(&e, "b-2026")];
    let b = Fake::falha_envio();
    let mut io = io_livre();
    let res = sa::lote(
        &pares,
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
        &mut sa::Waiting {
            sleep: &mut |_| {},
            out: &mut |_| {},
            interval: 1.0,
            limit: 3600,
        },
    )
    .unwrap();
    assert_eq!(
        res.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(),
        vec!["falhou", "falhou"]
    );
}

#[test]
fn lote_tempo_esgotado() {
    let e = Env::new();
    let pares = vec![lote_par(&e, "a-2026")];
    let b = Fake::ok();
    let mut io = io_livre();
    let res = sa::lote(
        &pares,
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        &mut sa::Station {
            backend: &b,
            root: Some(&e.root()),
            io: &mut io,
        },
        &mut sa::Waiting {
            sleep: &mut |_| {},
            out: &mut |_| {},
            interval: 10.0,
            limit: 20,
        },
    )
    .unwrap();
    assert_eq!(
        res,
        vec![("a-2026".to_string(), "tempo-esgotado".to_string())]
    );
}

#[test]
fn lote_sem_vaga_volta_a_tentar_ate_lancar() {
    let e = Env::new();
    let root = e.root();
    let q_outra = encher_teto(&root);
    let q = pane_launch::queue(Some(&root)).unwrap();
    let pares = vec![lote_par(&e, "a-2026")];
    let b = Fake::ok();
    let mut io = io_livre();
    let mut esperas = vec![];
    let mut primeira = true;
    let mut sleep = |_: f64| {
        esperas.push(0.0);
        if primeira {
            primeira = false;
            let _ = pe::transition(
                "s0",
                &pe::Change {
                    state: "done",
                    msg: None,
                    now: None,
                    force_done: false,
                    fields: &vec![],
                },
                Some(&q_outra),
                Some(&root),
            );
        } else {
            let _ = pe::transition(
                "sp-autor-a-2026",
                &pe::Change {
                    state: "done",
                    msg: None,
                    now: None,
                    force_done: false,
                    fields: &vec![],
                },
                Some(&q),
                Some(&root),
            );
        }
    };
    let res = sa::lote(
        &pares,
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        &mut sa::Station {
            backend: &b,
            root: Some(&root),
            io: &mut io,
        },
        &mut sa::Waiting {
            sleep: &mut sleep,
            out: &mut |_| {},
            interval: 10.0,
            limit: 40,
        },
    )
    .unwrap();
    assert_eq!(res, vec![("a-2026".to_string(), "done".to_string())]);
    assert_eq!(esperas.len(), 2);
    assert_eq!(b.opened.borrow().len(), 1);
}

#[test]
fn lote_sem_vaga_desiste_no_max_espera() {
    let e = Env::new();
    let root = e.root();
    encher_teto(&root);
    let pares = vec![lote_par(&e, "a-2026")];
    let b = Fake::ok();
    let mut io = io_livre();
    let mut esperas = vec![];
    let res = sa::lote(
        &pares,
        &sa::Setup {
            models: &e.models(),
            cwd: &e.cwd(),
        },
        &mut sa::Station {
            backend: &b,
            root: Some(&root),
            io: &mut io,
        },
        &mut sa::Waiting {
            sleep: &mut |_: f64| esperas.push(0.0),
            out: &mut |l| assert!(l.contains("pendente")),
            interval: 10.0,
            limit: 20,
        },
    )
    .unwrap();
    assert_eq!(res, vec![("a-2026".to_string(), "pendente".to_string())]);
    assert_eq!(esperas.len(), 2);
}

#[test]
fn cli_consume_rc0_e_apaga() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let sem = e.semente();
    let (rc, out, _) = run_cli(&e, &f, None, &["--consume", sem.to_str().unwrap()]);
    assert_eq!(rc, 0);
    assert_eq!(out.trim(), "decisões");
    assert!(!sem.exists());
}

#[test]
fn cli_consume_inexistente_rc1() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, _, er) = run_cli(
        &e,
        &f,
        None,
        &["--consume", e.dir.path().join("nao.md").to_str().unwrap()],
    );
    assert_eq!(rc, 1);
    assert!(er.contains("erro: semente inexistente"));
}

#[test]
fn cli_lancar_rc0_rc2_rc1() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let sp = e.sp();
    let sem = e.semente();
    let (rc, out, _) = run_cli(
        &e,
        &f,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            &e.cwd(),
        ],
    );
    assert_eq!(rc, 0);
    assert_eq!(
        out.trim(),
        "sp-autor-proj-x-2026-11-11 · a-correr · m-teste"
    );

    let f2 = Wrap(Rc::new(Fake::falha_envio()));
    let (rc, out, _) = run_cli(
        &e,
        &f2,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            &e.cwd(),
        ],
    );
    assert_eq!(rc, 1);
    assert!(out.contains("falhou"));

    encher_teto(&e.root());
    let f3 = Wrap(Rc::new(Fake::ok()));
    let (rc, out, _) = run_cli(
        &e,
        &f3,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            &e.cwd(),
        ],
    );
    assert_eq!(rc, 2);
    assert!(out.contains("pendente"));
    assert!(f3.0.opened.borrow().is_empty());
}

#[test]
fn cli_sp_inexistente_sem_semente_e_args_ruins() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let sem = e.semente();
    let (rc, _, er) = run_cli(
        &e,
        &f,
        None,
        &[
            "--sp",
            e.dir.path().join("nao.md").to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
        ],
    );
    assert_eq!(rc, 1);
    assert!(er.contains("erro: SP inexistente"));

    let (rc, _, er) = run_cli(&e, &f, None, &["--sp", e.sp().to_str().unwrap()]);
    assert_eq!(rc, 2);
    assert!(er.contains("indicar --sp e --semente"));

    assert_eq!(run_cli(&e, &f, None, &["--zz"]).0, 2);
}

#[test]
fn cli_dry_run_nao_abre() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let sp = e.sp();
    let sem = e.semente();
    let (rc, out, _) = run_cli(
        &e,
        &f,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            "/x",
            "--dry-run",
        ],
    );
    assert_eq!(rc, 0);
    assert!(
        out.starts_with("sp-autor proj-x-2026-11-11 · claude --model m-teste --effort low · /x\n")
    );
    assert!(out.contains("--consume") && out.contains("--avisar"));
    assert!(f.0.opened.borrow().is_empty());
}

#[test]
fn cli_modelos_inexistente_rc1() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, _, er) = run_cli(
        &e,
        &f,
        None,
        &[
            "--sp",
            e.sp().to_str().unwrap(),
            "--semente",
            e.semente().to_str().unwrap(),
            "--modelos",
            e.dir.path().join("nao.json").to_str().unwrap(),
            "--dry-run",
        ],
    );
    assert_eq!(rc, 1);
    assert!(er.starts_with("erro:"));
}

#[test]
fn cli_avisar_sem_estado_rc0_e_so_stderr() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, out, er) = run_cli(&e, &f, None, &["--avisar", "slug-sem-estado"]);
    assert_eq!(rc, 0);
    assert!(out.is_empty());
    assert!(er.contains("aviso falhou (ignorado)"));
}

#[test]
fn cli_fechar_nada_papel_e_backend_morto() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, out, _) = run_cli(&e, &f, None, &["--fechar", "slug-sem-estado"]);
    assert_eq!(rc, 0);
    assert_eq!(out.trim(), "sp-autor-slug-sem-estado · fechar · nada");
    assert!(f.0.closed.borrow().is_empty());

    let (rc, out, _) = run_cli(&e, &f, None, &["--fechar", "x", "--papel", "revisor"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("revisor-x · fechar"));

    let f2 = Wrap(Rc::new(Fake {
        close_fails: true,
        ..Fake::ok()
    }));
    let sp = e.sp();
    let sem = e.semente();
    run_cli(
        &e,
        &f2,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            &e.cwd(),
        ],
    );
    let (rc, _, er) = run_cli(&e, &f2, Some(LIVRE), &["--fechar", SLUG]);
    assert_eq!(rc, 1);
    assert!(er.contains("erro a fechar") && er.contains("backend morto"));
}

#[test]
fn cli_fechar_depois_de_lancar_fecha_o_pane() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let sp = e.sp();
    let sem = e.semente();
    run_cli(
        &e,
        &f,
        None,
        &[
            "--sp",
            sp.to_str().unwrap(),
            "--semente",
            sem.to_str().unwrap(),
            "--cwd",
            &e.cwd(),
        ],
    );
    let (rc, out, _) = run_cli(&e, &f, Some(LIVRE), &["--fechar", SLUG]);
    assert_eq!(rc, 0);
    assert_eq!(out.trim(), "sp-autor-proj-x-2026-11-11 · fechar · p1");
    assert_eq!(*f.0.closed.borrow(), vec!["p1".to_string()]);
}

#[test]
fn cli_lote_dry_run_e_manifesto_invalido() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let m = e.dir.path().join("m.txt");
    let sem = e.semente();
    std::fs::write(
        &m,
        format!(
            "a-1.md|{}\n\n# x\nb-2.md|{}\n",
            sem.display(),
            sem.display()
        ),
    )
    .unwrap();
    let (rc, out, _) = run_cli(&e, &f, None, &["--lote", m.to_str().unwrap(), "--dry-run"]);
    assert_eq!(rc, 0);
    let linhas: Vec<&str> = out.lines().collect();
    assert_eq!(linhas, vec!["1. sp-autor a-1", "2. sp-autor b-2"]);
    assert!(f.0.opened.borrow().is_empty());

    std::fs::write(&m, "# c\nsem-separador\n").unwrap();
    let (rc, _, er) = run_cli(&e, &f, None, &["--lote", m.to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(er.contains("esperado `sp|semente`"));
}

#[test]
fn cli_lote_emite_cada_linha_antes_de_lancar_o_seguinte() {
    let e = Env::new();
    let (sp_a, sem_a) = e.sp_pair("a-2026");
    let (sp_b, sem_b) = e.sp_pair("b-2026");
    let m = e.dir.path().join("m.txt");
    std::fs::write(
        &m,
        format!(
            "{}|{}\n{}|{}\n",
            sp_a.display(),
            sem_a.display(),
            sp_b.display(),
            sem_b.display()
        ),
    )
    .unwrap();
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let backend = LogWrap {
        inner: Wrap(Rc::new(Fake::ok())),
        log: Rc::clone(&log),
    };
    let io = io_livre();
    let mut ctx = sa::Ctx {
        models: e.models(),
        root: Some(e.root()),
        caixa: Some(e.caixa()),
        cwd: e.cwd(),
        backend: Some(Box::new(backend)),
        io: Some(Box::new(io)),
    };
    let argv: Vec<String> = ["--lote", m.to_str().unwrap(), "--max-espera", "0"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut er = String::new();
    let rc = sa::execute(
        &argv,
        &mut ctx,
        &mut |l: String| log.borrow_mut().push(l),
        &mut er,
    );
    assert_eq!(rc, 1);
    let log = log.borrow();
    assert_eq!(
        *log,
        vec![
            format!("abrir {}", e.cwd()),
            "sp-autor-a-2026 · a-correr".to_string(),
            "sp-autor-a-2026 · tempo-esgotado".to_string(),
            format!("abrir {}", e.cwd()),
            "sp-autor-b-2026 · a-correr".to_string(),
            "sp-autor-b-2026 · tempo-esgotado".to_string(),
        ]
    );
}

#[test]
fn cwd_defito_e_a_raiz_do_vault_e_nao_o_current_dir() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join(".claude")).unwrap();
    std::fs::write(vault.join("AGENTS.md"), "# x\n").unwrap();
    let lock = ENV_LOCK.lock().unwrap();
    std::env::set_var("KF_ROOT", &vault);
    let raiz = kf_vault::root::vault_root();
    std::env::remove_var("KF_ROOT");
    drop(lock);
    assert_eq!(raiz, vault);
    let ctx = sa::ctx_padrao(&raiz);
    assert_eq!(Path::new(&ctx.cwd), vault);
    assert_ne!(ctx.cwd, std::env::current_dir().unwrap().to_string_lossy());
}

#[test]
fn cli_max_espera_negativo_rc2() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, _, er) = run_cli(&e, &f, None, &["--lote", "m.txt", "--max-espera", "-1"]);
    assert_eq!(rc, 2);
    assert!(er.contains("max-espera"));
}

#[test]
fn cli_lote_tempo_esgotado_rc1() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (sp, s) = e.sp_pair("a-2026");
    let m = e.dir.path().join("m.txt");
    std::fs::write(&m, format!("{}|{}\n", sp.display(), s.display())).unwrap();
    let (rc, out, _) = run_cli(
        &e,
        &f,
        Some(LIVRE),
        &["--lote", m.to_str().unwrap(), "--max-espera", "0"],
    );
    assert_eq!(rc, 1);
    assert_eq!(
        out,
        "sp-autor-a-2026 · a-correr\nsp-autor-a-2026 · tempo-esgotado\n"
    );
}

#[test]
fn cli_fechar_sem_estado_nao_fecha_nada() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, out, er) = run_cli(&e, &f, None, &["--fechar", "proj-x-2026-11-11"]);
    assert_eq!(rc, 0, "{er}");
    assert_eq!(out, "sp-autor-proj-x-2026-11-11 · fechar · nada\n");
}

#[test]
fn cli_avisar_slug_desconhecido_falha_sem_bloquear() {
    let e = Env::new();
    let f = Wrap(Rc::new(Fake::ok()));
    let (rc, out, er) = run_cli(
        &e,
        &f,
        Some(LIVRE),
        &["--avisar", "proj-x-2026-11-11", "--sem-aviso-janela"],
    );
    assert_eq!((rc, out.as_str()), (0, ""), "{er}");
    assert!(
        er.starts_with("aviso falhou (ignorado): slug desconhecido"),
        "{er}"
    );
}
