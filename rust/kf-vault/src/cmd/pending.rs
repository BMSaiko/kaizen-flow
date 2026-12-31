//! `kf pendentes [--stop] [--retomar] [--dry-run] [--max N] [--yes] [--backend B] [--repo DIR]`: pendentes de fim de sessão.
//! Referência: `scripts/pendentes.py`. Só o que `kf sb-worktree clean-all` não cobre: ficheiros untracked em
//! `knowledge/infra/reports/`, SPs em Doing sem painel na fila e handoffs por consumir. `--stop` escreve o
//! handoff único (rc 0 sempre); `--retomar` abre uma tab por pendente via `kf sp-handoff --spawn` e painéis.
//! Nunca apaga, nunca faz merge, nunca lê .env.

use crate::cmd::notes_hook::notes_git;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::cli;
use crate::cmd::handoff;
use crate::cmd::handoff_pane::{
    self as pane, detect_backend, HandoffError, Io, Res, Timing, ENTER_SETTLE, ENTER_TRIES,
};
use crate::cmd::handoff_spawn;
use crate::loop_state;
use crate::root::vault_root;
use crate::time;

type R<T> = Result<T, String>;
type Runner<'a> = dyn Fn(&[String], &[(String, String)]) -> R<(i32, String, String)> + 'a;
type SleepFn<'a> = dyn Fn(f64) + 'a;
type SpawnFn<'a> = dyn Fn(&[String], &str, usize) -> Vec<Resultado> + 'a;
type TabFn<'a> = dyn Fn(&str, &Path, &str, &Runner<'_>, &SleepFn<'_>) -> R<Option<String>> + 'a;

const SLUG: &str = "pendentes";
const REPORTS: &str = "knowledge/infra/reports";
const CORPO: &str = "Objetivo: fechar os pendentes do fim da sessão (worktrees: `kf sb-worktree clean-all`)\nPróximo passo: kf pendentes --retomar --dry-run\n";
const MAX_SHOWN: usize = 4;
const MAX_DEFEITO: usize = 3;

thread_local! {
    static KF_FALSO: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn kf_bin() -> String {
    KF_FALSO.with(|f| f.borrow().clone()).unwrap_or_else(|| {
        std::env::var("KF_BIN")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "kf".into())
    })
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn run_real(argv: &[String], env: &[(String, String)]) -> R<(i32, String, String)> {
    let Some((prog, rest)) = argv.split_first() else {
        return Err("comando vazio".to_string());
    };
    let mut cmd = Command::new(prog);
    cmd.args(rest).stdin(Stdio::null());
    for (k, v) in env {
        if v.is_empty() {
            cmd.env_remove(k);
        } else {
            cmd.env(k, v);
        }
    }
    let o = cmd.output().map_err(|e| format!("OSError: {e}"))?;
    Ok((
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    ))
}

fn sleep_real(secs: f64) {
    std::thread::sleep(Duration::from_secs_f64(secs.max(0.0)));
}

struct Ponte<'a> {
    runner: &'a Runner<'a>,
    sleep_fn: &'a SleepFn<'a>,
}

impl Io for Ponte<'_> {
    fn run(&mut self, argv: &[String], env: &[(String, String)]) -> Res<String> {
        let (rc, out, _err) = (self.runner)(argv, env).map_err(HandoffError)?;
        if rc != 0 {
            let prog = argv.first().map(String::as_str).unwrap_or("");
            return Err(HandoffError(pane::failure_msg(prog, rc)));
        }
        Ok(out)
    }

    fn sleep(&mut self, secs: f64) {
        (self.sleep_fn)(secs);
    }
}

fn main_root(repo: Option<&Path>) -> R<PathBuf> {
    let repo = repo.map(PathBuf::from).unwrap_or_else(vault_root);
    crate::cmd::wt_curator::main_root(&repo)
}

fn sp_root(root: &Path) -> PathBuf {
    let c = kf_config::ler(root);
    root.join(kf_config::sp_root(&c))
}

fn untracked_reports(root: &Path) -> R<Vec<String>> {
    let out = notes_git(
        root,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            REPORTS,
        ],
    )?;
    let mut v: Vec<String> = out
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    v.sort();
    Ok(v)
}

fn central_doing() -> R<Vec<String>> {
    let args = ["--json", "--status", "doing", "--root", "."].map(String::from);
    let (out, err, code) = kf_sp::sp_list::run(&args);
    if code != 0 {
        return Err(err.trim().to_string());
    }
    let sps: Vec<Value> = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    Ok(sps
        .iter()
        .filter_map(|s| s.get("slug")?.as_str().map(String::from))
        .collect())
}

