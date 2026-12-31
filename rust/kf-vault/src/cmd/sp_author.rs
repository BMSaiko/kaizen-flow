use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use serde_json::Value;

use super::handoff_pane::{pane_busy, read_screen, Io, RealIo};
use super::notices_hook;
use super::pane_launch::{self, Launched, Request};
use kf_orq::pane_backend::{self, Backend};
use kf_sp::panel_state as pe;

pub type ARes<T> = Result<T, String>;

struct Nulo;

impl Backend for Nulo {
    fn name(&self) -> &'static str {
        "nenhum"
    }
    fn interactive(&self) -> bool {
        false
    }
    fn open(&self, _: &[String], _: &str, _: Option<&str>) -> pane_backend::Result<String> {
        Err(pane_backend::BackendError("backend indisponível".into()))
    }
    fn list(&self) -> pane_backend::Result<std::collections::BTreeMap<String, Option<String>>> {
        Ok(Default::default())
    }
    fn close(&self, _: &str) -> pane_backend::Result<bool> {
        Err(pane_backend::BackendError("backend indisponível".into()))
    }
    fn screen(&self, _: &str) -> String {
        String::new()
    }
}

pub const ROLE: &str = "sp-autor";
pub const INTERVALO: f64 = 20.0;
pub const MAX_ESPERA_PADRAO: i64 = 3600;
const TERMINAIS: [&str; 3] = ["done", "falhou", "bloqueado"];

pub struct Station<'a> {
    pub backend: &'a dyn Backend,
    pub root: Option<&'a Path>,
    pub io: &'a mut dyn Io,
}

pub struct Setup<'a> {
    pub models: &'a Path,
    pub cwd: &'a str,
}

pub struct Waiting<'a> {
    pub sleep: &'a mut dyn FnMut(f64),
    pub out: &'a mut dyn FnMut(String),
    pub interval: f64,
    pub limit: i64,
}

