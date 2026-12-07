use std::collections::{BTreeSet, HashMap};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub type Runner<'a> = &'a dyn Fn(&[String]) -> std::io::Result<Output>;

fn cache() -> &'static Mutex<HashMap<Vec<String>, Output>> {
    static CACHE: OnceLock<Mutex<HashMap<Vec<String>, Output>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn system_runner(argv: &[String]) -> std::io::Result<Output> {
    let out = Command::new(&argv[0]).args(&argv[1..]).output()?;
    Ok(Output {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

pub fn invalidate() {
    cache().lock().unwrap().clear();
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
        if let Some(hit) = cache().lock().unwrap().get(&key) {
            return Ok(hit.clone());
        }
    }
    let out = runner(&key)?;
    if use_cache {
        cache().lock().unwrap().insert(key, out.clone());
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

pub fn files_in_head(dir: &str, runner: Runner, use_cache: bool) -> Option<BTreeSet<String>> {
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

pub fn files_in(repo: &str, reference: &str, runner: Runner) -> Vec<String> {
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

    type Calls = std::rc::Rc<RefCell<Vec<Vec<String>>>>;

    fn fake(
        outputs: Vec<&'static str>,
    ) -> (impl Fn(&[String]) -> std::io::Result<Output>, Calls) {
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
            vec![vec![
                "git",
                "-C",
                "/r",
                "rev-parse",
                "--abbrev-ref",
                "HEAD"
            ]]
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
        let (f, _) = fake_rc(vec![
            (0, "master\n", ""),
            (0, "", ""),
            (1, "", ""),
        ]);
        let c = |a: &[String]| {
            let code = if a.contains(&"commit".to_string()) { 1 } else { 0 };
            Ok(Output {
                code,
                stdout: String::new(),
                stderr: if code == 1 { longo.clone() } else { String::new() },
            })
        };
        let _ = f;
        unreachable!()
    }

    #[test]
    fn auto_commit_erro_de_io_nao_rebenta() {
        let f = |a: &[String]| {
            if a.contains(&"push".to_string()) {
                return Err(std::io::Error::other("no network"));
            }
            Ok(Output {
                code: 0,
                stdout: if a.contains(&"rev-parse".to_string()) { "master\n".into() } else { String::new() },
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
        assert_eq!(
            got,
            vec!["knowledge/periodic/a.md", "new.md", "q uoted.md"]
        );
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
        let out = system_runner_timeout(&["/bin/sh".into(), "-c".into(), "echo oi".into()], 30).unwrap();
        assert_eq!(out.code, 0);
        assert_eq!(out.stdout, "oi\n");
    }

    #[test]
    fn system_runner_timeout_mata_no_prazo() {
        let inicio = std::time::Instant::now();
        let out = system_runner_timeout(
            &["/bin/sh".into(), "-c".into(), "sleep 5".into()],
            0,
        )
        .unwrap();
        assert_ne!(out.code, 0);
        assert!(out.stderr.contains("timed out"), "{}", out.stderr);
        assert!(inicio.elapsed() < std::time::Duration::from_secs(4));
    }

    #[test]
    fn system_runner_timed_usa_o_prazo_do_push() {
        assert_eq!(push_timeout(&["git", "-C", "/r", "push"].map(String::from)), PUSH_TIMEOUT_SECS);
        assert_eq!(
            push_timeout(&["git", "-C", "/r", "commit", "-q"].map(String::from)),
            GIT_TIMEOUT_SECS
        );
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