fn doing_without_panel(fila: Option<&Path>) -> R<Vec<String>> {
    let mut com_painel: HashSet<String> = HashSet::new();
    let base = home_dir();
    let default_fila = base.join(".claude").join("sp-fila-estado.json");
    let fila_path = fila
        .map(PathBuf::from)
        .unwrap_or_else(|| default_fila.clone());
    let mut por_mae: Vec<PathBuf> = Vec::new();
    if fila_path == default_fila {
        let dir = base.join(".claude").join("sp-fila");
        if dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let f = e.path().join("fila.json");
                    if f.is_file() {
                        por_mae.push(f);
                    }
                }
            }
            por_mae.sort();
        }
    }
    let mut ficheiros = vec![fila_path];
    ficheiros.extend(por_mae);
    for f in ficheiros {
        if !f.exists() {
            continue;
        }
        let dados: Value = match fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        {
            Ok(v) => v,
            Err(_) => Value::Object(Default::default()),
        };
        if let Some(sessoes) = dados.get("sessoes").and_then(Value::as_object) {
            for (s, v) in sessoes {
                let painel = v.get("painel").and_then(Value::as_str).unwrap_or("");
                if !painel.is_empty() && painel != "-" {
                    com_painel.insert(s.clone());
                }
            }
        }
    }
    let mut out: Vec<String> = central_doing()?
        .into_iter()
        .filter(|slug| !com_painel.contains(slug))
        .collect();
    out.sort();
    Ok(out)
}

fn handoffs_to_consume(root: &Path) -> R<Vec<String>> {
    let pasta = sp_root(root).join("handoffs");
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&pasta) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(nome) = p.file_name().and_then(|n| n.to_str()) {
                    let handoff = nome.ends_with(".md")
                        || nome.ends_with(&format!(".md{}", handoff::CLAIMED_SUFFIX));
                    if handoff && !nome.contains(&format!("-{SLUG}.md")) {
                        out.push(nome.to_string());
                    }
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

#[derive(Clone, Default)]
pub struct Dados {
    pub reports: Vec<String>,
    pub sps: Vec<String>,
    pub handoffs: Vec<String>,
}

fn recolher(root: &Path, fila: Option<&Path>) -> R<Dados> {
    Ok(Dados {
        reports: untracked_reports(root)?,
        sps: doing_without_panel(fila)?,
        handoffs: handoffs_to_consume(root)?,
    })
}

fn formatar(dados: &Dados) -> String {
    let mut linhas = Vec::new();
    for (titulo, itens) in [
        ("untracked em reports/", &dados.reports),
        ("SPs Doing sem painel", &dados.sps),
        ("handoffs por consumir", &dados.handoffs),
    ] {
        if !itens.is_empty() {
            linhas.push(format!("## {titulo}"));
            for i in itens {
                linhas.push(format!("- {i}"));
            }
        }
    }
    linhas.join("\n")
}

fn resumir(dados: &Dados) -> String {
    [
        ("Reports por commitar", &dados.reports),
        ("SPs Doing sem painel", &dados.sps),
        ("Handoffs por consumir", &dados.handoffs),
    ]
    .iter()
    .filter(|(_, itens)| !itens.is_empty())
    .map(|(titulo, itens)| {
        let vistos = itens
            .iter()
            .take(MAX_SHOWN)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        let resto = itens.len().saturating_sub(MAX_SHOWN);
        if resto > 0 {
            format!("{titulo}: {vistos} (+{resto})\n")
        } else {
            format!("{titulo}: {vistos}\n")
        }
    })
    .collect()
}

fn write_handoff(root: &Path, dados: &Dados) -> R<Option<PathBuf>> {
    let texto = formatar(dados);
    if texto.is_empty() {
        return Ok(None);
    }
    let pasta = sp_root(root).join("handoffs");
    if let Ok(rd) = fs::read_dir(&pasta) {
        for e in rd.flatten() {
            let p = e.path();
            if let Some(nome) = p.file_name().and_then(|n| n.to_str()) {
                if nome.ends_with(&format!("-{SLUG}.md")) {
                    let _ = fs::remove_file(&p);
                }
            }
        }
    }
    let corpo = format!("{CORPO}{}", resumir(dados));
    let epoch = time::agora();
    let loops = loop_state::handoff_block(None, epoch, None);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let path = handoff::write(&pasta, &corpo, SLUG, &handoff::stamp(epoch), &loops, now)
        .map_err(|e| e.0)?;
    Ok(Some(path))
}

struct Entrada {
    tipo: &'static str,
    alvo: String,
}

fn planear(root: &Path, dados: &Dados) -> Vec<Entrada> {
    let pasta = sp_root(root).join("handoffs");
    let mut plano = Vec::new();
    for s in &dados.sps {
        plano.push(Entrada {
            tipo: "sp",
            alvo: s.clone(),
        });
    }
    for h in &dados.handoffs {
        plano.push(Entrada {
            tipo: "handoff",
            alvo: pasta.join(h).to_string_lossy().into_owned(),
        });
    }
    if !dados.reports.is_empty() {
        plano.push(Entrada {
            tipo: "reports",
            alvo: dados.reports.join(", "),
        });
    }
    plano
}

pub struct Resultado {
    pub slug: String,
    pub ok: bool,
    pub erro: Option<String>,
}

fn spawn_kf(
    slugs: &[String],
    backend: Option<&str>,
    maximo: usize,
    runner: &Runner<'_>,
) -> Vec<Resultado> {
    let mut cmd = vec![kf_bin(), "sp-handoff".to_string(), "--spawn".to_string()];
    cmd.extend(slugs.iter().cloned());
    if let Some(b) = backend {
        cmd.push("--backend".to_string());
        cmd.push(b.to_string());
    }
    cmd.push("--max".to_string());
    cmd.push(maximo.to_string());
    cmd.push("--json".to_string());
    let (_, stdout, stderr) = match runner(&cmd, &[]) {
        Ok(v) => v,
        Err(e) => (-1, String::new(), e),
    };
    if let Ok(v) = serde_json::from_str::<Value>(&stdout) {
        if let Some(arr) = v.as_array() {
            if !arr.is_empty() {
                return arr
                    .iter()
                    .map(|r| Resultado {
                        slug: r["slug"].as_str().unwrap_or("").to_string(),
                        ok: r["ok"].as_bool().unwrap_or(false),
                        erro: r["erro"].as_str().map(String::from),
                    })
                    .collect();
            }
        }
    }
    let erro = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        "kf sp-handoff --spawn falhou".to_string()
    };
    let erro = erro.trim().to_string();
    slugs
        .iter()
        .map(|s| Resultado {
            slug: s.clone(),
            ok: false,
            erro: Some(erro.clone()),
        })
        .collect()
}

