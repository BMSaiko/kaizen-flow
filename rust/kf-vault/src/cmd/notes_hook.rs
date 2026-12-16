//! `kf notes-hook --hook [--stamp PATH] [--repo DIR]`: hook SessionStart das notas periódicas.
//! Referência: `scripts/notes-hook`. Corre o backfill Python (`scripts/periodic-notes/backfill --ate-ontem`)
//! no máximo 1x/dia, completa a diária de ontem e faz commit autónomo das notas.
//! Só corre no ramo master; nunca bloqueia o arranque: rc 0 sempre, o selo só é gravado quando o backfill termina bem.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use regex::Regex;

const PY: &str = "py";

use crate::cli;
use crate::root::vault_root;
use crate::tempo;

type R<T> = Result<T, String>;
type Commits = Vec<(String, String)>;
type RunRes = Result<(i32, String, String), String>;
type Runner<'a> = dyn Fn(&[String], &Path, u64) -> RunRes + 'a;
type NotaFn<'a> = dyn Fn(&str) -> R<String> + 'a;

const TIMEOUT: u64 = 30;
const COMMIT_TIMEOUT: u64 = 180;
const SECRET_RE: &str = r"(?i)token|passw|secret|api[-_ ]?key|sk-[A-Za-z0-9]";
const ITEM_RE: &str = r"^- `([0-9a-f]+)` (.*?)(?: \(×\d+\))?\s*$";
const SECCAO_COMMITS: &str = "## Commits Principais";

fn kf_bin() -> String {
    std::env::var("KF_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "kf".into())
}

fn run_hidden(cmd: &[String], cwd: &Path, timeout: u64) -> Result<(i32, String, String), String> {
    let Some((prog, rest)) = cmd.split_first() else {
        return Err("comando vazio".to_string());
    };
    let mut child = Command::new(prog)
        .args(rest)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("OSError: {e}"))?;
    let (tx_out, rx_out) = mpsc::channel();
    let (tx_err, rx_err) = mpsc::channel();
    if let Some(mut so) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = so.read_to_end(&mut b);
            let _ = tx_out.send(b);
        });
    }
    if let Some(mut se) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = se.read_to_end(&mut b);
            let _ = tx_err.send(b);
        });
    }
    let limite = Instant::now() + Duration::from_secs(timeout);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            let out = rx_out
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_default();
            let err = rx_err
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_default();
            return Ok((
                status.code().unwrap_or(-1),
                String::from_utf8_lossy(&out).into_owned(),
                String::from_utf8_lossy(&err).into_owned(),
            ));
        }
        if Instant::now() >= limite {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("TimeoutExpired: {} s", timeout));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn git(repo: &Path, args: &[&str]) -> R<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("OSError: {e}"))?;
    if !o.status.success() {
        let msg = String::from_utf8_lossy(&o.stderr).trim().to_string();
        return Err(format!("git {}: {}", args.join(" "), msg));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn current_branch(repo: &Path) -> R<String> {
    Ok(git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])?
        .trim()
        .to_string())
}

fn commits(repo: &Path, day: &str) -> R<Vec<(String, String)>> {
    let out = git(
        repo,
        &[
            "log",
            &format!("--since={day} 00:00:00"),
            &format!("--until={day} 23:59:59"),
            "--reverse",
            "--format=%h%x09%s",
        ],
    )?;
    let re = Regex::new(SECRET_RE).map_err(|e| e.to_string())?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(_, s)| !re.is_match(s))
        .map(|(h, s)| (h.to_string(), s.to_string()))
        .collect())
}

fn daily_path(repo: &Path, day: &str) -> PathBuf {
    let (ano, mes, dia) = parse_data(day).unwrap_or((0, 0, 0));
    let semana = (dia + 6) / 7;
    repo.join("knowledge")
        .join("periodic")
        .join("daily")
        .join(format!("{ano:04}"))
        .join(format!("{mes:02}"))
        .join(format!("W{semana}"))
        .join(format!("{day}.md"))
}

fn parse_data(s: &str) -> Option<(i64, i64, i64)> {
    let mut partes = s.split('-');
    let ano = partes.next()?.parse().ok()?;
    let mes = partes.next()?.parse().ok()?;
    let dia = partes.next()?.parse().ok()?;
    if partes.next().is_some() || !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    Some((ano, mes, dia))
}

