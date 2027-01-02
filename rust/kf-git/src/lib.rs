use std::cell::RefCell;
#[cfg(test)]
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

pub const GIT_TIMEOUT_SECS: u64 = 60;
pub const PUSH_TIMEOUT_SECS: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn command() -> Command {
    Command::new("git")
}

pub fn command_in(dir: impl AsRef<OsStr>) -> Command {
    let mut command = command();
    command.arg("-C").arg(dir);
    command
}

thread_local! {
    static READS: RefCell<Option<HashMap<ReadKey, std::process::Output>>> =
        const { RefCell::new(None) };
}

type ReadKey = (OsString, Vec<String>);

pub struct ReadCache(());

impl Drop for ReadCache {
    fn drop(&mut self) {
        READS.with(|reads| *reads.borrow_mut() = None);
    }
}

#[must_use]
pub fn cache_reads() -> ReadCache {
    READS.with(|reads| *reads.borrow_mut() = Some(HashMap::new()));
    ReadCache(())
}

fn is_read(args: &[&str]) -> bool {
    matches!(
        args,
        ["rev-parse", ..] | ["worktree", "list", ..] | ["config", "--get" | "--get-regexp", ..]
    )
}

pub fn output_in(dir: impl AsRef<OsStr>, args: &[&str]) -> std::io::Result<std::process::Output> {
    let dir = dir.as_ref();
    let run = || command_in(dir).args(args).output();
    if !is_read(args) {
        return run();
    }
    let key = (
        dir.to_os_string(),
        args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
    );
    if let Some(hit) = READS.with(|reads| reads.borrow().as_ref()?.get(&key).cloned()) {
        return Ok(hit);
    }
    let output = run()?;
    READS.with(|reads| {
        if let Some(map) = reads.borrow_mut().as_mut() {
            map.insert(key, output.clone());
        }
    });
    Ok(output)
}

pub fn default_branch(dir: impl AsRef<OsStr>) -> String {
    let dir = dir.as_ref();
    let remote_head = stdout_in(
        dir,
        &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
    )
    .and_then(|name| name.trim().strip_prefix("origin/").map(str::to_string))
    .filter(|name| !name.is_empty());
    if let Some(name) = remote_head {
        return name;
    }
    let exists = |name: &str| {
        [
            format!("refs/remotes/origin/{name}"),
            format!("refs/heads/{name}"),
        ]
        .iter()
        .any(|r| stdout_in(dir, &["rev-parse", "--verify", "-q", r]).is_some())
    };
    if !exists("main") && exists("master") {
        "master".into()
    } else {
        "main".into()
    }
}

pub fn stdout_in(dir: impl AsRef<OsStr>, args: &[&str]) -> Option<String> {
    let out = output_in(dir, args).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn trimmed_stdout_in(dir: impl AsRef<OsStr>, args: &[&str]) -> Option<String> {
    stdout_in(dir, args).map(|text| text.trim().to_string())
}

pub type Runner<'a> = &'a dyn Fn(&[String]) -> std::io::Result<Output>;

fn cache() -> &'static Mutex<HashMap<Vec<String>, Output>> {
    static CACHE: OnceLock<Mutex<HashMap<Vec<String>, Output>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn system_runner(argv: &[String]) -> std::io::Result<Output> {
    let out = Command::new(&argv[0]).args(&argv[1..]).output()?;
    Ok(Output {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

pub(crate) fn push_timeout(argv: &[String]) -> u64 {
    if argv.get(3).map(|s| s.as_str()) == Some("push") {
        PUSH_TIMEOUT_SECS
    } else {
        GIT_TIMEOUT_SECS
    }
}

#[cfg(unix)]
fn kill_tree(child: &mut std::process::Child) {
    let group = format!("-{}", child.id());
    let _ = Command::new("kill")
        .args(["-KILL", "--", &group])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(unix))]
fn kill_tree(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub(crate) fn system_runner_timeout(argv: &[String], secs: u64) -> std::io::Result<Output> {
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let oh = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut buf);
        }
        buf
    });
    let eh = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_end(&mut buf);
        }
        buf
    });
    let fim = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let mut esgotado = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(-1),
            Ok(None) => {
                if std::time::Instant::now() >= fim {
                    kill_tree(&mut child);
                    esgotado = true;
                    break -1;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(_) => {
                kill_tree(&mut child);
                esgotado = true;
                break -1;
            }
        }
    };
    let stdout = String::from_utf8_lossy(&oh.join().unwrap_or_default()).into_owned();
    let mut stderr = String::from_utf8_lossy(&eh.join().unwrap_or_default()).into_owned();
    if esgotado && stderr.trim().is_empty() {
        stderr = format!("timed out after {secs}s\n");
    }
    Ok(Output {
        code,
        stdout,
        stderr,
    })
}