fn herdr(runner: &Runner<'_>, metodo: &str, args: Value) -> R<Value> {
    let argv = vec![
        kf_bin(),
        metodo.to_string(),
        serde_json::to_string(&args).unwrap_or_default(),
    ];
    let (_, stdout, stderr) = runner(&argv, &[])?;
    let dados: Value = match serde_json::from_str(&stdout) {
        Ok(v) => v,
        Err(_) => {
            let bruto = if !stderr.is_empty() { stderr } else { stdout };
            return Err(format!(
                "herdr {metodo}: resposta inválida ({})",
                bruto.trim()
            ));
        }
    };
    if dados.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(dados.get("result").cloned().unwrap_or(Value::Null));
    }
    let code = dados.get("code").and_then(Value::as_str).unwrap_or("erro");
    let message = dados.get("message").and_then(Value::as_str).unwrap_or("");
    Err(format!("herdr {metodo}: {code} {message}")
        .trim()
        .to_string())
}

fn spawn_pane(backend: &str, wt: &Path, runner: &Runner<'_>, cmd: &[String]) -> R<String> {
    let wt_s = wt.to_string_lossy().into_owned();
    match backend {
        "tmux" => {
            let mut argv = vec![
                "tmux".to_string(),
                "split-window".to_string(),
                "-d".to_string(),
                "-P".to_string(),
                "-F".to_string(),
                "#{pane_id}".to_string(),
            ];
            if let Ok(pane) = std::env::var("TMUX_PANE") {
                if !pane.is_empty() {
                    argv.push("-t".to_string());
                    argv.push(pane);
                }
            }
            argv.push("-c".to_string());
            argv.push(wt_s);
            argv.extend(cmd.iter().cloned());
            let (rc, out, err) = runner(&argv, &[])?;
            if rc != 0 {
                return Err(if err.trim().is_empty() { out } else { err });
            }
            Ok(out.trim().to_string())
        }
        "herdr" => {
            let mut args = json!({"cwd": wt_s});
            if let Ok(id) = std::env::var("HERDR_PANE_ID") {
                if !id.is_empty() {
                    args["origem"] = json!(id);
                }
            }
            let painel = herdr(runner, "painel_novo", args)?;
            let painel = painel
                .get("pane")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if painel.is_empty() {
                return Err(
                    "herdr não devolveu o id do painel novo (o servidor está a correr? `herdr status`)"
                        .to_string(),
                );
            }
            herdr(runner, "correr", json!({"pane": painel, "cmd": cmd}))?;
            Ok(painel)
        }
        other => Err(format!("backend '{other}' não abre painéis")),
    }
}

#[cfg(test)]
fn pronto(screen: &str) -> bool {
    handoff_spawn::is_ready(screen)
}

fn wait_prompt(backend: &str, pane_id: &str, runner: &Runner<'_>, sleep_fn: &SleepFn<'_>) -> R<()> {
    let mut io = Ponte { runner, sleep_fn };
    handoff_spawn::wait_prompt_io(&mut io, backend, pane_id)
}

