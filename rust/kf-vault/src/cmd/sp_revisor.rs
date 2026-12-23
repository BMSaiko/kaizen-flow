use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use super::handoff_pane::{Io, RealIo};
use super::pane_launch::{self, Launched, Request};
use kf_orq::pane_backend::{self, Backend};
use kf_sp::panel_state as pe;

pub const ROLE: &str = "revisor";
pub const RC_TIMEOUT: i32 = 3;
pub const NO_RECORD_GRACE: f64 = 60.0;
pub const HEARTBEAT: f64 = 60.0;
pub const FORMAT: &str =
    "[bloqueante|menor] ficheiro:linha descrição | verificar: como confirmar a correção";
pub const READ_ONLY: [&str; 7] = [
    "Read",
    "Grep",
    "Glob",
    "Bash(git diff:*)",
    "Bash(git log:*)",
    "Bash(git show:*)",
    "Bash(git status:*)",
];
pub const CHECKLISTS: [&str; 3] = ["codigo", "ui", "docs"];

pub type Res<T> = Result<T, String>;

pub fn slug_of(sp: &Path) -> String {
    sp.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn front(text: &str, key: &str) -> String {
    let head = text.split("\n---").next().unwrap_or("");
    let re = Regex::new(&format!(r"(?m)^{}:\s*(.+?)\s*$", regex::escape(key))).expect("regex");
    re.captures(head)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default()
}

fn read(path: &Path) -> Res<String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn level(sp: &Path) -> Res<String> {
    let v = front(&read(sp)?, "michi_modelo");
    Ok(if v.is_empty() { "default".into() } else { v })
}

pub fn should_inline(sp: &Path) -> Res<bool> {
    Ok(level(sp)? == "simples")
}

pub fn executor(sp: &Path, data: &Value) -> Res<String> {
    let (m, _) = kf_modelos::michi(data, &level(sp)?)?;
    Ok(m["model"].as_str().unwrap_or_default().to_string())
}

fn resolve(p: &Path) -> String {
    if let Ok(c) = p.canonicalize() {
        return c.to_string_lossy().into_owned();
    }
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            o => out.push(o),
        }
    }
    out.to_string_lossy().into_owned()
}