pub(crate) fn system_runner_timed(argv: &[String]) -> std::io::Result<Output> {
    system_runner_timeout(argv, push_timeout(argv))
}

pub(crate) fn changed_under(repo: &str, prefixes: &[String], runner: Runner) -> Vec<String> {
    let mut args: Vec<&str> = vec!["status", "--porcelain", "-uall", "--"];
    args.extend(prefixes.iter().map(|p| p.as_str()));
    match run_with(repo, &args, runner, false) {
        Ok(o) => o
            .stdout
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let mut p = l.get(3..).unwrap_or("").trim().trim_matches('"');
                if let Some((_, destino)) = p.split_once(" -> ") {
                    p = destino;
                }
                p.to_string()
            })
            .filter(|p| !p.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn falha(e: std::io::Error) -> Output {
    Output {
        code: 1,
        stdout: String::new(),
        stderr: e.to_string(),
    }
}

fn resumo(o: &Output) -> String {
    let texto = if o.stderr.trim().is_empty() {
        &o.stdout
    } else {
        &o.stderr
    };
    texto.trim().chars().take(200).collect()
}

pub(crate) fn auto_commit(repo: &str, paths: &[String], message: &str, runner: Runner) -> String {
    if paths.is_empty() {
        return String::new();
    }
    if current_branch(repo, runner) != "master" {
        return "auto-commit: fora de master, ignorado".into();
    }
    let mut add: Vec<&str> = vec!["add", "--"];
    add.extend(paths.iter().map(|p| p.as_str()));
    let _ = run_with(repo, &add, runner, false);
    let mut commit: Vec<&str> = vec!["commit", "-q", "-m", message, "--"];
    commit.extend(paths.iter().map(|p| p.as_str()));
    let c = match run_with(repo, &commit, runner, false) {
        Ok(o) => o,
        Err(e) => return format!("auto-commit: commit falhou: {}", resumo(&falha(e))),
    };
    if c.code != 0 {
        return format!("auto-commit: commit falhou: {}", resumo(&c));
    }
    let p = match run_with(repo, &["push"], runner, false) {
        Ok(o) => o,
        Err(e) => {
            return format!(
                "auto-commit: commit feito, push falhou: {}",
                resumo(&falha(e))
            )
        }
    };
    if p.code != 0 {
        return format!("auto-commit: commit feito, push falhou: {}", resumo(&p));
    }
    format!(
        "auto-commit: {} ficheiro(s) commitados e enviados",
        paths.len()
    )
}

pub fn run_cli(args: &[String]) -> (String, String, i32) {
    let mut repo = ".".to_string();
    let mut prefixes: Vec<String> = Vec::new();
    let mut message: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo" => match it.next() {
                Some(v) => repo = v.clone(),
                None => {
                    return (
                        String::new(),
                        "kf auto-commit: falta o valor de --repo\n".into(),
                        2,
                    )
                }
            },
            "--prefix" => match it.next() {
                Some(v) => prefixes.push(v.clone()),
                None => {
                    return (
                        String::new(),
                        "kf auto-commit: falta o valor de --prefix\n".into(),
                        2,
                    )
                }
            },
            "-m" | "--message" => match it.next() {
                Some(v) => message = Some(v.clone()),
                None => {
                    return (
                        String::new(),
                        "kf auto-commit: falta o valor de -m\n".into(),
                        2,
                    )
                }
            },
            other => {
                return (
                    String::new(),
                    format!("kf auto-commit: argumento inesperado: {other}\n"),
                    2,
                )
            }
        }
    }
    let message = match message {
        Some(m) if !m.is_empty() => m,
        _ => return (String::new(), "kf auto-commit: falta -m <msg>\n".into(), 2),
    };
    if prefixes.is_empty() {
        return (
            String::new(),
            "kf auto-commit: falta --prefix <p>\n".into(),
            2,
        );
    }
    let alterados = changed_under(&repo, &prefixes, &system_runner_timed);
    let linha = auto_commit(&repo, &alterados, &message, &system_runner_timed);
    if linha.is_empty() {
        (String::new(), String::new(), 0)
    } else {
        (format!("{linha}\n"), String::new(), 0)
    }
}