fn send_line(
    backend: &str,
    pane_id: &str,
    text: &str,
    runner: &Runner<'_>,
    sleep_fn: &SleepFn<'_>,
) -> R<()> {
    let mut io = Ponte { runner, sleep_fn };
    let t = Timing {
        tries: ENTER_TRIES,
        settle: ENTER_SETTLE,
        ..Timing::default()
    };
    pane::send_confirmed(&mut io, backend, pane_id, text, &t, false).map_err(|e| e.0)
}

fn tab_handoff(
    backend: &str,
    root: &Path,
    caminho: &str,
    runner: &Runner<'_>,
    sleep_fn: &SleepFn<'_>,
) -> R<Option<String>> {
    let prompt = format!(
        "Continua a conversa anterior: corre `kf handoff --consume \"{caminho}\"` (lê o handoff e só depois o apaga). {}",
        kf_orq::handoff_policy::RESUME_RULE
    );
    if backend == "clipboard" {
        println!("cd {} && claude  →  {prompt}", root.display());
        return Ok(None);
    }
    let painel = spawn_pane(backend, root, runner, &["claude".to_string()])?;
    wait_prompt(backend, &painel, runner, sleep_fn)?;
    send_line(backend, &painel, &prompt, runner, sleep_fn)?;
    Ok(Some(painel))
}

pub(crate) struct Resumo {
    pub tipo: &'static str,
    pub alvo: String,
    pub ok: bool,
    #[cfg(test)]
    pub dry_run: bool,
    pub erro: Option<String>,
    pub painel: Option<String>,
}

struct Spawners<'a> {
    spawn_fn: Option<&'a SpawnFn<'a>>,
    tab_fn: Option<&'a TabFn<'a>>,
    runner: &'a Runner<'a>,
    sleep_fn: &'a SleepFn<'a>,
}

fn retomar(
    root: &Path,
    dados: &Dados,
    maximo: usize,
    backend: Option<&str>,
    dry_run: bool,
    spawners: &Spawners,
) -> Vec<Resumo> {
    let Spawners {
        spawn_fn,
        tab_fn,
        runner,
        sleep_fn,
    } = *spawners;
    let plano = planear(root, dados);
    let mut res: Vec<Resumo> = plano
        .iter()
        .enumerate()
        .map(|(i, p)| Resumo {
            tipo: p.tipo,
            alvo: p.alvo.clone(),
            ok: i < maximo,
            #[cfg(test)]
            dry_run,
            erro: if i < maximo {
                None
            } else {
                Some(format!("adiado: máximo de {maximo} tabs"))
            },
            painel: None,
        })
        .collect();
    if dry_run {
        return res;
    }
    let backend: String = match backend {
        Some(b) => b.to_string(),
        None => detect_backend(&pane::process_env()).0,
    };
    for r in res.iter_mut() {
        if !r.ok {
            continue;
        }
        let outcome: R<()> = (|| {
            if r.tipo == "sp" {
                let slugs = vec![r.alvo.clone()];
                let out = match spawn_fn {
                    Some(f) => f(&slugs, &backend, 1),
                    None => spawn_kf(&slugs, Some(&backend), 1, runner),
                };
                match out.first() {
                    Some(o) => {
                        r.ok = o.ok;
                        r.erro = o.erro.clone();
                    }
                    None => {
                        r.ok = false;
                        r.erro = Some("IndexError".to_string());
                    }
                }
            } else {
                let mut alvo = r.alvo.clone();
                if r.tipo == "reports" {
                    let so = Dados {
                        reports: dados.reports.clone(),
                        sps: Vec::new(),
                        handoffs: Vec::new(),
                    };
                    let p = write_handoff(root, &so)?.ok_or("handoff não escrito")?;
                    alvo = p.to_string_lossy().into_owned();
                    r.alvo = alvo.clone();
                }
                let painel = match tab_fn {
                    Some(f) => f(&backend, root, &alvo, runner, sleep_fn)?,
                    None => tab_handoff(&backend, root, &alvo, runner, sleep_fn)?,
                };
                r.painel = painel;
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            r.ok = false;
            r.erro = Some(if e.is_empty() { "erro".to_string() } else { e });
        }
    }
    res
}

fn cmd_retomar(
    argv: &[String],
    root: &Path,
    dados: &Dados,
    confirmar: &dyn Fn(&str) -> String,
    out: &mut dyn FnMut(String),
) -> R<i32> {
    let dry = cli::tem(argv, "--dry-run");
    let maximo = match cli::valor(argv, "--max") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| format!("invalid literal for int() with base 10: '{v}'"))?,
        None => MAX_DEFEITO,
    };
    let backend = cli::valor(argv, "--backend");
    let runner_dummy: &Runner<'_> = &|_, _| Ok((0, String::new(), String::new()));
    let sleep_dummy: &SleepFn<'_> = &|_| {};
    let plano = retomar(
        root,
        dados,
        maximo,
        backend.as_deref(),
        true,
        &Spawners {
            spawn_fn: None,
            tab_fn: None,
            runner: runner_dummy,
            sleep_fn: sleep_dummy,
        },
    );
    if plano.is_empty() {
        out("sem pendentes".to_string());
        return Ok(0);
    }
    for r in &plano {
        out(format!(
            "- [{}] {}{}",
            r.tipo,
            r.alvo,
            r.erro
                .as_ref()
                .map(|e| format!("  ({e})"))
                .unwrap_or_default()
        ));
    }
    if dry {
        return Ok(0);
    }
    if !cli::tem(argv, "--yes") {
        let n = plano.iter().filter(|r| r.ok).count();
        let resp = confirmar(&format!("Abrir {n} tab(s)? [s/N] "));
        if !matches!(
            resp.trim().to_lowercase().as_str(),
            "s" | "sim" | "y" | "yes"
        ) {
            out("cancelado".to_string());
            return Ok(1);
        }
    }
    let runner: &Runner<'_> = &run_real;
    let sleep_fn: &SleepFn<'_> = &sleep_real;
    let res = retomar(
        root,
        dados,
        maximo,
        backend.as_deref(),
        false,
        &Spawners {
            spawn_fn: None,
            tab_fn: None,
            runner,
            sleep_fn,
        },
    );
    for r in &res {
        out(format!(
            "{}: [{}] {}{}",
            if r.ok { "ok" } else { "erro" },
            r.tipo,
            r.alvo,
            r.erro
                .as_ref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default()
        ));
    }
    Ok(
        if res
            .iter()
            .all(|r| r.ok || r.erro.as_deref().unwrap_or("").starts_with("adiado"))
        {
            0
        } else {
            2
        },
    )
}