pub fn slug_of(sp: &Path) -> String {
    sp.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn chave(slug: &str) -> String {
    pane_launch::key(slug, ROLE)
}

pub fn titulo(slug: &str) -> String {
    pane_launch::title(slug, ROLE)
}

pub fn comando(models: &Path) -> ARes<Vec<String>> {
    let data = kf_modelos::load(models)?;
    let p = kf_modelos::papel(&data, ROLE)?;
    let effort = p.get("effort").and_then(Value::as_str).unwrap_or("medium");
    Ok(vec![
        "claude".into(),
        "--model".into(),
        p["model"].as_str().unwrap_or_default().to_string(),
        "--effort".into(),
        effort.to_string(),
    ])
}

pub fn prompt(sp: &str, semente: &str) -> String {
    let slug = slug_of(Path::new(sp));
    let k = chave(&slug);
    let central = Path::new(sp).starts_with(kf_sp::sp_resolve::sp_root());
    let guardar = if central {
        "O SP está na pasta central, fora de qualquer repo: não commites nem envies nada."
            .to_string()
    } else {
        format!("Depois commita e envia só o SP, em master e sem worktree: `git add \"{sp}\" && git commit -m 'vault: SP {slug}' && git push` (nunca `git add -A`; se o push falhar segue e regista-o no `--msg`).")
    };
    format!(
        "És o painel sp-autor de {slug}. Primeiro corre `kf sp-autor --consume \"{semente}\"` (semente: decisões e contexto; lida e apagada). Preenche as 8 secções de {sp} pela skill super-prompt §Gerar, sem fazer o trabalho do SP, sem abrir outros painéis. {guardar} No fim corre `kf sp-autor --avisar {slug} --sp \"{sp}\"` (avisa o painel que te lançou; se falhar segue) e depois `kf sp-estado {k} done --msg '<resumo numa linha>'` (ou bloqueado/falhou com o motivo) e fecha este painel com `kf sp-autor --fechar {slug} --atual` (backend ativo: herdr ou tmux; não uses /quit)."
    )
}

pub fn consume(path: &Path, out: &mut dyn FnMut(String)) -> ARes<()> {
    if !path.is_file() {
        return Err(format!("semente inexistente: {}", path.display()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    out(text);
    std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn linha(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn avisar(
    slug: &str,
    sp: Option<&str>,
    caixa: Option<&Path>,
    station: &mut Station,
) -> ARes<String> {
    let Station { backend, root, io } = station;
    let (backend, root) = (*backend, *root);
    let k = chave(slug);
    let fila = pe::find_queue(&k, root).map_err(|e| e.msg)?;
    let st = pe::read_sp_of(&fila, &k, root).map_err(|e| e.msg)?;
    let alvo = st
        .get("origem_titulo")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut destino: Option<String> = None;
    if !alvo.is_empty() {
        let proprio = st
            .get("pane")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let cand: Vec<String> = backend
            .titles()
            .into_iter()
            .filter(|(p, t)| t.as_str() == alvo && *p != proprio)
            .map(|(p, _)| p)
            .collect();
        let pista = st.get("origem_pane").and_then(Value::as_str);
        destino = pista
            .filter(|p| cand.iter().any(|c| c == *p))
            .map(String::from)
            .or_else(|| cand.into_iter().next());
    }
    let caminho = match sp {
        Some(s) => linha(s),
        None => format!("vault, SP {}", linha(slug)),
    };
    let msg = format!(
        "[sp-autor] SP {} preenchido: {}. Próximo: kf sp-resumo {} e aprovação (super-prompt §Gerar 3-5).",
        linha(slug),
        caminho,
        linha(slug)
    );
    let registar = |aviso: &str| {
        pe::register(
            &fila,
            &k,
            root,
            None,
            &vec![("aviso".into(), Some(aviso.to_string()))],
        )
        .map(|_| ())
        .map_err(|e| e.msg)
    };
    if let Some(d) = destino {
        let livre = !pane_busy(*io, backend.name(), &d).unwrap_or(true)
            && read_screen(*io, backend.name(), &d)
                .map(|s| notices_hook::livre(Some(&s)))
                .unwrap_or(false);
        if livre && backend.send(&d, &msg).unwrap_or(false) {
            registar("enviado")?;
            return Ok("enviado".into());
        }
        notices_hook::depositar(&d, &msg, caixa);
        registar("caixa")?;
        return Ok("caixa".into());
    }
    registar("aviso: origem ausente")?;
    Ok("origem-ausente".into())
}

pub fn fechar(
    slug: &str,
    rotulo: &str,
    atual: bool,
    caixa: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
    station: &mut Station,
) -> ARes<Option<String>> {
    let (backend, root) = (station.backend, station.root);
    let k = pane_launch::key(slug, rotulo);
    let st = pe::find_queue(&k, root)
        .and_then(|q| pe::read_sp_of(&q, &k, root))
        .ok();
    let pane = st
        .as_ref()
        .and_then(|sp| sp.get("pane").and_then(Value::as_str).map(String::from));
    if st.is_some() && rotulo == ROLE {
        let sem_aviso = st
            .as_ref()
            .and_then(|sp| sp.get("aviso").and_then(Value::as_str))
            .unwrap_or("")
            .is_empty();
        if sem_aviso {
            let _ = avisar(slug, None, caixa, station);
        }
    }
    let pane = match pane {
        Some(p) => Some(p),
        None if atual => pane_backend::current_pane(env).map(|(_, p)| p),
        None => None,
    };
    let Some(pane) = pane else { return Ok(None) };
    backend
        .close(&pane)
        .map_err(|e| format!("fechar {pane}: {e}"))?;
    Ok(Some(pane))
}

pub fn lancar(
    sp: &Path,
    semente: &Path,
    setup: &Setup,
    origem: Option<(Option<String>, Option<String>)>,
    station: &mut Station,
) -> ARes<Launched> {
    let Setup { models, cwd } = *setup;
    let Station { backend, root, io } = station;
    let (backend, root) = (*backend, *root);
    if !sp.is_file() {
        return Err(format!("SP inexistente: {}", sp.display()));
    }
    if !semente.is_file() {
        return Err(format!("semente inexistente: {}", semente.display()));
    }
    let cmd = comando(models)?;
    let slug = slug_of(sp);
    let text = prompt(&sp.to_string_lossy(), &semente.to_string_lossy());
    let origin = match origem {
        Some(o) => o,
        None => pane_launch::origin_of(backend, &|k| std::env::var(k).ok()),
    };
    let req = Request {
        slug: &slug,
        label: ROLE,
        cmd: &cmd,
        cwd,
        prompt: &text,
        root,
        origin,
    };
    pane_launch::launch(&req, backend, *io)
}

pub fn read_manifest(path: &Path) -> ARes<Vec<(String, String)>> {
    let texto = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut pares = Vec::new();
    for (i, crua) in texto.lines().enumerate() {
        let n = i + 1;
        let l = crua.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let invalido = match l.split_once('|') {
            Some((sp, semente)) => {
                let (sp, semente) = (sp.trim(), semente.trim());
                sp.is_empty() || semente.is_empty()
            }
            None => true,
        };
        if invalido {
            return Err(format!(
                "manifesto {}:{n}: esperado `sp|semente`",
                path.display()
            ));
        }
        let Some((sp, semente)) = l.split_once('|') else {
            continue;
        };
        pares.push((sp.trim().to_string(), semente.trim().to_string()));
    }
    Ok(pares)
}

pub fn lote(
    pares: &[(String, String)],
    setup: &Setup,
    station: &mut Station,
    waiting: &mut Waiting,
) -> ARes<Vec<(String, String)>> {
    let Waiting {
        sleep,
        out,
        interval,
        limit,
    } = waiting;
    let (intervalo, max_espera) = (*interval, *limit);
    let root = station.root;
    let mut res = Vec::new();
    for (sp, semente) in pares {
        let slug = slug_of(Path::new(sp));
        let k = chave(&slug);
        let mut espera = 0i64;
        let r = loop {
            let r = lancar(Path::new(sp), Path::new(semente), setup, None, station)?;
            if r.state != "pendente" {
                break r;
            }
            if espera >= max_espera {
                break r;
            }
            sleep(intervalo);
            espera += intervalo as i64;
        };
        let mut line = format!("{k} · {}", r.state);
        if let Some(m) = &r.msg {
            line.push_str(&format!(" · {m}"));
        }
        out(line);
        let mut estado_final = r.state;
        if estado_final == "a-correr" {
            let fila = pane_launch::queue(root)?;
            let mut esgotado = true;
            while espera < max_espera {
                estado_final = pe::read_sp_of(&fila, &k, root)
                    .map_err(|e| e.msg)?
                    .get("estado")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if TERMINAIS.contains(&estado_final.as_str()) {
                    esgotado = false;
                    break;
                }
                sleep(intervalo);
                espera += intervalo as i64;
            }
            if esgotado {
                estado_final = "tempo-esgotado".into();
            }
            out(format!("{k} · {estado_final}"));
        }
        res.push((slug, estado_final));
    }
    Ok(res)
}

pub fn aviso_janela(sp: &str) -> Option<String> {
    let texto = std::fs::read_to_string(sp).ok()?;
    let escopo = kf_sp::sp_janela::contar_escopo(&texto);
    let passos = kf_sp::sp_janela::contar_passos(&texto);
    let repo = kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from("."));
    let l = kf_sp::sp_tier::Limites::carregar(&repo);
    let m = kf_sp::sp_tier::metrica_estourada(escopo as i64, "baixo", 0.0, Some(passos), &l)?;
    let slug = slug_of(Path::new(sp));
    Some(format!(
        "aviso: SP grande para uma janela ({m}); divide em filhos: kf sp-new --project <projeto> --program {slug} --children {slug}-a,{slug}-b:{slug}-a\n"
    ))
}

#[derive(Debug, Default)]
pub struct Args {
    pub sp: Option<String>,
    pub semente: Option<String>,
    pub consume: Option<String>,
    pub avisar: Option<String>,
    pub fechar: Option<String>,
    pub atual: bool,
    pub papel: String,
    pub cwd: Option<String>,
    pub backend: String,
    pub modelos: Option<String>,
    pub lote: Option<String>,
    pub max_espera: i64,
    pub dry_run: bool,
    pub sem_aviso_janela: bool,
}

pub const USAGE: &str = "kf sp-autor --sp SP.md [--semente FILE] | --lote MANIFEST | --consume FILE | --avisar SLUG [--sp SP.md] | --fechar SLUG [--atual] [--papel P] [--cwd D] [--backend B] [--modelos F] [--max-espera N] [--dry-run] [--sem-aviso-janela]";

pub const FLAGS: [&str; 14] = [
    "--sp",
    "--semente",
    "--consume",
    "--avisar",
    "--fechar",
    "--papel",
    "--cwd",
    "--backend",
    "--modelos",
    "--lote",
    "--max-espera",
    "--atual",
    "--dry-run",
    "--sem-aviso-janela",
];

pub fn parse(args: &[String]) -> ARes<Args> {
    let mut a = Args {
        papel: ROLE.into(),
        backend: "auto".into(),
        max_espera: MAX_ESPERA_PADRAO,
        ..Args::default()
    };
    let mut i = 0;
    let val = |i: &mut usize, name: &str| -> ARes<String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .ok_or_else(|| format!("argument {name}: expected one argument"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--sp" => a.sp = Some(val(&mut i, "--sp")?),
            "--semente" => a.semente = Some(val(&mut i, "--semente")?),
            "--consume" => a.consume = Some(val(&mut i, "--consume")?),
            "--avisar" => a.avisar = Some(val(&mut i, "--avisar")?),
            "--fechar" => a.fechar = Some(val(&mut i, "--fechar")?),
            "--papel" => a.papel = val(&mut i, "--papel")?,
            "--cwd" => a.cwd = Some(val(&mut i, "--cwd")?),
            "--backend" => a.backend = val(&mut i, "--backend")?,
            "--modelos" => a.modelos = Some(val(&mut i, "--modelos")?),
            "--lote" => a.lote = Some(val(&mut i, "--lote")?),
            "--max-espera" => {
                let v: i64 = val(&mut i, "--max-espera")?
                    .parse()
                    .map_err(|_| "argument --max-espera: invalid int value".to_string())?;
                if v < 0 {
                    return Err("argument --max-espera: invalid value: expected >= 0".to_string());
                }
                a.max_espera = v;
            }
            "--atual" => a.atual = true,
            "--dry-run" => a.dry_run = true,
            "--sem-aviso-janela" => a.sem_aviso_janela = true,
            other => return Err(format!("unrecognized arguments: {other}\nuso: {USAGE}")),
        }
        i += 1;
    }
    Ok(a)
}

pub struct Ctx {
    pub models: PathBuf,
    pub root: Option<PathBuf>,
    pub caixa: Option<PathBuf>,
    pub cwd: String,
    pub backend: Option<Box<dyn Backend>>,
    pub io: Option<Box<dyn Io>>,
}

pub fn execute(
    argv: &[String],
    ctx: &mut Ctx,
    out: &mut dyn FnMut(String),
    err: &mut String,
) -> i32 {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            err.push_str(&format!("error: {e}\n"));
            return 2;
        }
    };
    let models = a
        .modelos
        .clone()
        .map(PathBuf::from)
        .unwrap_or(ctx.models.clone());
    let cwd = a.cwd.clone().unwrap_or_else(|| ctx.cwd.clone());
    let root = ctx.root.clone();
    let caixa = ctx.caixa.clone();
    let root = root.as_deref();
    let caixa = caixa.as_deref();
    let env = |k: &str| std::env::var(k).ok();

    let launch = Setup {
        models: &models,
        cwd: &cwd,
    };
    let invocation = Invocation {
        args: &a,
        root,
        mailbox: caixa,
        env: &env,
    };

    if let Some(slug) = &a.fechar {
        return run_close(slug, &invocation, &cwd, ctx, out, err);
    }

    if let Some(slug) = &a.avisar {
        run_notify(slug, &invocation, &cwd, ctx, out, err);
        return 0;
    }

    match run_inner(&a, &launch, ctx, root, &env, out, err) {
        Ok(rc) => rc,
        Err(e) => {
            err.push_str(&format!("erro: {e}\n"));
            1
        }
    }
}

struct Invocation<'a> {
    args: &'a Args,
    root: Option<&'a Path>,
    mailbox: Option<&'a Path>,
    env: &'a dyn Fn(&str) -> Option<String>,
}

fn run_close(
    slug: &str,
    call: &Invocation,
    cwd: &str,
    ctx: &mut Ctx,
    out: &mut dyn FnMut(String),
    err: &mut String,
) -> i32 {
    let &Invocation {
        args: a,
        root,
        mailbox: caixa,
        env,
    } = call;
    let k = pane_launch::key(slug, &a.papel);
    if ctx.backend.is_none() {
        ctx.backend = escolher(&a.backend, cwd, env);
    }
    static NULO: Nulo = Nulo;
    let backend: &dyn Backend = match ctx.backend.as_ref() {
        Some(b) => &**b,
        None => &NULO,
    };
    let mut real = RealIo;
    let io: &mut dyn Io = ctx.io.as_mut().map(|b| b.as_mut()).unwrap_or(&mut real);
    match fechar(
        slug,
        &a.papel,
        a.atual,
        caixa,
        env,
        &mut Station { backend, root, io },
    ) {
        Ok(id) => {
            out(format!(
                "{k} · fechar · {}",
                id.as_deref().unwrap_or("nada")
            ));
            0
        }
        Err(e) => {
            err.push_str(&format!("erro a fechar: {e}\n"));
            1
        }
    }
}

fn run_notify(
    slug: &str,
    call: &Invocation,
    cwd: &str,
    ctx: &mut Ctx,
    out: &mut dyn FnMut(String),
    err: &mut String,
) {
    let &Invocation {
        args: a,
        root,
        mailbox: caixa,
        env,
    } = call;
    if ctx.backend.is_none() {
        ctx.backend = escolher(&a.backend, cwd, env);
    }
    let backend: &dyn Backend = match ctx.backend.as_ref() {
        Some(b) => &**b,
        None => {
            err.push_str(&format!(
                "aviso falhou (ignorado): {}\n",
                pane_backend::missing(&config_of(&a.backend, cwd))
            ));
            return;
        }
    };
    let mut real = RealIo;
    let io: &mut dyn Io = ctx.io.as_mut().map(|b| b.as_mut()).unwrap_or(&mut real);
    if !a.sem_aviso_janela {
        if let Some(w) = a.sp.as_deref().and_then(aviso_janela) {
            err.push_str(&w);
        }
    }
    match avisar(
        slug,
        a.sp.as_deref(),
        caixa,
        &mut Station { backend, root, io },
    ) {
        Ok(r) => out(format!("{} · aviso · {r}", chave(slug))),
        Err(e) => err.push_str(&format!("aviso falhou (ignorado): {e}\n")),
    }
}

fn config_of(backend: &str, cwd: &str) -> String {
    if backend == "auto" {
        kf_config::painel_backend(&kf_config::ler(Path::new(cwd)))
    } else {
        backend.to_string()
    }
}

fn escolher(
    backend: &str,
    cwd: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<Box<dyn Backend>> {
    let cfg_root = kf_config::ler(Path::new(cwd));
    let config = config_of(backend, cwd);
    let herdr = kf_config::herdr(&cfg_root);
    let opts = pane_backend::HerdrOptions {
        max_panes: herdr["maxPanesPorTab"].as_u64().unwrap_or(3) as usize,
        workspace_per_project: herdr["workspacePorProjeto"].as_bool().unwrap_or(false),
    };
    pane_backend::choose(
        &config,
        env,
        &pane_backend::which_path,
        Rc::new(pane_backend::SystemRunner::new(Duration::from_secs(10))),
        None,
        opts,
    )
}

fn run_inner(
    a: &Args,
    setup: &Setup,
    ctx: &mut Ctx,
    root: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
    out: &mut dyn FnMut(String),
    err: &mut String,
) -> ARes<i32> {
    let Setup { models, cwd } = *setup;
    if let Some(sem) = &a.consume {
        consume(Path::new(sem), out)?;
        return Ok(0);
    }
    if let Some(m) = &a.lote {
        let pares = read_manifest(Path::new(m))?;
        if a.dry_run {
            for (i, (sp, _)) in pares.iter().enumerate() {
                out(format!("{}. {}", i + 1, titulo(&slug_of(Path::new(sp)))));
            }
            return Ok(0);
        }
        if ctx.backend.is_none() {
            ctx.backend = escolher(&a.backend, cwd, env);
        }
        let backend: &dyn Backend = match ctx.backend.as_ref() {
            Some(b) => &**b,
            None => return Err(pane_backend::missing(&config_of(&a.backend, cwd))),
        };
        let mut real = RealIo;
        let io: &mut dyn Io = ctx.io.as_mut().map(|b| b.as_mut()).unwrap_or(&mut real);
        let mut sleep_fn = |s: f64| std::thread::sleep(Duration::from_secs_f64(s));
        let r = lote(
            &pares,
            &Setup { models, cwd },
            &mut Station { backend, root, io },
            &mut Waiting {
                sleep: &mut sleep_fn,
                out,
                interval: INTERVALO,
                limit: a.max_espera,
            },
        )?;
        return Ok(if r.iter().all(|(_, e)| e == "done") {
            0
        } else {
            1
        });
    }
    let (Some(sp), Some(semente)) = (a.sp.clone(), a.semente.clone()) else {
        err.push_str("error: indicar --sp e --semente (ou --consume)\n");
        return Ok(2);
    };
    let sp = PathBuf::from(&sp);
    let semente = PathBuf::from(&semente);
    if a.dry_run {
        let cmd = comando(models)?;
        out(format!(
            "{} · {} · {}",
            titulo(&slug_of(&sp)),
            cmd.join(" "),
            cwd
        ));
        out(prompt(&sp.to_string_lossy(), &semente.to_string_lossy()));
        return Ok(0);
    }
    if ctx.backend.is_none() {
        ctx.backend = escolher(&a.backend, cwd, env);
    }
    let backend: &dyn Backend = match ctx.backend.as_ref() {
        Some(b) => &**b,
        None => return Err(pane_backend::missing(&config_of(&a.backend, cwd))),
    };
    let mut real = RealIo;
    let io: &mut dyn Io = ctx.io.as_mut().map(|b| b.as_mut()).unwrap_or(&mut real);
    let r = lancar(
        &sp,
        &semente,
        &Setup { models, cwd },
        None,
        &mut Station { backend, root, io },
    )?;
    let mut line = format!("{} · {} · {}", r.key, r.state, r.model);
    if let Some(m) = &r.msg {
        line.push_str(&format!(" · {m}"));
    }
    out(line);
    Ok(match r.state.as_str() {
        "a-correr" => 0,
        "pendente" => 2,
        _ => 1,
    })
}

pub fn ctx_padrao(root: &Path) -> Ctx {
    Ctx {
        models: root.join(".claude").join("modelos.json"),
        root: None,
        caixa: None,
        cwd: root.to_string_lossy().into_owned(),
        backend: None,
        io: None,
    }
}

pub fn run(args: &[String]) -> u8 {
    let mut ctx = ctx_padrao(&crate::root::vault_root());
    let mut err = String::new();
    let rc = execute(
        args,
        &mut ctx,
        &mut |chunk: String| println!("{chunk}"),
        &mut err,
    );
    eprint!("{err}");
    rc as u8
}

#[cfg(test)]
mod usage_parity {
    use super::*;

    #[test]
    fn every_flag_is_in_usage_and_accepted() {
        for f in FLAGS {
            assert!(USAGE.contains(f), "{f}");
            let e = parse(&[f.to_string(), "1".to_string()])
                .err()
                .unwrap_or_default();
            assert!(!e.contains(&format!("unrecognized arguments: {f}")), "{f}");
        }
    }

    #[test]
    fn parse_arms_match_flags() {
        let src = include_str!("sp_author.rs");
        let body = src
            .split("pub fn parse(args")
            .nth(1)
            .unwrap()
            .split("other =>")
            .next()
            .unwrap();
        let mut arms: Vec<&str> = body
            .lines()
            .filter_map(|l| l.trim().strip_prefix('"'))
            .filter_map(|l| l.split('"').next())
            .filter(|f| f.starts_with("--"))
            .collect();
        arms.sort();
        let mut want: Vec<&str> = FLAGS.to_vec();
        want.sort();
        assert_eq!(arms, want);
    }

    #[test]
    fn positional_is_refused_with_usage_line() {
        let e = parse(&["SLUG".to_string()]).err().unwrap();
        assert!(e.starts_with("unrecognized arguments: SLUG\nuso: kf sp-autor "));
    }
}

#[cfg(test)]
mod janela_tests {
    use super::*;

    fn sp(n: usize) -> String {
        let passos: String = (1..=n).map(|i| format!("{i}. passo\n")).collect();
        format!("---\nslug: x\nescopo: [a]\n---\n## 7. Steps\n{passos}## 8. Done\nok\n")
    }

    #[test]
    fn warns_only_above_step_limit() {
        let d = std::env::temp_dir().join(format!("kf-autor-janela-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let big = d.join("big-sp.md");
        let small = d.join("small-sp.md");
        std::fs::write(&big, sp(13)).unwrap();
        std::fs::write(&small, sp(3)).unwrap();
        let w = aviso_janela(big.to_str().unwrap()).unwrap();
        assert!(
            w.contains("SP grande para uma janela (13 passos > 12)") && w.contains("--program")
        );
        assert!(aviso_janela(small.to_str().unwrap()).is_none());
        assert!(aviso_janela("/nonexistent/sp.md").is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn flag_is_parsed() {
        let a = parse(&["--avisar".into(), "s".into(), "--sem-aviso-janela".into()]).unwrap();
        assert!(a.sem_aviso_janela);
    }
}