fn hoje() -> String {
    let (ano, mes, dia) = tempo::data(tempo::agora());
    format!("{ano:04}-{mes:02}-{dia:02}")
}

fn ontem(today: &str) -> R<String> {
    let (ano, mes, dia) = parse_data(today).ok_or(format!("data inválida: {today}"))?;
    let dias = tempo::data_para_dias(ano, mes, dia) - 1;
    let (a, m, d) = tempo::data_de_dias(dias);
    Ok(format!("{a:04}-{m:02}-{d:02}"))
}

fn completar_ontem(
    _repo: &Path,
    today: &str,
    commits_fn: &dyn Fn(&str) -> R<Commits>,
    daily_fn: &dyn Fn(&str) -> PathBuf,
) -> R<usize> {
    let day = ontem(today)?;
    let path = daily_fn(&day);
    if !path.exists() {
        return Ok(0);
    }
    let data = fs::read(&path).map_err(|e| format!("OSError: {}: {e}", path.display()))?;
    let eol = if data.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let texto = String::from_utf8_lossy(&data).into_owned();
    let mut lines: Vec<String> = texto.split(eol).map(String::from).collect();
    let item = Regex::new(ITEM_RE).map_err(|e| e.to_string())?;
    let mut hashes: Vec<String> = Vec::new();
    let mut subjects: Vec<String> = Vec::new();
    for ln in &lines {
        if let Some(caps) = item.captures(ln) {
            hashes.push(caps[1].to_string());
            subjects.push(caps[2].to_string());
        }
    }
    let rows: Commits = commits_fn(&day)?
        .into_iter()
        .filter(|(h, s)| !hashes.contains(h) && !subjects.contains(s))
        .collect();
    if rows.is_empty() {
        return Ok(0);
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for (_, s) in &rows {
        match counts.iter_mut().find(|(k, _)| k == s) {
            Some((_, n)) => *n += 1,
            None => counts.push((s.clone(), 1)),
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut new: Vec<String> = Vec::new();
    for (h, s) in &rows {
        if !seen.contains(s) {
            seen.push(s.clone());
            let n = counts
                .iter()
                .find(|(k, _)| k == s)
                .map(|(_, n)| *n)
                .unwrap_or(1);
            if n == 1 {
                new.push(format!("- `{h}` {s}"));
            } else {
                new.push(format!("- `{h}` {s} (×{n})"));
            }
        }
    }
    let Some(start) = lines.iter().position(|l| l == SECCAO_COMMITS) else {
        return Ok(0);
    };
    let mut end = lines.len();
    if let Some(p) = lines[(start + 1)..]
        .iter()
        .position(|l| l.starts_with("## "))
    {
        end = start + 1 + p;
    }
    while end > start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    for (i, ln) in new.iter().enumerate() {
        lines.insert(end + i, ln.clone());
    }
    fs::write(&path, lines.join(eol).into_bytes())
        .map_err(|e| format!("OSError: {}: {e}", path.display()))?;
    Ok(new.len())
}

fn commit_notas(repo: &Path, today: &str) -> R<String> {
    let exe = kf_bin();
    let cmd = vec![
        exe,
        "auto-commit".to_string(),
        "--prefix".to_string(),
        "knowledge/periodic".to_string(),
        "-m".to_string(),
        format!("vault: notas periódicas {today}"),
    ];
    let (_, stdout, _) = run_hidden(&cmd, repo, COMMIT_TIMEOUT)?;
    Ok(stdout.trim().to_string())
}

#[allow(clippy::too_many_arguments)]
fn run_hook(
    repo: &Path,
    stamp: &Path,
    today: &str,
    branch_fn: &dyn Fn() -> R<String>,
    runner: &Runner<'_>,
    completar_fn: &dyn Fn(&str) -> R<usize>,
    commit_fn: Option<&NotaFn<'_>>,
) -> i32 {
    let res: R<i32> = (|| {
        if stamp.exists() {
            let txt = fs::read_to_string(stamp)
                .map_err(|e| format!("OSError: {}: {e}", stamp.display()))?;
            if txt.trim() == today {
                return Ok(0);
            }
        }
        if branch_fn()? != "master" {
            return Ok(0);
        }
        let backfill = repo
            .join("scripts")
            .join("periodic-notes")
            .join(format!("backfill.{PY}"));
        let cmd = vec![
            "python3".to_string(),
            "-I".to_string(),
            backfill.to_string_lossy().into_owned(),
            "--ate-ontem".to_string(),
        ];
        let r = runner(&cmd, repo, TIMEOUT)?;
        if r.0 != 0 {
            println!("notes-hook: backfill falhou (rc {}); selo não gravado", r.0);
            return Ok(0);
        }
        match completar_fn(today) {
            Ok(n) => {
                if n > 0 {
                    println!("notes-hook: diária de ontem +{} commit(s)", n);
                }
            }
            Err(e) => println!("notes-hook: completar ontem: {e}"),
        }
        fs::write(stamp, today).map_err(|e| format!("OSError: {}: {e}", stamp.display()))?;
        if let Some(cf) = commit_fn {
            let msg = cf(today)?;
            if !msg.is_empty() {
                println!("notes-hook: {msg}");
            }
        }
        let out: Vec<&str> = r.1.trim().split('\n').filter(|l| !l.is_empty()).collect();
        if out.is_empty() {
            println!("notes-hook: nada a fazer");
        } else {
            println!("notes-hook: {} nota(s) escrita(s)", out.len());
        }
        Ok(0)
    })();
    match res {
        Ok(rc) => rc,
        Err(e) => {
            println!("notes-hook: {e}");
            0
        }
    }
}

pub fn executar(args: &[String]) -> (String, String, i32) {
    if !cli::tem(args, "--hook") {
        return (
            String::new(),
            "uso: kf notes-hook --hook [--stamp PATH] [--repo DIR]\n".to_string(),
            2,
        );
    }
    let repo = cli::valor(args, "--repo")
        .map(PathBuf::from)
        .unwrap_or_else(vault_root);
    let stamp = cli::valor(args, "--stamp")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join(".notes-hook.stamp"));
    let today = hoje();
    let rc = run_hook(
        &repo,
        &stamp,
        &today,
        &|| current_branch(&repo),
        &run_hidden,
        &|t| completar_ontem(&repo, t, &|d| commits(&repo, d), &|d| daily_path(&repo, d)),
        Some(&|t| commit_notas(&repo, t)),
    );
    (String::new(), String::new(), rc)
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
    use std::cell::RefCell;

    const TODAY: &str = "2026-11-03";

    struct Ambiente {
        chamadas: RefCell<Vec<Vec<String>>>,
        rc: i32,
        exc: Option<String>,
    }

    impl Ambiente {
        fn novo() -> Self {
            Ambiente {
                chamadas: RefCell::new(Vec::new()),
                rc: 0,
                exc: None,
            }
        }
    }

    fn dir_tmp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kf-notes-hook-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn go(
        base: &Path,
        stamp_text: Option<&str>,
        branch: &str,
        amb: &Ambiente,
    ) -> (i32, Vec<Vec<String>>, PathBuf) {
        let stamp = base.join(".notes-hook.stamp");
        if let Some(t) = stamp_text {
            fs::write(&stamp, t).unwrap();
        }
        let runner =
            |cmd: &[String], _cwd: &Path, _timeout: u64| -> Result<(i32, String, String), String> {
                amb.chamadas.borrow_mut().push(cmd.to_vec());
                if let Some(e) = &amb.exc {
                    return Err(e.clone());
                }
                Ok((amb.rc, String::new(), String::new()))
            };
        let rc = run_hook(
            base,
            &stamp,
            TODAY,
            &|| Ok(branch.to_string()),
            &runner,
            &|_| Ok(0),
            None,
        );
        (rc, amb.chamadas.borrow().clone(), stamp)
    }

    #[test]
    fn sem_selo_corre_e_grava_selo() {
        let base = dir_tmp("sem-selo");
        let amb = Ambiente::novo();
        let (rc, chamadas, stamp) = go(&base, None, "master", &amb);
        assert_eq!(rc, 0);
        assert_eq!(chamadas.len(), 1);
        assert_eq!(fs::read_to_string(&stamp).unwrap().trim(), "2026-11-03");
    }

    #[test]
    fn selo_de_hoje_nao_corre() {
        let base = dir_tmp("selo-hoje");
        let amb = Ambiente::novo();
        let (rc, chamadas, _) = go(&base, Some("2026-11-03"), "master", &amb);
        assert_eq!(rc, 0);
        assert!(chamadas.is_empty());
    }

    #[test]
    fn selo_antigo_corre_e_atualiza() {
        let base = dir_tmp("selo-antigo");
        let amb = Ambiente::novo();
        let (_, chamadas, stamp) = go(&base, Some("2026-11-02"), "master", &amb);
        assert_eq!(chamadas.len(), 1);
        assert_eq!(fs::read_to_string(&stamp).unwrap().trim(), "2026-11-03");
    }

    #[test]
    fn fora_do_master_sai_em_silencio_sem_selo() {
        let base = dir_tmp("fora-master");
        let amb = Ambiente::novo();
        let (rc, chamadas, stamp) = go(&base, None, "agent/x", &amb);
        assert_eq!(rc, 0);
        assert!(chamadas.is_empty());
        assert!(!stamp.exists());
    }

    #[test]
    fn backfill_com_erro_nao_grava_selo() {
        let base = dir_tmp("backfill-erro");
        let mut amb = Ambiente::novo();
        amb.rc = 1;
        let (rc, chamadas, stamp) = go(&base, None, "master", &amb);
        assert_eq!(rc, 0);
        assert_eq!(chamadas.len(), 1);
        assert!(!stamp.exists());
    }

    #[test]
    fn timeout_nao_grava_selo_e_rc_zero() {
        let base = dir_tmp("timeout");
        let mut amb = Ambiente::novo();
        amb.exc = Some("TimeoutExpired: 30 s".to_string());
        let (rc, _chamadas, stamp) = go(&base, None, "master", &amb);
        assert_eq!(rc, 0);
        assert!(!stamp.exists());
    }

    #[test]
    fn comando_chama_backfill_sem_datas_nem_force() {
        let base = dir_tmp("cmd-backfill");
        let amb = Ambiente::novo();
        let (_, chamadas, _) = go(&base, None, "master", &amb);
        let cmd = chamadas[0].join(" ");
        assert!(cmd.contains(&format!("backfill.{PY}")));
        assert!(!cmd.contains("--force"));
    }

    #[test]
    fn comando_usa_ate_ontem() {
        let base = dir_tmp("cmd-ate-ontem");
        let amb = Ambiente::novo();
        let (_, chamadas, _) = go(&base, None, "master", &amb);
        assert!(chamadas[0].iter().any(|a| a == "--ate-ontem"));
    }

    const HEAD: &str = "---\nname: '2026-11-02'\n---\n\n# Daily\n\n## Resumo\n\n2 commits.\n\n## Commits Principais\n\n";

    fn daily(base: &Path, body: &str, eol: &str) -> PathBuf {
        let p = base.join("2026-11-02.md");
        fs::write(
            &p,
            (HEAD.to_string() + body).replace('\n', eol).into_bytes(),
        )
        .unwrap();
        p
    }

    fn complete(base: &Path, rows: Vec<(&str, &str)>, p: &Path) -> R<usize> {
        let rows: Vec<(String, String)> = rows
            .into_iter()
            .map(|(h, s)| (h.to_string(), s.to_string()))
            .collect();
        completar_ontem(base, TODAY, &|_| Ok(rows.clone()), &|_| p.to_path_buf())
    }

    #[test]
    fn acrescenta_commits_em_falta_antes_da_seccao_seguinte() {
        let base = dir_tmp("acrescenta");
        let p = daily(&base, "- `a1` feat: um\n\n## Pendente\n\n- x\n", "\n");
        let n = complete(&base, vec![("a1", "feat: um"), ("b2", "fix: dois")], &p).unwrap();
        let txt = fs::read_to_string(&p).unwrap();
        assert_eq!(n, 1);
        assert!(txt.find("- `b2` fix: dois").unwrap() < txt.find("## Pendente").unwrap());
        assert!(txt.contains("2 commits."));
    }

    #[test]
    fn idempotente() {
        let base = dir_tmp("idempotente");
        let p = daily(&base, "- `a1` feat: um\n", "\n");
        let rows = vec![("a1", "feat: um"), ("b2", "fix: dois")];
        complete(&base, rows.clone(), &p).unwrap();
        let antes = fs::read(&p).unwrap();
        assert_eq!(complete(&base, rows, &p).unwrap(), 0);
        assert_eq!(fs::read(&p).unwrap(), antes);
    }

    #[test]
    fn assunto_colapsado_conta_como_presente() {
        let base = dir_tmp("colapsado");
        let p = daily(&base, "- `a1` atlas: sync (×3)\n", "\n");
        let rows = vec![
            ("a1", "atlas: sync"),
            ("a2", "atlas: sync"),
            ("a3", "atlas: sync"),
        ];
        assert_eq!(complete(&base, rows, &p).unwrap(), 0);
    }

    #[test]
    fn em_falta_repetidos_colapsam() {
        let base = dir_tmp("repetidos");
        let p = daily(&base, "- `a1` feat: um\n", "\n");
        complete(
            &base,
            vec![("a1", "feat: um"), ("b1", "x: y"), ("b2", "x: y")],
            &p,
        )
        .unwrap();
        assert!(fs::read_to_string(&p).unwrap().contains("- `b1` x: y (×2)"));
    }

    #[test]
    fn preserva_crlf() {
        let base = dir_tmp("crlf");
        let p = daily(&base, "- `a1` feat: um\n", "\r\n");
        complete(&base, vec![("a1", "feat: um"), ("b2", "fix: dois")], &p).unwrap();
        let b = fs::read(&p).unwrap();
        let nl = b.iter().filter(|c| **c == b'\n').count();
        let crlf = b.windows(2).filter(|w| *w == b"\r\n").count();
        assert_eq!(nl, crlf);
    }

    #[test]
    fn sem_diaria_nao_cria_nada() {
        let base = dir_tmp("sem-diaria");
        let p = base.join("nao-existe.md");
        assert_eq!(complete(&base, vec![("a1", "feat: um")], &p).unwrap(), 0);
        assert!(!p.exists());
    }

    #[test]
    fn hook_chama_completar_depois_do_backfill() {
        let base = dir_tmp("ordem");
        let ev: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let stamp = base.join(".s");
        run_hook(
            &base,
            &stamp,
            TODAY,
            &|| Ok("master".to_string()),
            &|cmd: &[String], _cwd: &Path, _timeout: u64| {
                ev.borrow_mut().push(cmd.join(" "));
                Ok((0, String::new(), String::new()))
            },
            &|_| {
                ev.borrow_mut().push("c".to_string());
                Ok(0)
            },
            None,
        );
        let ev = ev.borrow();
        assert_eq!(ev.last().map(String::as_str), Some("c"));
        assert_eq!(ev.len(), 2);
    }

    #[test]
    fn hook_erro_em_completar_nao_bloqueia_selo() {
        let base = dir_tmp("erro-completar");
        let stamp = base.join(".s");
        let rc = run_hook(
            &base,
            &stamp,
            TODAY,
            &|| Ok("master".to_string()),
            &|_cmd: &[String], _cwd: &Path, _timeout: u64| Ok((0, String::new(), String::new())),
            &|_| Err("OSError: x".to_string()),
            None,
        );
        assert_eq!(rc, 0);
        assert!(stamp.exists());
    }

    #[test]
    fn uso_sem_hook_rc_2() {
        let (out, err, rc) = executar(&[]);
        assert!(out.is_empty());
        assert!(err.contains("uso:"));
        assert_eq!(rc, 2);
    }

    #[test]
    fn data_para_dias_ida_e_volta() {
        assert_eq!(
            tempo::data_de_dias(tempo::data_para_dias(2026, 11, 3)),
            (2026, 11, 3)
        );
        assert_eq!(
            tempo::data_de_dias(tempo::data_para_dias(2026, 3, 1) - 1),
            (2026, 2, 28)
        );
        assert_eq!(
            tempo::data_de_dias(tempo::data_para_dias(2024, 3, 1) - 1),
            (2024, 2, 29)
        );
    }

    #[test]
    fn ontem_calcular() {
        assert_eq!(ontem("2026-11-03").unwrap(), "2026-11-02");
        assert_eq!(ontem("2026-03-01").unwrap(), "2026-02-28");
        assert_eq!(ontem("2024-03-01").unwrap(), "2024-02-29");
        assert!(ontem("lixo").is_err());
    }

    #[test]
    fn daily_path_semana() {
        let p = daily_path(Path::new("/v"), "2026-11-03");
        assert_eq!(
            p.to_string_lossy(),
            "/v/knowledge/periodic/daily/2026/11/W1/2026-11-03.md"
        );
        let p = daily_path(Path::new("/v"), "2026-11-15");
        assert!(p.to_string_lossy().ends_with("2026/11/W3/2026-11-15.md"));
    }
}