pub fn command(
    exec_model: &str,
    achados: &Path,
    models: &Path,
) -> Res<(Vec<String>, Option<String>)> {
    let data = kf_modelos::load(models)?;
    let chain = kf_modelos::cadeia(&data, ROLE)?;
    let mut chosen = chain[0].clone();
    let mut warn = None;
    if chosen == exec_model {
        match chain.iter().find(|m| m.as_str() != exec_model) {
            Some(other) => {
                warn = Some(format!(
                    "aviso: revisor {chosen} coincide com o executor; a usar {other}"
                ));
                chosen = other.clone();
            }
            None => {
                warn = Some(format!(
                    "aviso: cadeia do revisor só tem {chosen}, igual ao executor: review não independente"
                ));
            }
        }
    }
    let p = kf_modelos::papel(&data, ROLE)?;
    let effort = p
        .get("effort")
        .and_then(Value::as_str)
        .unwrap_or("low")
        .to_string();
    let mut cmd: Vec<String> = ["claude", "--model"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    cmd.push(chosen);
    cmd.push("--effort".into());
    cmd.push(effort);
    cmd.push("--allowedTools".into());
    cmd.extend(READ_ONLY.iter().map(|s| s.to_string()));
    cmd.push("Bash(kf sp-autor:*)".into());
    cmd.push("Bash(kf sp-estado:*)".into());
    cmd.push(format!("Edit({})", resolve(achados)));
    cmd.push("--disallowedTools".into());
    cmd.push("NotebookEdit".into());
    Ok((cmd, warn))
}

pub fn section(text: &str, number: u32) -> String {
    let head = format!("## {number}.");
    let mut out: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in text.split('\n') {
        if inside {
            if line.starts_with("## ") {
                break;
            }
            out.push(line);
        } else if line.starts_with(&head) {
            inside = true;
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

fn diff_range(base: &str) -> String {
    if base == EMPTY_TREE {
        format!("{base} HEAD")
    } else {
        format!("{base}...HEAD")
    }
}

pub(crate) fn git_diff(base: &str, cwd: &str) -> Res<String> {
    let range = diff_range(base);
    let out = std::process::Command::new("git")
        .arg("diff")
        .args(range.split(' '))
        .arg("--stat")
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("git diff {range} falhou: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git diff {range} falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn checklist(kind: &str) -> Res<String> {
    kf_quality::auditar::checklist(kind)
        .map(|s| s.trim_end_matches('\n').to_string())
        .ok_or_else(|| format!("kf auditar checklist {kind}: tipo desconhecido"))
}

pub fn seed(sp: &Path, base: &str, stat: &str, kind: &str, only: &[String]) -> Res<String> {
    let text = read(sp)?;
    let sections: Vec<String> = [3, 4, 5]
        .iter()
        .map(|n| section(&text, *n))
        .filter(|s| !s.is_empty())
        .collect();
    let scope = if only.is_empty() {
        "Rever o diff todo.".to_string()
    } else {
        format!("Rever só: {}", only.join(", "))
    };
    let stat = if stat.is_empty() { "(vazio)" } else { stat };
    let lines = vec![
        format!("# Review independente de {}", slug_of(sp)),
        String::new(),
        "Só lês: nunca corrijas, não faças commit, não edites nada. As correções são do executor.".into(),
        "Critérios: bloqueante = bug, regressão, falha de segurança ou teste em falta; menor = estilo e nomes.".into(),
        String::new(),
        sections.join("\n\n"),
        String::new(),
        format!("## Diff (`git diff {} --stat`)", diff_range(base)),
        stat.to_string(),
        String::new(),
        scope,
        String::new(),
        format!("## Checklist ({kind})"),
        checklist(kind)?,
        String::new(),
        "## Formato dos achados (uma linha cada; ficheiro vazio = sem achados)".into(),
        FORMAT.into(),
        String::new(),
    ];
    Ok(lines.join("\n"))
}

pub fn prompt(sp: &Path, seed_path: &str, achados: &str) -> String {
    let slug = slug_of(sp);
    format!(
        "És o painel revisor de {slug}. Primeiro corre `kf sp-autor --consume \"{seed_path}\"` (semente: critérios, diff e formato; lida e apagada). Revê o diff só em leitura e escreve os achados, uma linha cada, em {achados} (ficheiro vazio se não houver nenhum); não corrijas código, sem commit, sem abrir outros painéis. No fim corre `kf sp-estado {key} done --msg '<N bloqueantes, M menores>'` (ou bloqueado/falhou com o motivo) e fecha este painel com `kf sp-autor --fechar {slug} --papel {ROLE} --atual` (não uses /quit).",
        key = pane_launch::key(&slug, ROLE)
    )
}

pub(crate) fn seed_path(achados: &Path) -> PathBuf {
    let stem = achados
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    achados.with_file_name(format!("{stem}.semente.md"))
}

pub(crate) fn rearm(slug: &str, root: Option<&Path>) {
    let k = pane_launch::key(slug, ROLE);
    let Ok(queue) = pe::find_queue(&k, root) else {
        return;
    };
    let Ok(sp) = pe::read_sp_of(&queue, &k, root) else {
        return;
    };
    let mut cur = sp
        .get("estado")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let msg = "nova iteração do review";
    if cur == "done" {
        let _ = pe::transition(
            &k,
            "bloqueado",
            Some(msg),
            Some(&queue),
            root,
            None,
            false,
            &vec![],
        );
        cur = "bloqueado".into();
    }
    if cur == "bloqueado" || cur == "falhou" {
        let _ = pe::transition(
            &k,
            "pendente",
            Some(msg),
            Some(&queue),
            root,
            None,
            false,
            &vec![],
        );
    }
}

pub struct ReviewArgs<'a> {
    pub sp: &'a Path,
    pub base: &'a str,
    pub achados: &'a Path,
    pub cwd: &'a str,
    pub kind: &'a str,
    pub only: &'a [String],
    pub models: &'a Path,
    pub root: Option<&'a Path>,
    pub stat: &'a dyn Fn(&str, &str) -> Res<String>,
    pub origin: (Option<String>, Option<String>),
}

pub fn launch(
    a: &ReviewArgs,
    backend: &dyn Backend,
    io: &mut dyn Io,
) -> Res<(Launched, Option<String>)> {
    if !a.sp.is_file() {
        return Err(format!("SP inexistente: {}", a.sp.display()));
    }
    let data = kf_modelos::load(a.models)?;
    let exec_model = executor(a.sp, &data)?;
    let (mut cmd, mut warn) = command(&exec_model, a.achados, a.models)?;
    let first = cmd[2].clone();
    let mut others = kf_modelos::cadeia(&data, ROLE)?;
    others.retain(|m| *m != first && *m != exec_model);
    let mut others = others.into_iter();
    let sem = seed_path(a.achados);
    let stat = (a.stat)(a.base, a.cwd)?;
    std::fs::write(&sem, seed(a.sp, a.base, &stat, a.kind, a.only)?)
        .map_err(|e| format!("{}: {e}", sem.display()))?;
    let _ = std::fs::remove_file(a.achados);
    let slug = slug_of(a.sp);
    let text = prompt(a.sp, &sem.to_string_lossy(), &a.achados.to_string_lossy());
    let res = loop {
        rearm(&slug, a.root);
        let req = Request {
            slug: &slug,
            label: ROLE,
            cmd: &cmd,
            cwd: a.cwd,
            prompt: &text,
            root: a.root,
            origin: a.origin.clone(),
        };
        let res = pane_launch::launch(&req, backend, io)?;
        if res.state != "falhou" {
            break res;
        }
        let Some(next) = others.next() else {
            break res;
        };
        warn = Some(format!(
            "aviso: revisor {} não arrancou; a usar {next}",
            cmd[2]
        ));
        cmd[2] = next;
    };
    if res.state != "a-correr" {
        let _ = std::fs::remove_file(&sem);
    }
    Ok((res, warn))
}

pub struct Wait<'a> {
    pub timeout: f64,
    pub interval: f64,
    pub root: Option<&'a Path>,
    pub grace: f64,
    pub heartbeat: f64,
}

pub fn wait_state(
    slug: &str,
    w: &Wait,
    sleep: &mut dyn FnMut(f64),
    now: &mut dyn FnMut() -> f64,
    log: &mut dyn FnMut(&str),
) -> (i32, Option<String>) {
    let k = pane_launch::key(slug, ROLE);
    let start = now();
    let limit = start + w.timeout;
    let mut next = start + w.heartbeat;
    loop {
        let state = pe::find_queue(&k, w.root)
            .and_then(|q| pe::read_sp_of(&q, &k, w.root))
            .ok()
            .and_then(|m| m.get("estado").and_then(Value::as_str).map(String::from));
        match state.as_deref() {
            Some("done") => return (0, state),
            Some("bloqueado" | "falhou") => return (1, state),
            _ => {}
        }
        let t = now();
        if state.is_none() && t - start >= w.grace && w.grace < w.timeout {
            return (1, None);
        }
        if t >= limit {
            return (RC_TIMEOUT, state);
        }
        if t >= next {
            log(&format!(
                "a esperar {k}: estado {}, {}/{}s",
                state.as_deref().unwrap_or("sem registo"),
                (t - start) as i64,
                w.timeout as i64
            ));
            next = t + w.heartbeat;
        }
        sleep(w.interval);
    }
}

#[derive(Debug, Default)]
pub struct Args {
    pub sp: Option<String>,
    pub base: String,
    pub achados: Option<String>,
    pub cwd: Option<String>,
    pub checklist: String,
    pub only: Vec<String>,
    pub backend: String,
    pub models: Option<String>,
    pub inline: bool,
    pub wait: bool,
    pub timeout: i64,
    pub dry_run: bool,
    pub argv: Vec<String>,
}

pub const USAGE: &str = "kf sp-revisor --sp SP.md [--achados F] [--base B] [--cwd D] [--checklist codigo|ui|docs] [--rever-so ITEM...] [--backend B] [--modelos F] [--timeout S] [--inline] [--esperar] [--dry-run]";

pub const FLAGS: [&str; 11] = [
    "--sp",
    "--base",
    "--achados",
    "--cwd",
    "--checklist",
    "--rever-so",
    "--backend",
    "--modelos",
    "--timeout",
    "--inline",
    "--esperar",
];

pub fn parse(args: &[String]) -> Res<Args> {
    let mut a = Args {
        base: "master".into(),
        checklist: "codigo".into(),
        backend: "auto".into(),
        timeout: 900,
        ..Args::default()
    };
    let mut i = 0;
    let val = |i: &mut usize, name: &str| -> Res<String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .ok_or_else(|| format!("argument {name}: expected one argument"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--sp" => a.sp = Some(val(&mut i, "--sp")?),
            "--base" => a.base = val(&mut i, "--base")?,
            "--achados" => a.achados = Some(val(&mut i, "--achados")?),
            "--cwd" => a.cwd = Some(val(&mut i, "--cwd")?),
            "--checklist" => {
                a.checklist = val(&mut i, "--checklist")?;
                if !CHECKLISTS.contains(&a.checklist.as_str()) {
                    return Err(format!(
                        "argument --checklist: invalid choice: '{}'",
                        a.checklist
                    ));
                }
            }
            "--rever-so" => {
                while args.get(i + 1).is_some_and(|x| !x.starts_with("--")) {
                    i += 1;
                    a.only.push(args[i].clone());
                }
                if a.only.is_empty() {
                    return Err("argument --rever-so: expected at least one argument".into());
                }
            }
            "--backend" => a.backend = val(&mut i, "--backend")?,
            "--modelos" => a.models = Some(val(&mut i, "--modelos")?),
            "--timeout" => {
                a.timeout = val(&mut i, "--timeout")?
                    .parse()
                    .map_err(|_| "argument --timeout: invalid int value".to_string())?
            }
            "--inline" => a.inline = true,
            "--esperar" => a.wait = true,
            "--dry-run" => a.dry_run = true,
            other => return Err(format!("unrecognized arguments: {other}\nuso: {USAGE}")),
        }
        i += 1;
    }
    if a.sp.is_none() {
        return Err("the following arguments are required: --sp".into());
    }
    Ok(a)
}

pub struct Ctx<'a> {
    pub models: PathBuf,
    pub stat: &'a dyn Fn(&str, &str) -> Res<String>,
    pub root: Option<PathBuf>,
    pub backend: Option<&'a dyn Backend>,
}

pub fn execute(argv: &[String], ctx: &Ctx, out: &mut String, err: &mut String) -> i32 {
    let a = match parse(argv) {
        Ok(a) => Args {
            argv: argv.to_vec(),
            ..a
        },
        Err(e) => {
            err.push_str(&format!(
                "error: {e}\ncorrer: {}\n",
                full_command(&known_options(argv))
            ));
            return 2;
        }
    };
    let sp = PathBuf::from(a.sp.clone().unwrap_or_default());
    let cwd = a.cwd.clone().unwrap_or_else(|| {
        std::env::current_dir()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let models = a
        .models
        .clone()
        .map(PathBuf::from)
        .unwrap_or(ctx.models.clone());
    match run_inner(&a, &sp, &cwd, &models, ctx, out, err) {
        Ok(rc) => rc,
        Err(e) => {
            err.push_str(&format!("erro: {e}\ncorrer: {}\n", retry_after(&e, &a)));
            1
        }
    }
}

fn run_inner(
    a: &Args,
    sp: &Path,
    cwd: &str,
    models: &Path,
    ctx: &Ctx,
    out: &mut String,
    err: &mut String,
) -> Res<i32> {
    let slug = slug_of(sp);
    if a.wait && a.achados.is_none() {
        return Ok(wait_review(a, &slug, ctx, out, err));
    }
    let (rc, launched) = launch_review(a, sp, cwd, models, ctx, out, err)?;
    Ok(if launched && rc == 0 && a.wait {
        eprint!("{out}{err}");
        err.clear();
        wait_review(a, &slug, ctx, out, err)
    } else {
        rc
    })
}

fn quoted(arg: &str) -> String {
    if arg.starts_with('<') && arg.ends_with('>') {
        return arg.to_string();
    }
    let safe = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_alphanumeric() || "_./:=@%+,-".contains(c));
    if safe {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

fn full_command(argv: &[String]) -> String {
    let mut parts: Vec<String> = argv
        .iter()
        .filter(|x| !["--esperar", "--inline", "--dry-run"].contains(&x.as_str()))
        .map(|x| quoted(x))
        .collect();
    for (flag, missing) in [("--sp", "<SP.md>"), ("--achados", "<ficheiro>")] {
        if !argv.iter().any(|x| x == flag) {
            parts.push(format!("{flag} {missing}"));
        }
    }
    format!("kf sp-revisor {} --esperar", parts.join(" "))
}

fn known_options(argv: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    for flag in ["--sp", "--achados", "--base", "--cwd"] {
        let value = argv
            .iter()
            .position(|x| x == flag)
            .and_then(|i| argv.get(i + 1))
            .filter(|v| !v.starts_with("--"));
        if let Some(v) = value {
            kept.extend([flag.to_string(), v.clone()]);
        }
    }
    kept
}

fn replaced(argv: &[String], flag: &str, value: &str) -> Vec<String> {
    let mut out = argv.to_vec();
    match out.iter().position(|x| x == flag) {
        Some(i) if i + 1 < out.len() => out[i + 1] = value.to_string(),
        _ => out.extend([flag.to_string(), value.to_string()]),
    }
    out
}

fn retry_after(error: &str, a: &Args) -> String {
    let mut argv = a.argv.clone();
    if !Path::new(a.sp.as_deref().unwrap_or("")).is_file() {
        argv = replaced(&argv, "--sp", "<SP.md>");
    }
    if a.cwd.as_deref().is_some_and(|d| !Path::new(d).is_dir()) {
        argv = replaced(&argv, "--cwd", "<dir>");
    } else if error.starts_with("git diff") {
        argv = replaced(&argv, "--base", "<ramo>");
    }
    full_command(&argv)
}

fn wait_review(a: &Args, slug: &str, ctx: &Ctx, out: &mut String, err: &mut String) -> i32 {
    let w = Wait {
        timeout: a.timeout as f64,
        interval: 5.0,
        root: ctx.root.as_deref(),
        grace: NO_RECORD_GRACE,
        heartbeat: HEARTBEAT,
    };
    let t0 = Instant::now();
    let mut sleep = |s: f64| std::thread::sleep(Duration::from_secs_f64(s));
    let mut now = || t0.elapsed().as_secs_f64();
    let mut log = |m: &str| eprintln!("{m}");
    let (rc, state) = wait_state(slug, &w, &mut sleep, &mut now, &mut log);
    let sp = a.sp.as_deref().unwrap_or("<SP.md>");
    let relaunch = full_command(&a.argv);
    if rc == 1 && state.is_none() {
        err.push_str(&format!("revisor sem registo após {}s: nenhum painel revisor foi lançado (review --inline não grava estado); correr: {relaunch}\n", NO_RECORD_GRACE as i64));
    } else if rc == 1 {
        err.push_str(&format!("revisor não terminou; correr: {relaunch}\n"));
    } else if rc == RC_TIMEOUT {
        err.push_str(&format!(
            "revisor ainda a correr; correr: kf sp-revisor --sp {} --esperar\n",
            quoted(sp)
        ));
    }
    let line = match rc {
        0 => "revisor done".to_string(),
        1 => format!("revisor {}", state.as_deref().unwrap_or("sem registo")),
        _ => format!(
            "timeout ({}s, ultimo estado: {})",
            a.timeout,
            state.as_deref().unwrap_or("desconhecido")
        ),
    };
    out.push_str(&format!("{line}\n"));
    rc
}

fn launch_review(
    a: &Args,
    sp: &Path,
    cwd: &str,
    models: &Path,
    ctx: &Ctx,
    out: &mut String,
    err: &mut String,
) -> Res<(i32, bool)> {
    let slug = slug_of(sp);
    let Some(achados) = a.achados.clone() else {
        err.push_str(&format!(
            "error: falta --achados; correr: {}\n",
            full_command(&a.argv)
        ));
        return Ok((2, false));
    };
    let inline_seed = |out: &mut String| -> Res<()> {
        let stat = (ctx.stat)(&a.base, cwd)?;
        out.push_str(&format!(
            "{}\n",
            seed(sp, &a.base, &stat, &a.checklist, &a.only)?
        ));
        Ok(())
    };
    if a.inline || should_inline(sp)? {
        out.push_str("review não independente (inline): registar no Report; não usar --esperar (inline não grava estado)\n\n");
        inline_seed(out)?;
        return Ok((0, false));
    }
    let data = kf_modelos::load(models)?;
    let (cmd, warn) = command(&executor(sp, &data)?, Path::new(&achados), models)?;
    if let Some(w) = &warn {
        err.push_str(&format!("{w}\n"));
    }
    if a.dry_run {
        let sem = seed_path(Path::new(&achados));
        out.push_str(&format!(
            "{} · {} · {}\n{}\n",
            pane_launch::title(&slug, ROLE),
            cmd.join(" "),
            cwd,
            prompt(sp, &sem.to_string_lossy(), &achados)
        ));
        return Ok((0, false));
    }
    let cfg_root = kf_config::ler(Path::new(cwd));
    let config = if a.backend == "auto" {
        kf_config::painel_backend(&cfg_root)
    } else {
        a.backend.clone()
    };
    let herdr = kf_config::herdr(&cfg_root);
    let opts = pane_backend::HerdrOptions {
        max_panes: herdr["maxPanesPorTab"].as_u64().unwrap_or(3) as usize,
        workspace_per_project: herdr["workspacePorProjeto"].as_bool().unwrap_or(false),
    };
    let env = |k: &str| std::env::var(k).ok();
    let chosen = pane_backend::choose(
        &config,
        &env,
        &pane_backend::which_path,
        Rc::new(pane_backend::SystemRunner::new(Duration::from_secs(10))),
        None,
        opts,
    );
    let Some(backend) = ctx.backend.or(chosen.as_deref()) else {
        err.push_str(&format!(
            "aviso: {}; a cair em --inline (review não independente)\n",
            pane_backend::missing(&config)
        ));
        inline_seed(out)?;
        return Ok((0, false));
    };
    let origin = pane_launch::origin_of(backend, &env);
    let ra = ReviewArgs {
        sp,
        base: &a.base,
        achados: Path::new(&achados),
        cwd,
        kind: &a.checklist,
        only: &a.only,
        models,
        root: ctx.root.as_deref(),
        stat: ctx.stat,
        origin,
    };
    let (res, _) = launch(&ra, backend, &mut RealIo)?;
    if res.state == "pendente" {
        let retry = full_command(&a.argv);
        err.push_str(&format!(
            "sem vaga: repetir {retry} ou, sem review independente, {} --inline\n",
            retry.trim_end_matches(" --esperar")
        ));
    }
    if !["a-correr", "pendente"].contains(&res.state.as_str()) {
        err.push_str(&format!(
            "revisor não arrancou; correr: {}\n",
            full_command(&a.argv)
        ));
    }
    out.push_str(&format!("{} · {} · {}", res.key, res.state, res.model));
    if let Some(m) = &res.msg {
        out.push_str(&format!(" · {m}"));
    }
    out.push('\n');
    let rc = match res.state.as_str() {
        "a-correr" => 0,
        "pendente" => 2,
        _ => 1,
    };
    Ok((rc, true))
}

pub fn run(args: &[String]) -> u8 {
    let root = crate::root::vault_root();
    let ctx = Ctx {
        models: root.join(".claude").join("modelos.json"),
        stat: &git_diff,
        root: None,
        backend: None,
    };
    let (mut out, mut err) = (String::new(), String::new());
    let rc = execute(args, &ctx, &mut out, &mut err);
    print!("{out}");
    eprint!("{err}");
    rc as u8
}

#[cfg(test)]
mod usage_parity {
    use super::*;

    #[test]
    fn every_flag_is_in_usage() {
        for f in FLAGS {
            assert!(USAGE.contains(f), "{f}");
        }
        assert!(USAGE.contains("--dry-run"));
    }

    #[test]
    fn parse_arms_match_flags() {
        let src = include_str!("sp_revisor.rs");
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
            .filter(|f| f.starts_with("--") && *f != "--dry-run")
            .collect();
        arms.sort();
        arms.dedup();
        let mut want: Vec<&str> = FLAGS.to_vec();
        want.sort();
        assert_eq!(arms, want);
    }

    #[test]
    fn positional_is_refused_with_usage_line() {
        let e = parse(&["X".to_string()]).err().unwrap();
        assert!(e.starts_with("unrecognized arguments: X\nuso: kf sp-revisor "));
    }
}