#[cfg(test)]
pub(crate) fn invalidate() {
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn argv(repo: &str, args: &[&str]) -> Vec<String> {
    let mut v = vec!["git".to_string(), "-C".to_string(), repo.to_string()];
    v.extend(args.iter().map(|a| a.to_string()));
    v
}

pub fn run_with(
    repo: &str,
    args: &[&str],
    runner: Runner,
    use_cache: bool,
) -> std::io::Result<Output> {
    let key = argv(repo, args);
    if use_cache {
        if let Some(hit) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(hit.clone());
        }
    }
    let out = runner(&key)?;
    if use_cache {
        cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, out.clone());
    }
    Ok(out)
}

pub fn run(repo: &str, args: &[&str], use_cache: bool) -> std::io::Result<Output> {
    run_with(repo, args, &system_runner, use_cache)
}

pub fn current_branch(repo: &str, runner: Runner) -> String {
    run_with(repo, &["rev-parse", "--abbrev-ref", "HEAD"], runner, false)
        .map(|o| o.stdout.trim().to_string())
        .unwrap_or_default()
}

pub fn changed_files(repo: &str, runner: Runner) -> Vec<String> {
    match run_with(repo, &["status", "--porcelain", "-uall"], runner, false) {
        Ok(o) => o
            .stdout
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.get(3..).unwrap_or("").trim().to_string())
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
pub(crate) fn files_in_head(
    dir: &str,
    runner: Runner,
    use_cache: bool,
) -> Option<BTreeSet<String>> {
    let out = run_with(
        dir,
        &["ls-tree", "--name-only", "HEAD", "./"],
        runner,
        use_cache,
    )
    .ok()?;
    if out.code != 0 {
        return None;
    }
    Some(
        out.stdout
            .lines()
            .filter(|n| !n.trim().is_empty())
            .map(|n| n.to_string())
            .collect(),
    )
}

pub fn behind(repo: &str, reference: &str, runner: Runner) -> u64 {
    let range = format!("HEAD..{reference}");
    match run_with(repo, &["rev-list", "--count", &range], runner, false) {
        Ok(o) if o.code == 0 => o.stdout.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
pub(crate) fn files_in(repo: &str, reference: &str, runner: Runner) -> Vec<String> {
    match run_with(
        repo,
        &["ls-tree", "-r", "--name-only", reference],
        runner,
        false,
    ) {
        Ok(o) if o.code == 0 => o.stdout.lines().map(|l| l.to_string()).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    type Calls = std::rc::Rc<RefCell<Vec<Vec<String>>>>;

    fn fake(outputs: Vec<&'static str>) -> (impl Fn(&[String]) -> std::io::Result<Output>, Calls) {
        let calls = std::rc::Rc::new(RefCell::new(Vec::new()));
        let queue = RefCell::new(outputs);
        let c = calls.clone();
        let f = move |a: &[String]| {
            c.borrow_mut().push(a.to_vec());
            let mut q = queue.borrow_mut();
            let out = if q.is_empty() { "" } else { q.remove(0) };
            Ok(Output {
                code: 0,
                stdout: out.to_string(),
                stderr: String::new(),
            })
        };
        (f, calls)
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        static L: OnceLock<Mutex<()>> = OnceLock::new();
        L.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn run_passes_argument_list() {
        let _g = lock();
        invalidate();
        let (f, calls) = fake(vec!["x"]);
        run_with("/r", &["status"], &f, false).unwrap();
        assert_eq!(calls.borrow()[0], vec!["git", "-C", "/r", "status"]);
    }

    #[test]
    fn cache_runs_once() {
        let _g = lock();
        invalidate();
        let (f, calls) = fake(vec!["a", "b"]);
        assert_eq!(
            run_with("/r", &["rev-parse", "HEAD"], &f, true)
                .unwrap()
                .stdout,
            "a"
        );
        assert_eq!(
            run_with("/r", &["rev-parse", "HEAD"], &f, true)
                .unwrap()
                .stdout,
            "a"
        );
        assert_eq!(calls.borrow().len(), 1);
    }

    #[test]
    fn no_cache_repeats() {
        let _g = lock();
        invalidate();
        let (f, calls) = fake(vec!["a", "b"]);
        run_with("/r", &["status"], &f, false).unwrap();
        run_with("/r", &["status"], &f, false).unwrap();
        assert_eq!(calls.borrow().len(), 2);
    }

    #[test]
    fn invalidate_clears_cache() {
        let _g = lock();
        invalidate();
        let (f, _) = fake(vec!["a", "b"]);
        run_with("/r", &["rev-parse", "HEAD"], &f, true).unwrap();
        invalidate();
        assert_eq!(
            run_with("/r", &["rev-parse", "HEAD"], &f, true)
                .unwrap()
                .stdout,
            "b"
        );
    }

    #[test]
    fn branch_and_changed_files() {
        let _g = lock();
        let (f, _) = fake(vec!["master\n", " M a.md\n?? b.md\n"]);
        assert_eq!(current_branch("/r", &f), "master");
        assert_eq!(changed_files("/r", &f), vec!["a.md", "b.md"]);
    }

    #[test]
    fn files_in_head_single_call_per_dir() {
        let _g = lock();
        invalidate();
        let (f, calls) = fake(vec!["a.md\nb.md\n"]);
        let want: BTreeSet<String> = ["a.md", "b.md"].iter().map(|s| s.to_string()).collect();
        assert_eq!(files_in_head("/d", &f, true), Some(want.clone()));
        assert_eq!(files_in_head("/d", &f, true), Some(want));
        assert_eq!(calls.borrow().len(), 1);
    }

    #[test]
    fn files_in_head_none_on_error() {
        let _g = lock();
        invalidate();
        let f = |a: &[String]| {
            Ok(Output {
                code: 128,
                stdout: String::new(),
                stderr: a.join(" "),
            })
        };
        assert_eq!(files_in_head("/d", &f, false), None);
        let g = |_: &[String]| Err(std::io::Error::other("no git"));
        assert_eq!(files_in_head("/d", &g, false), None);
    }

    fn fake_rc(
        queue: Vec<(i32, &'static str, &'static str)>,
    ) -> (impl Fn(&[String]) -> std::io::Result<Output>, Calls) {
        let calls = std::rc::Rc::new(RefCell::new(Vec::new()));
        let q = RefCell::new(queue);
        let c = calls.clone();
        let f = move |a: &[String]| {
            c.borrow_mut().push(a.to_vec());
            let mut q = q.borrow_mut();
            let (code, out, err) = if q.is_empty() {
                (0, "", "")
            } else {
                q.remove(0)
            };
            Ok(Output {
                code,
                stdout: out.to_string(),
                stderr: err.to_string(),
            })
        };
        (f, calls)
    }

    #[test]
    fn auto_commit_sem_caminhos_nao_chama_git() {
        let (f, calls) = fake_rc(vec![]);
        assert_eq!(auto_commit("/r", &[], "m", &f), "");
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn auto_commit_fora_de_master() {
        let (f, calls) = fake_rc(vec![(0, "agent/x\n", "")]);
        assert_eq!(
            auto_commit("/r", &["a.md".into()], "m", &f),
            "auto-commit: fora de master, ignorado"
        );
        assert_eq!(
            *calls.borrow(),
            vec![vec!["git", "-C", "/r", "rev-parse", "--abbrev-ref", "HEAD"]]
        );
    }

    #[test]
    fn auto_commit_argv_congelado() {
        let (f, calls) = fake_rc(vec![
            (0, "master\n", ""),
            (0, "", ""),
            (0, "", ""),
            (0, "", ""),
        ]);
        let paths = vec!["a.md".to_string(), "b/c.md".to_string()];
        assert_eq!(
            auto_commit("/r", &paths, "vault: notas", &f),
            "auto-commit: 2 ficheiro(s) commitados e enviados"
        );
        let c = calls.borrow();
        assert_eq!(c.len(), 4);
        assert_eq!(c[1], vec!["git", "-C", "/r", "add", "--", "a.md", "b/c.md"]);
        assert_eq!(
            c[2],
            vec![
                "git",
                "-C",
                "/r",
                "commit",
                "-q",
                "-m",
                "vault: notas",
                "--",
                "a.md",
                "b/c.md"
            ]
        );
        assert_eq!(c[3], vec!["git", "-C", "/r", "push"]);
    }

    #[test]
    fn auto_commit_falha_commit() {
        let (f, calls) = fake_rc(vec![
            (0, "master\n", ""),
            (0, "", ""),
            (1, "out", "nothing to commit"),
        ]);
        assert_eq!(
            auto_commit("/r", &["a.md".into()], "m", &f),
            "auto-commit: commit falhou: nothing to commit"
        );
        assert_eq!(calls.borrow().len(), 3);
    }

    #[test]
    fn auto_commit_falha_push() {
        let (f, _) = fake_rc(vec![
            (0, "master\n", ""),
            (0, "", ""),
            (0, "", ""),
            (1, "remote: rejected", ""),
        ]);
        assert_eq!(
            auto_commit("/r", &["a.md".into()], "m", &f),
            "auto-commit: commit feito, push falhou: remote: rejected"
        );
    }

    #[test]
    fn auto_commit_trunca_a_200_chars() {
        let longo = "á".repeat(210);
        let queue = RefCell::new(vec![(0, "master\n", ""), (0, "", ""), (0, "", "")]);
        let f = |a: &[String]| {
            let mut q = queue.borrow_mut();
            let (code, out, err) = if q.is_empty() {
                (0, "", "")
            } else {
                q.remove(0)
            };
            let commit = a.contains(&"commit".to_string());
            Ok(Output {
                code: if commit { 1 } else { code },
                stdout: out.to_string(),
                stderr: if commit {
                    longo.clone()
                } else {
                    err.to_string()
                },
            })
        };
        let linha = auto_commit("/r", &["a.md".into()], "m", &f);
        assert_eq!(
            linha.chars().count(),
            "auto-commit: commit falhou: ".chars().count() + 200
        );
        assert!(linha.starts_with("auto-commit: commit falhou: "));
        assert!(linha.ends_with("á"));
    }

    #[test]
    fn auto_commit_erro_de_io_nao_rebenta() {
        let f = |a: &[String]| {
            if a.contains(&"push".to_string()) {
                return Err(std::io::Error::other("no network"));
            }
            let rev_parse = a.contains(&"rev-parse".to_string());
            Ok(Output {
                code: 0,
                stdout: if rev_parse {
                    "master\n".into()
                } else {
                    String::new()
                },
                stderr: String::new(),
            })
        };
        assert_eq!(
            auto_commit("/r", &["a.md".into()], "m", &f),
            "auto-commit: commit feito, push falhou: no network"
        );
        let g = |_: &[String]| Err(std::io::Error::other("no git"));
        assert_eq!(
            auto_commit("/r", &["a.md".into()], "m", &g),
            "auto-commit: fora de master, ignorado"
        );
    }

    #[test]
    fn changed_under_passa_prefixos_e_trata_renome_e_aspas() {
        let (f, calls) = fake_rc(vec![(
            0,
            " M knowledge/periodic/a.md\nR  old.md -> new.md\n?? \"q uoted.md\"\n\n",
            "",
        )]);
        let got = changed_under("/r", &["knowledge/periodic".to_string()], &f);
        assert_eq!(got, vec!["knowledge/periodic/a.md", "new.md", "q uoted.md"]);
        assert_eq!(
            calls.borrow()[0],
            vec![
                "git",
                "-C",
                "/r",
                "status",
                "--porcelain",
                "-uall",
                "--",
                "knowledge/periodic"
            ]
        );
    }

    #[test]
    fn changed_under_sem_prefixos_lista_tudo() {
        let (f, calls) = fake_rc(vec![(0, " M a.md\n", "")]);
        assert_eq!(changed_under("/r", &[], &f), vec!["a.md"]);
        assert_eq!(
            calls.borrow()[0],
            vec!["git", "-C", "/r", "status", "--porcelain", "-uall", "--"]
        );
    }

    #[test]
    fn system_runner_timeout_deixa_sair() {
        let out =
            system_runner_timeout(&["/bin/sh".into(), "-c".into(), "echo oi".into()], 30).unwrap();
        assert_eq!(out.code, 0);
        assert_eq!(out.stdout, "oi\n");
    }

    #[test]
    fn system_runner_timeout_mata_no_prazo() {
        let inicio = std::time::Instant::now();
        let out = system_runner_timeout(
            &["/bin/sh".into(), "-c".into(), "sleep 5; sleep 5".into()],
            0,
        )
        .unwrap();
        assert_ne!(out.code, 0);
        assert!(out.stderr.contains("timed out"), "{}", out.stderr);
        assert!(inicio.elapsed() < std::time::Duration::from_secs(4));
    }

    #[test]
    fn system_runner_timed_usa_o_prazo_do_push() {
        assert_eq!(
            push_timeout(&["git", "-C", "/r", "push"].map(String::from)),
            PUSH_TIMEOUT_SECS
        );
        assert_eq!(
            push_timeout(&["git", "-C", "/r", "commit", "-q"].map(String::from)),
            GIT_TIMEOUT_SECS
        );
    }

    #[test]
    fn run_cli_exige_mensagem_e_prefixos() {
        let (_, err, rc) = run_cli(&[]);
        assert_eq!((rc, err.as_str()), (2, "kf auto-commit: falta -m <msg>\n"));
        let (_, err, rc) = run_cli(&["-m".into(), "msg".into()]);
        assert_eq!(
            (rc, err.as_str()),
            (2, "kf auto-commit: falta --prefix <p>\n")
        );
        let (_, err, rc) = run_cli(&["--lixo".into()]);
        assert_eq!(rc, 2);
        assert!(err.starts_with("kf auto-commit: argumento inesperado: "));
    }

    #[test]
    fn run_cli_sem_alterados_devolve_linha_vazia() {
        let repo = kf_test::scratch(&format!("kf-git-runcli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q", "-b", "master"]);
        git(&[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "base",
        ]);
        let (out, err, rc) = run_cli(&[
            "--repo".into(),
            repo.to_string_lossy().to_string(),
            "--prefix".into(),
            "knowledge".into(),
            "-m".into(),
            "vault: notas".into(),
        ]);
        assert_eq!((out.as_str(), err.as_str(), rc), ("", "", 0));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn run_cli_fora_de_master_devolve_a_linha_de_estado() {
        let repo = kf_test::scratch(&format!("kf-git-runcli-ramo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(repo.join("knowledge")).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q", "-b", "master"]);
        git(&["checkout", "-q", "-b", "agent/x"]);
        std::fs::write(repo.join("knowledge/a.md"), "oi\n").unwrap();
        let (out, err, rc) = run_cli(&[
            "--repo".into(),
            repo.to_string_lossy().to_string(),
            "--prefix".into(),
            "knowledge".into(),
            "-m".into(),
            "vault: notas".into(),
        ]);
        assert_eq!(
            (out.as_str(), err.as_str(), rc),
            ("auto-commit: fora de master, ignorado\n", "", 0)
        );
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn behind_and_files_in() {
        let _g = lock();
        let (f, _) = fake(vec!["3\n", "a\nb\n"]);
        assert_eq!(behind("/r", "master", &f), 3);
        assert_eq!(files_in("/r", "master", &f), vec!["a", "b"]);
        let bad = |_: &[String]| {
            Ok(Output {
                code: 1,
                stdout: "9".into(),
                stderr: String::new(),
            })
        };
        assert_eq!(behind("/r", "master", &bad), 0);
        assert!(files_in("/r", "master", &bad).is_empty());
        let junk = |_: &[String]| {
            Ok(Output {
                code: 0,
                stdout: "x".into(),
                stderr: String::new(),
            })
        };
        assert_eq!(behind("/r", "master", &junk), 0);
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;

    #[test]
    fn command_in_targets_the_directory() {
        let command = command_in("some dir");
        assert_eq!(command.get_program(), "git");
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-C", "some dir"]);
    }

    #[test]
    fn stdout_in_keeps_surrounding_whitespace_and_trimmed_drops_it() {
        let dir = kf_test::scratch("git-stdout");
        kf_test::git(&dir, &["init", "-q"]);
        let args = ["config", "--default", "  x  ", "a.b"];
        assert_eq!(stdout_in(&dir, &args).as_deref(), Some("  x  \n"));
        assert_eq!(trimmed_stdout_in(&dir, &args).as_deref(), Some("x"));
    }

    #[test]
    fn stdout_in_is_none_when_git_fails() {
        assert_eq!(stdout_in(".", &["no-such-subcommand"]), None);
    }

    #[test]
    fn stdout_in_is_none_when_the_directory_is_missing() {
        assert_eq!(stdout_in("/no/such/directory", &["--version"]), None);
    }
}

#[cfg(test)]
mod read_cache_tests {
    use super::*;

    #[test]
    fn reads_are_reused_only_while_the_cache_is_alive() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| stdout_in(dir.path(), args);
        git(&["init", "-q"]).unwrap();
        git(&["config", "x.y", "one"]).unwrap();
        let read = || git(&["config", "--get", "x.y"]).unwrap();
        let cache = cache_reads();
        assert_eq!(read(), "one\n");
        git(&["config", "x.y", "two"]).unwrap();
        assert_eq!(read(), "one\n");
        drop(cache);
        assert_eq!(read(), "two\n");
    }
}