pub fn executar(args: &[String]) -> (String, String, i32) {
    let root = cli::valor(args, "--repo").map(PathBuf::from);
    if cli::tem(args, "--retomar") {
        let mut buf = String::new();
        let res: R<i32> = (|| {
            let r = main_root(root.as_deref())?;
            let dados = recolher(&r, None)?;
            let confirmar = |prompt: &str| {
                print!("{prompt}");
                std::io::stdout().flush().ok();
                let mut linha = String::new();
                std::io::stdin().read_line(&mut linha).unwrap_or(0);
                linha
            };
            cmd_retomar(args, &r, &dados, &confirmar, &mut |s| {
                buf.push_str(&s);
                buf.push('\n');
            })
        })();
        return match res {
            Ok(rc) => (buf, String::new(), rc),
            Err(e) => (buf, format!("erro: {e}\n"), 2),
        };
    }
    let stop = cli::tem(args, "--stop");
    let res: R<Option<String>> = (|| {
        let r = main_root(root.as_deref())?;
        let dados = recolher(&r, None)?;
        if stop {
            write_handoff(&r, &dados)?;
            Ok(None)
        } else {
            Ok(Some(formatar(&dados)))
        }
    })();
    match res {
        Ok(None) => (String::new(), String::new(), 0),
        Ok(Some(texto)) => {
            println!(
                "{}",
                if texto.is_empty() {
                    "sem pendentes"
                } else {
                    &texto
                }
            );
            (
                String::new(),
                String::new(),
                if texto.is_empty() { 0 } else { 1 },
            )
        }
        Err(e) => {
            if stop {
                (String::new(), String::new(), 0)
            } else {
                (String::new(), format!("erro: {e}\n"), 2)
            }
        }
    }
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = executar(args);
    print!("{out}");
    eprint!("{err}");
    rc as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use kf_test::env_guard::CentralRoot;

    fn dir_tmp(nome: &str) -> PathBuf {
        let p = kf_test::scratch(&format!("kf-pendentes-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn repo(nome: &str) -> (CentralRoot, PathBuf) {
        let central = CentralRoot::new(nome);
        let p = dir_tmp(nome);
        kf_test::git_command()
            .args(["init", "-q"])
            .arg(&p)
            .output()
            .unwrap();
        fs::create_dir_all(p.join(REPORTS).join("sp-fila")).unwrap();
        fs::write(p.join(REPORTS).join("sp-fila").join("rel.md"), "x").unwrap();
        let sp = central.join("p").join("Doing");
        fs::create_dir_all(&sp).unwrap();
        for slug in ["a", "b"] {
            fs::write(
                sp.join(format!("{slug}-2026-11-06.md")),
                format!("---\nstatus: Doing\nslug: {slug}\nproject: p\npriority: P2\n---\n# c\n"),
            )
            .unwrap();
        }
        (central, p)
    }

    fn fila(base: &Path) -> PathBuf {
        let f = base.join("fila.json");
        fs::write(&f, r#"{"sessoes": {"a": {"painel": "11"}}}"#).unwrap();
        f
    }

    #[test]
    fn untracked_reports_lista_e_ordena() {
        let (_central, r) = repo("untracked");
        assert_eq!(
            untracked_reports(&r).unwrap(),
            vec!["knowledge/infra/reports/sp-fila/rel.md"]
        );
    }

    #[test]
    fn doing_sem_painel_exclui_quem_tem_painel() {
        let (_central, r) = repo("sem-painel");
        let f = fila(&r);
        assert_eq!(doing_without_panel(Some(&f)).unwrap(), vec!["b"]);
        assert_eq!(
            doing_without_panel(Some(&r.join("nao-existe.json"))).unwrap(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn handoffs_ignora_o_proprio() {
        let (_central, r) = repo("handoffs");
        let pasta = sp_root(&r).join("handoffs");
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("2026-11-06-1900-x.md"), "h").unwrap();
        fs::write(pasta.join("2026-11-06-1901-pendentes.md"), "h").unwrap();
        fs::write(pasta.join("ack-stats.log"), "h").unwrap();
        fs::write(pasta.join("ack-x.pending"), "h").unwrap();
        assert_eq!(
            handoffs_to_consume(&r).unwrap(),
            vec!["2026-11-06-1900-x.md"]
        );
    }

    #[test]
    fn handoff_unico_e_sem_pendentes() {
        let (_central, r) = repo("handoff-unico");
        let f = fila(&r);
        let dados = recolher(&r, Some(&f)).unwrap();
        let p1 = write_handoff(&r, &dados).unwrap().unwrap();
        let txt = fs::read_to_string(&p1).unwrap();
        assert!(txt.contains("rel.md") && txt.contains("SPs Doing sem painel: b"));
        let p2 = write_handoff(&r, &dados).unwrap().unwrap();
        let n = fs::read_dir(p1.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with("-pendentes.md"))
            .count();
        assert_eq!(n, 1);
        assert!(p2.exists());
        assert!(write_handoff(&r, &Dados::default()).unwrap().is_none());
    }

    #[test]
    fn planear_e_dry_run_sem_efeitos() {
        let (_central, r) = repo("plano");
        let f = fila(&r);
        let dados = recolher(&r, Some(&f)).unwrap();
        let plano = planear(&r, &dados);
        assert_eq!(plano[0].tipo, "sp");
        assert_eq!(plano[0].alvo, "b");
        assert_eq!(plano[1].tipo, "reports");
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv, _| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((0, String::new(), String::new()))
        };
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let res = retomar(
            &r,
            &dados,
            3,
            Some("clipboard"),
            true,
            &Spawners {
                spawn_fn: None,
                tab_fn: None,
                runner,
                sleep_fn,
            },
        );
        assert!(chamadas.borrow().is_empty());
        assert!(res.iter().all(|x| x.ok && x.dry_run));
    }

    #[test]
    fn retomar_limite_max_e_falha_isolada() {
        let (_central, r) = repo("limite");
        let f = fila(&r);
        let mut dados = recolher(&r, Some(&f)).unwrap();
        dados.sps = vec!["b".into(), "c".into(), "d".into()];
        let abertos: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let spawn_fn: &SpawnFn<'_> = &|slugs, _backend, _maximo| {
            if slugs[0] == "b" {
                return vec![Resultado {
                    slug: "b".into(),
                    ok: false,
                    erro: Some("falhou".into()),
                }];
            }
            abertos.borrow_mut().push(slugs[0].clone());
            vec![Resultado {
                slug: slugs[0].clone(),
                ok: true,
                erro: None,
            }]
        };
        let tab_fn: &TabFn<'_> = &|_, _, _, _, _| Ok(Some("9".to_string()));
        let runner: &Runner<'_> = &|_, _| Ok((0, String::new(), String::new()));
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let res = retomar(
            &r,
            &dados,
            2,
            Some("herdr"),
            false,
            &Spawners {
                spawn_fn: Some(spawn_fn),
                tab_fn: Some(tab_fn),
                runner,
                sleep_fn,
            },
        );
        assert_eq!(*abertos.borrow(), vec!["c".to_string()]);
        assert!(!res[0].ok);
        assert!(res[1].ok);
        assert!(res[2..]
            .iter()
            .all(|x| x.erro.as_deref().unwrap_or("").starts_with("adiado")));
    }

    #[test]
    fn retomar_reports_escreve_handoff_e_abre_tab() {
        let (_central, r) = repo("reports");
        let f = fila(&r);
        let mut dados = recolher(&r, Some(&f)).unwrap();
        dados.sps = Vec::new();
        let alvos: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let tab_fn: &TabFn<'_> = &|_, _, alvo, _, _| {
            alvos.borrow_mut().push(alvo.to_string());
            Ok(Some("7".to_string()))
        };
        let runner: &Runner<'_> = &|_, _| Ok((0, String::new(), String::new()));
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let res = retomar(
            &r,
            &dados,
            3,
            Some("herdr"),
            false,
            &Spawners {
                spawn_fn: None,
                tab_fn: Some(tab_fn),
                runner,
                sleep_fn,
            },
        );
        assert_eq!(res[0].tipo, "reports");
        assert!(res[0].ok);
        let alvos = alvos.borrow();
        assert!(alvos[0].ends_with("-pendentes.md"));
        assert!(Path::new(&alvos[0]).is_file());
    }

    #[test]
    fn cmd_retomar_confirmacao() {
        let (_central, r) = repo("confirmacao");
        let f = fila(&r);
        let dados = recolher(&r, Some(&f)).unwrap();
        let mut out = String::new();
        let rc = cmd_retomar(
            &[
                "--retomar".to_string(),
                "--backend".to_string(),
                "clipboard".to_string(),
            ],
            &r,
            &dados,
            &|_| "n".to_string(),
            &mut |s| out.push_str(&s),
        )
        .unwrap();
        assert_eq!(rc, 1);
        assert!(out.contains("cancelado"));
        let rc = cmd_retomar(
            &["--retomar".to_string(), "--dry-run".to_string()],
            &r,
            &dados,
            &|_| panic!("não devia perguntar"),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(rc, 0);
    }

    #[test]
    fn spawn_kf_monta_o_comando_e_le_o_json() {
        KF_FALSO.with(|f| *f.borrow_mut() = Some("kf-fake".to_string()));
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let saida =
            json!([{"slug": "b", "ok": true, "painel": "9", "worktree": "/wt"}]).to_string();
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((0, saida.clone(), String::new()))
        };
        let out = spawn_kf(&["b".to_string()], Some("herdr"), 2, runner);
        assert_eq!(out[0].slug, "b");
        assert!(out[0].ok);
        assert_eq!(
            chamadas.borrow()[0],
            vec![
                "kf-fake",
                "sp-handoff",
                "--spawn",
                "b",
                "--backend",
                "herdr",
                "--max",
                "2",
                "--json"
            ]
        );
        KF_FALSO.with(|f| *f.borrow_mut() = None);
    }

    #[test]
    fn spawn_kf_omite_backend_ausente_e_varios_slugs() {
        KF_FALSO.with(|f| *f.borrow_mut() = Some("kf-fake".to_string()));
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((0, "[]".to_string(), String::new()))
        };
        spawn_kf(&["b".to_string(), "c".to_string()], None, 3, runner);
        assert_eq!(
            chamadas.borrow()[0],
            vec![
                "kf-fake",
                "sp-handoff",
                "--spawn",
                "b",
                "c",
                "--max",
                "3",
                "--json"
            ]
        );
        KF_FALSO.with(|f| *f.borrow_mut() = None);
    }

    #[test]
    fn spawn_kf_rc_falhado_devolve_erros_sem_excecao() {
        KF_FALSO.with(|f| *f.borrow_mut() = Some("kf-fake".to_string()));
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((1, String::new(), "boom".to_string()))
        };
        let out = spawn_kf(&["b".to_string(), "c".to_string()], Some("tmux"), 2, runner);
        assert_eq!(out[0].slug, "b");
        assert_eq!(out[1].slug, "c");
        assert!(out
            .iter()
            .all(|r| !r.ok && r.erro.as_deref() == Some("boom")));
        KF_FALSO.with(|f| *f.borrow_mut() = None);
    }

    #[test]
    fn spawn_kf_saida_invalida_devolve_erro_por_slug() {
        KF_FALSO.with(|f| *f.borrow_mut() = Some("kf-fake".to_string()));
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((1, "sem json".to_string(), String::new()))
        };
        let out = spawn_kf(&["b".to_string()], Some("tmux"), 1, runner);
        assert!(!out[0].ok);
        assert!(out[0].erro.as_deref().unwrap().contains("sem json"));
        KF_FALSO.with(|f| *f.borrow_mut() = None);
    }

    #[test]
    fn retomar_sem_spawn_fn_usa_o_kf() {
        KF_FALSO.with(|f| *f.borrow_mut() = Some("kf-fake".to_string()));
        let (_central, r) = repo("spawn-default");
        let f = fila(&r);
        let dados = recolher(&r, Some(&f)).unwrap();
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((
                0,
                r#"[{"slug": "b", "ok": true}]"#.to_string(),
                String::new(),
            ))
        };
        let tab_fn: &TabFn<'_> = &|_, _, _, _, _| Ok(Some("7".to_string()));
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let res = retomar(
            &r,
            &dados,
            3,
            Some("herdr"),
            false,
            &Spawners {
                spawn_fn: None,
                tab_fn: Some(tab_fn),
                runner,
                sleep_fn,
            },
        );
        assert_eq!(
            chamadas.borrow()[0],
            vec![
                "kf-fake",
                "sp-handoff",
                "--spawn",
                "b",
                "--backend",
                "herdr",
                "--max",
                "1",
                "--json"
            ]
        );
        assert!(res[0].ok);
        KF_FALSO.with(|f| *f.borrow_mut() = None);
    }

    struct FakeRun {
        calls: RefCell<Vec<Vec<String>>>,
        screen: RefCell<Option<String>>,
        typed: RefCell<String>,
    }

    impl FakeRun {
        fn novo(screen: Option<&str>) -> Self {
            FakeRun {
                calls: RefCell::new(Vec::new()),
                screen: RefCell::new(screen.map(String::from)),
                typed: RefCell::new(String::new()),
            }
        }
    }

    fn fake_call(run: &FakeRun, argv: &[String]) -> R<(i32, String, String)> {
        run.calls.borrow_mut().push(argv.to_vec());
        let dois: Vec<String> = argv.iter().take(2).cloned().collect();
        let res = match dois.as_slice() {
            [a, b] if a == "tmux" && b == "split-window" => (0, "%9\n".to_string(), String::new()),
            [a, b] if a == "tmux" && b == "send-keys" => {
                if argv.contains(&"-l".to_string()) {
                    *run.typed.borrow_mut() = argv.last().cloned().unwrap_or_default();
                } else {
                    *run.typed.borrow_mut() = String::new();
                }
                (0, String::new(), String::new())
            }
            [a, b] if a == "tmux" && b == "capture-pane" => {
                let s = run
                    .screen
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| format!("❯ {}", *run.typed.borrow()));
                (0, s, String::new())
            }
            _ => (0, String::new(), String::new()),
        };
        Ok(res)
    }

    #[test]
    fn spawn_pane_tmux_divide_o_painel() {
        let run = FakeRun::novo(None);
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| fake_call(&run, argv);
        let id = spawn_pane("tmux", Path::new("/wt/x"), runner, &["claude".to_string()]).unwrap();
        assert_eq!(id, "%9");
        let calls = run.calls.borrow();
        assert_eq!(
            &calls[0][..2],
            &["tmux".to_string(), "split-window".to_string()]
        );
    }

    #[test]
    fn spawn_pane_backend_desconhecido_falha() {
        let run = FakeRun::novo(None);
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| fake_call(&run, argv);
        let e = spawn_pane(
            "clipboard",
            Path::new("/wt/x"),
            runner,
            &["claude".to_string()],
        )
        .unwrap_err();
        assert!(e.contains("não abre painéis"));
    }

    #[test]
    fn pronto_aceita_claude_e_pi() {
        assert!(pronto("❯ "));
        assert!(pronto("  ❯ /michi --auto x"));
        assert!(pronto("0.0%/1.0M (openrouter) x"));
        assert!(pronto("x [Extensions]"));
        assert!(!pronto("a carregar…"));
    }

    #[test]
    fn wait_prompt_desiste_sem_prompt() {
        let run = FakeRun::novo(Some("a carregar"));
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| fake_call(&run, argv);
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let e = wait_prompt("tmux", "%1", runner, sleep_fn).unwrap_err();
        assert!(e.contains("não ficou pronto"));
    }

    #[test]
    fn wait_prompt_pi_trust_e_rodape() {
        let ecras: RefCell<Vec<String>> = RefCell::new(vec![
            "Trust project folder?\n→ Trust".to_string(),
            "a carregar".to_string(),
            "0.0%/1.0M (openrouter) x".to_string(),
        ]);
        let chamadas: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| {
            if argv
                .iter()
                .any(|a| a == "capture-pane" || a == "get-text" || a == "read")
            {
                let s = ecras.borrow_mut().remove(0);
                return Ok((0, s, String::new()));
            }
            chamadas.borrow_mut().push(argv.to_vec());
            Ok((0, String::new(), String::new()))
        };
        let sleep_fn: &SleepFn<'_> = &|_| {};
        wait_prompt("tmux", "%1", runner, sleep_fn).unwrap();
        assert_eq!(chamadas.borrow().len(), 1);
    }

    #[test]
    fn enter_perdido_esgota_tentativas_e_fica_em_erro() {
        let run = FakeRun::novo(Some("❯ /michi --auto x"));
        let runner: &Runner<'_> = &|argv: &[String], _: &[(String, String)]| fake_call(&run, argv);
        let sleep_fn: &SleepFn<'_> = &|_| {};
        let e = send_line("tmux", "%9", "/michi --auto x", runner, sleep_fn).unwrap_err();
        assert!(e.contains("Enter não submeteu"));
        let n = run
            .calls
            .borrow()
            .iter()
            .filter(|c| {
                *c == &vec![
                    "tmux".to_string(),
                    "send-keys".to_string(),
                    "-t".to_string(),
                    "%9".to_string(),
                    "Enter".to_string(),
                ]
            })
            .count();
        assert_eq!(n, ENTER_TRIES);
    }
}
