use crate::kf_errors;
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_journal::absolute;
use jiff::Zoned;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::Command;

const NOTHING: &str = "nada alterado";
const GIT_STATES: [(&str, &str); 5] = [
    ("MERGE_HEAD", "merge"),
    ("rebase-merge", "rebase"),
    ("rebase-apply", "rebase"),
    ("CHERRY_PICK_HEAD", "cherry-pick"),
    ("REVERT_HEAD", "revert"),
];
pub const USAGE: &str = "usage: kf sp-preflight [-h] [--repo REPO] [--ramo RAMO] [--sem-orfao] [--fix] [--json] [slug]\n";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Problem {
    pub ec: String,
    pub level: String,
    pub what: String,
    pub why: String,
    pub next: String,
    pub fix: Option<Vec<String>>,
}

impl Problem {
    fn new(ec: &str, level: &str, what: String, why: &str, next: String) -> Problem {
        Problem {
            ec: ec.into(),
            level: level.into(),
            what,
            why: why.into(),
            next,
            fix: None,
        }
    }

    fn with_fix(mut self, fix: Vec<String>) -> Problem {
        self.fix = Some(fix);
        self
    }

    pub fn text(&self) -> String {
        kf_errors::erro(&self.ec, &self.what, &self.why, NOTHING, &self.next).unwrap_or_else(|_| {
            format!("{} O quê: {}\n  Próximo: {}", self.ec, self.what, self.next)
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "ec": self.ec,
            "nivel": self.level,
            "oque": self.what,
            "porque": self.why,
            "proximo": self.next,
            "fix": self.fix,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsageError {
    pub message: String,
    pub ec: String,
    pub why: String,
    pub next: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub prunable: bool,
}

pub struct Options<'a> {
    pub slug: Option<&'a str>,
    pub repo: &'a Path,
    pub branch: Option<&'a str>,
    pub ignore_orphan: bool,
    pub which: &'a dyn Fn(&str) -> bool,
    pub path_limit: Option<usize>,
}

pub(crate) fn which_in_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let plain = dir.join(name);
        plain.is_file() || (cfg!(windows) && dir.join(format!("{name}.exe")).is_file())
    })
}

pub(crate) fn default_path_limit() -> Option<usize> {
    std::env::var("KF_PATH_LIMIT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .or(cfg!(windows).then_some(200))
}

fn git(repo: &Path, args: &[&str]) -> Option<(i32, String)> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    Some((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

fn git_ok(repo: &Path, args: &[&str]) -> Option<String> {
    git(repo, args).filter(|(rc, _)| *rc == 0).map(|(_, s)| s)
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug != "."
        && slug != ".."
        && !slug.chars().any(|c| matches!(c, '/' | '\\' | ':' | ' '))
}

fn base(slug: &str) -> &str {
    let b = slug.as_bytes();
    let n = b.len();
    if n < 11 {
        return slug;
    }
    let tail = &b[n - 11..];
    let ok = tail.iter().enumerate().all(|(i, c)| match i {
        0 | 5 | 8 => *c == b'-',
        _ => c.is_ascii_digit(),
    });
    if ok {
        &slug[..n - 11]
    } else {
        slug
    }
}

pub(crate) fn branch_of_sp(slug: &str, branch: Option<&str>) -> bool {
    let Some(rest) = branch
        .filter(|b| !b.is_empty())
        .and_then(|b| b.strip_prefix("agent/"))
    else {
        return false;
    };
    if rest == slug {
        return true;
    }
    match rest.strip_prefix(base(slug)) {
        Some("") => true,
        Some(n) => n
            .strip_prefix('-')
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit())),
        None => false,
    }
}

pub fn worktrees(repo: &Path) -> Vec<Worktree> {
    let mut out: Vec<Worktree> = Vec::new();
    for line in git_ok(repo, &["worktree", "list", "--porcelain"])
        .unwrap_or_default()
        .lines()
    {
        if let Some(path) = line.strip_prefix("worktree ") {
            out.push(Worktree {
                path: path.to_string(),
                branch: None,
                prunable: false,
            });
        } else if let Some(branch) = line.strip_prefix("branch ") {
            if let Some(last) = out.last_mut() {
                last.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_string(),
                );
            }
        } else if line.starts_with("prunable") {
            if let Some(last) = out.last_mut() {
                last.prunable = true;
            }
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn branch_exists(repo: &Path, branch: &str) -> bool {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_some_and(|(rc, _)| rc == 0)
}

pub fn main_branch(repo: &Path, main_checkout: &str) -> Option<String> {
    let config = kf_config::ler(Path::new(main_checkout));
    let dev = kf_config::desenvolvimento(&config);
    if let Some(rp) = dev
        .get("ramo_principal")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(rp.to_string());
    }
    ["main", "master"]
        .into_iter()
        .find(|b| branch_exists(repo, b))
        .map(String::from)
}

fn tool_problems(which: &dyn Fn(&str) -> bool) -> Vec<Problem> {
    let mut problems = Vec::new();
    if !which("git") {
        problems.push(Problem::new(
            "EC-045",
            "erro",
            "git não está no PATH".into(),
            "o pré-voo e o fluxo de worktrees precisam do git",
            "instalar o git (https://git-scm.com) e abrir um terminal novo".into(),
        ));
    }
    problems
}

struct SpContext<'a> {
    slug: &'a str,
    branch: Option<&'a str>,
    repo: &'a Path,
    top: &'a str,
    main_checkout: &'a str,
    current: &'a Worktree,
    worktrees: &'a [Worktree],
    in_main: bool,
    path_limit: Option<usize>,
}

fn sp_problems(c: &SpContext) -> (Vec<Problem>, Option<Worktree>) {
    let mut problems = Vec::new();
    let expected = c
        .branch
        .map(String::from)
        .unwrap_or_else(|| format!("agent/{}", base(c.slug)));
    let of_sp = c.worktrees.iter().find(|w| {
        let matches = match c.branch {
            Some(b) => w.branch.as_deref() == Some(b),
            None => branch_of_sp(c.slug, w.branch.as_deref()),
        };
        matches && !w.prunable
    });
    let current_branch = c.current.branch.as_deref();
    if branch_of_sp(c.slug, current_branch) || c.branch.is_some_and(|b| current_branch == Some(b)) {
        return (problems, Some(c.current.clone()));
    }
    if let Some(of_sp) = of_sp {
        if c.in_main {
            return (problems, Some(of_sp.clone()));
        }
        problems.push(Problem::new(
            "EC-041",
            "erro",
            format!(
                "worktree {} está em «{}», não no ramo do SP «{}»",
                c.top,
                current_branch.unwrap_or("None"),
                of_sp.branch.as_deref().unwrap_or("None")
            ),
            "cada SP trabalha só na sua worktree",
            format!("cd \"{}\" (a worktree do SP)", of_sp.path),
        ));
        return (problems, Some(of_sp.clone()));
    }
    if c.in_main {
        let create = if branch_exists(c.repo, &expected) {
            ""
        } else {
            "-b "
        };
        let main_path = Path::new(c.main_checkout);
        let name = main_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem = base(c.slug);
        let folder = if stem.starts_with(&format!("{name}-")) {
            stem.to_string()
        } else {
            format!("{name}-{stem}")
        };
        let target = kf_wt::sb_worktree::worktrees_home(main_path).join(folder);
        let target_text = target.to_string_lossy().into_owned();
        problems.push(Problem::new(
            "EC-042",
            "erro",
            format!("o SP {} não tem worktree (ramo «{expected}»)", c.slug),
            "o SP corre numa worktree própria, fora do checkout principal",
            format!(
                "git -C \"{}\" worktree add \"{target_text}\" {create}{expected}",
                c.main_checkout
            ),
        ));
        if c.path_limit
            .is_some_and(|l| target_text.chars().count() > l)
        {
            problems.push(Problem::new(
                "EC-036",
                "erro",
                format!(
                    "o caminho da worktree tem {} caracteres: {target_text}",
                    target_text.chars().count()
                ),
                "no Windows os ficheiros dentro dela passam dos 260 caracteres e o git deixa-a a meio",
                "git config --global core.longpaths true, ou um repo num caminho mais curto".into(),
            ));
        }
        return (problems, None);
    }
    let fixable = branch_exists(c.repo, &expected);
    let mut problem = Problem::new(
        "EC-041",
        "erro",
        format!(
            "worktree {} está em «{}», não em «{expected}»",
            c.top,
            current_branch.unwrap_or("HEAD destacado")
        ),
        "cada SP trabalha no seu ramo `agent/<slug>`",
        if fixable {
            format!("git -C \"{}\" checkout {expected}", c.top)
        } else {
            format!("git -C \"{}\" switch -c {expected}", c.top)
        },
    );
    if fixable {
        problem = problem.with_fix(
            ["git", "-C", c.top, "checkout", &expected]
                .map(String::from)
                .to_vec(),
        );
    }
    problems.push(problem);
    (problems, Some(c.current.clone()))
}

fn tree_state(
    path: &str,
    branch: Option<&str>,
    main_branch: Option<&str>,
    slug: Option<&str>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let root = Path::new(path);
    let mut args = vec!["rev-parse"];
    for (name, _) in GIT_STATES {
        args.push("--git-path");
        args.push(name);
    }
    let git_paths = git_ok(root, &args).unwrap_or_default();
    for ((_, operation), p) in GIT_STATES.iter().zip(git_paths.lines()) {
        let candidate = Path::new(p);
        let full = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            root.join(candidate)
        };
        if full.exists() {
            problems.push(Problem::new(
                "EC-044",
                "erro",
                format!("{operation} a meio em {path}"),
                &format!("um `git {operation}` parou (conflito ou interrupção)"),
                format!(
                    "resolver e `git -C \"{path}\" {operation} --continue`, ou `git -C \"{path}\" {operation} --abort` (à mão)"
                ),
            ));
            break;
        }
    }
    let dirty: Vec<String> = git_ok(root, &["status", "--porcelain", "-uall"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            l.chars()
                .skip(3)
                .collect::<String>()
                .trim()
                .trim_matches('"')
                .to_string()
        })
        .filter(|s| !s.starts_with(".kaizen/"))
        .collect();
    if !dirty.is_empty() {
        let mut list = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        if dirty.len() > 5 {
            list.push_str(&format!(" (+{})", dirty.len() - 5));
        }
        let label = format!(
            "preflight-{}-{}",
            slug.map_or_else(|| "wt".to_string(), |s| base(s).to_string()),
            Zoned::now().strftime("%Y%m%d-%H%M%S")
        );
        problems.push(
            Problem::new(
                "EC-040",
                "aviso",
                format!("árvore suja em {path}: {list}"),
                "há alterações por commitar no arranque",
                format!(
                    "commitar o trabalho, ou `git -C \"{path}\" stash push -u -m {label}` (corrigível com --fix)"
                ),
            )
            .with_fix(
                ["git", "-C", path, "stash", "push", "-u", "-m", &label]
                    .map(String::from)
                    .to_vec(),
            ),
        );
    }
    if let (Some(main_branch), Some(branch)) = (main_branch, branch) {
        if branch != main_branch {
            let behind = git_ok(
                root,
                &["rev-list", "--count", &format!("HEAD..{main_branch}")],
            )
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
            if behind > 0 {
                problems.push(Problem::new(
                    "EC-020",
                    "aviso",
                    format!("ramo «{branch}» está {behind} commit(s) atrás de «{main_branch}»"),
                    "o ramo principal avançou depois de a worktree ser criada",
                    format!("git -C \"{path}\" merge {main_branch}"),
                ));
            }
        }
    }
    problems
}

pub(crate) fn diagnose(o: &Options) -> Result<Vec<Problem>, UsageError> {
    if let Some(slug) = o.slug {
        if !valid_slug(slug) {
            return Err(UsageError {
                message: format!("slug inválido «{slug}»"),
                ec: "EC-046".into(),
                why: "o slug é o nome do SP, sem `/`, `\\`, `:` nem espaços".into(),
                next: "`kaizen preflight <slug>` com o slug do SP (`kf sp-list`)".into(),
            });
        }
    }
    let mut problems = tool_problems(o.which);
    if problems.iter().any(|p| p.what.contains("git")) {
        return Ok(problems);
    }
    let top = if o.repo.is_dir() {
        git_ok(o.repo, &["rev-parse", "--show-toplevel"])
    } else {
        None
    };
    let Some(top) = top.map(|t| t.trim().to_string()) else {
        return Err(UsageError {
            message: format!("{} não é um repositório git", o.repo.display()),
            ec: "EC-042".into(),
            why: "o pré-voo corre dentro de um repositório ou worktree git".into(),
            next: "correr na pasta do projeto ou passar `--repo <pasta>`".into(),
        });
    };
    let wts = worktrees(o.repo);
    let main_checkout = wts.first().map_or_else(|| top.clone(), |w| w.path.clone());
    let main_branch = main_branch(o.repo, &main_checkout);
    let current = wts
        .iter()
        .find(|w| same(&w.path, &top))
        .cloned()
        .unwrap_or_else(|| Worktree {
            path: top.clone(),
            branch: git_ok(Path::new(&top), &["rev-parse", "--abbrev-ref", "HEAD"])
                .map(|s| s.trim().to_string()),
            prunable: false,
        });
    let in_main = same(&top, &main_checkout);
    let mut target = Some(current.clone());
    if in_main {
        if let Some(rp) = main_branch.as_deref() {
            let on_sp = o
                .slug
                .is_some_and(|s| branch_of_sp(s, current.branch.as_deref()));
            if current.branch.as_deref() != Some(rp) && !on_sp {
                problems.push(
                    Problem::new(
                        "EC-024",
                        "erro",
                        format!(
                            "checkout principal {main_checkout} está em «{}», não em «{rp}»",
                            current.branch.as_deref().unwrap_or("HEAD destacado")
                        ),
                        "o checkout principal fica no ramo principal; o trabalho faz-se numa worktree",
                        format!("git -C \"{main_checkout}\" checkout {rp}"),
                    )
                    .with_fix(
                        ["git", "-C", &main_checkout, "checkout", rp]
                            .map(String::from)
                            .to_vec(),
                    ),
                );
            }
        }
    }
    if let Some(slug) = o.slug {
        let (found, new_target) = sp_problems(&SpContext {
            slug,
            branch: o.branch,
            repo: o.repo,
            top: &top,
            main_checkout: &main_checkout,
            current: &current,
            worktrees: &wts,
            in_main,
            path_limit: o.path_limit,
        });
        problems.extend(found);
        target = new_target;
    }
    if let Some(target) = target {
        problems.extend(tree_state(
            &target.path,
            target.branch.as_deref(),
            main_branch.as_deref(),
            o.slug,
        ));
        let orphans = if o.ignore_orphan {
            Vec::new()
        } else {
            crate::sp_resume::candidates(Path::new(&target.path))
        };
        for orphan in orphans {
            if o.slug.is_some_and(|s| s != orphan) {
                continue;
            }
            problems.push(Problem::new(
                "EC-021",
                "aviso",
                format!("SP {orphan} ficou a meio sem dono vivo (órfão)"),
                "o painel que o corria fechou ou morreu",
                format!("kaizen resume {orphan}"),
            ));
        }
    }
    for w in &wts {
        if w.prunable {
            problems.push(
                Problem::new(
                    "EC-043",
                    "aviso",
                    format!("worktree registada sem pasta: {}", w.path),
                    "a pasta foi apagada sem `git worktree prune`",
                    format!(
                        "git -C \"{}\" worktree prune  (corrigível com --fix)",
                        o.repo.display()
                    ),
                )
                .with_fix(
                    ["git", "-C", &o.repo.to_string_lossy(), "worktree", "prune"]
                        .map(String::from)
                        .to_vec(),
                ),
            );
        }
    }
    Ok(problems)
}

fn exact_command(p: &Problem) -> bool {
    matches!(p.ec.as_str(), "EC-024" | "EC-041" | "EC-042") && p.next.starts_with("git ")
}

pub fn repairs(repo: &Path, slug: &str, branch: Option<&str>) -> Vec<crate::next_step::Repair> {
    let found = diagnose(&Options {
        slug: Some(slug),
        repo,
        branch,
        ignore_orphan: true,
        which: &which_in_path,
        path_limit: default_path_limit(),
    });
    let check = format!(
        "kf sp-preflight {slug} --repo {} --sem-orfao",
        crate::next_step::quote(&repo.to_string_lossy())
    );
    match found {
        Err(e) => vec![crate::next_step::Repair {
            ec: e.ec,
            what: format!("{}; {}", e.message, e.next),
            cmd: check,
        }],
        Ok(problems) => problems
            .into_iter()
            .filter(|p| p.level == "erro")
            .map(|p| {
                if exact_command(&p) {
                    crate::next_step::Repair {
                        ec: p.ec,
                        what: p.what,
                        cmd: p.next,
                    }
                } else {
                    crate::next_step::Repair {
                        what: format!("{}; {}", p.what, p.next),
                        ec: p.ec,
                        cmd: check.clone(),
                    }
                }
            })
            .collect(),
    }
}

fn without_c(argv: &[String]) -> Vec<&str> {
    let mut rest = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        if argv[i] == "-C" && i + 1 < argv.len() {
            i += 2;
            continue;
        }
        rest.push(argv[i].as_str());
        i += 1;
    }
    rest
}

pub(crate) fn safe_fix(argv: &[String]) -> bool {
    if argv.first().map(String::as_str) != Some("git") {
        return false;
    }
    let rest = without_c(argv);
    if rest.len() >= 2 && rest[..2] == ["stash", "push"] {
        return true;
    }
    if rest == ["worktree", "prune"] {
        return true;
    }
    rest.len() == 2 && rest[0] == "checkout" && !rest[1].starts_with('-')
}

pub(crate) fn fix_problem(problem: &Problem, confirm: &dyn Fn() -> bool) -> (i32, String) {
    let Some(fix) = &problem.fix else {
        return (
            1,
            format!(
                "{}: sem correção automática; fazer à mão: {}",
                problem.ec, problem.next
            ),
        );
    };
    if !safe_fix(fix) {
        return (
            2,
            format!(
                "{}: correção recusada (fora da lista segura): {}",
                problem.ec,
                fix.join(" ")
            ),
        );
    }
    if !confirm() {
        return (1, format!("{}: não confirmado; {NOTHING}", problem.ec));
    }
    match Command::new(&fix[0]).args(&fix[1..]).output() {
        Ok(out) if out.status.success() => (0, format!("{}: feito: {}", problem.ec, fix.join(" "))),
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            (1, format!("{}: falhou: {}", problem.ec, text.trim()))
        }
        Err(e) => (1, format!("{}: falhou: {e}", problem.ec)),
    }
}

fn ask(command: &str) -> bool {
    print!("Executar `{command}`? [s/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => false,
        Ok(_) => matches!(
            line.trim().to_lowercase().as_str(),
            "s" | "sim" | "y" | "yes"
        ),
    }
}

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-preflight: error: {msg}\n"),
        2,
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("sp-preflight", args, run_inner(args))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "repo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "ramo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "sem-orfao",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "fix",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "json",
            valor: false,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return usage_error(&e),
    };
    let slug = a.posicionais.first().map(String::as_str);
    let repo_text = a.get("repo").unwrap_or(".").to_string();
    let repo = absolute(Path::new(&repo_text));
    let started = std::time::Instant::now();
    let diagnose_now = || {
        diagnose(&Options {
            slug,
            repo: &repo,
            branch: a.get("ramo"),
            ignore_orphan: a.flag("sem-orfao"),
            which: &which_in_path,
            path_limit: default_path_limit(),
        })
    };
    let mut problems = match diagnose_now() {
        Ok(p) => p,
        Err(e) => {
            let text = kf_errors::erro(&e.ec, &e.message, &e.why, NOTHING, &e.next)
                .unwrap_or(e.message.clone());
            return (String::new(), format!("{text}\n"), 2);
        }
    };
    problems.sort_by_key(|p| p.level != "erro");
    let ms = started.elapsed().as_millis();
    let mut out = String::new();
    if a.flag("json") {
        let doc = json!({
            "repo": repo_text,
            "slug": slug,
            "ms": ms as u64,
            "problemas": problems.iter().map(Problem::to_json).collect::<Vec<_>>(),
        });
        out.push_str(&kf_disco::serializar(&doc));
        out.push('\n');
    } else if problems.is_empty() {
        out.push_str(&format!("pré-voo {repo_text}: limpo ({ms} ms)\n"));
    } else {
        let errors = problems.iter().filter(|p| p.level == "erro").count();
        out.push_str(&format!(
            "pré-voo {repo_text}: {errors} erro(s), {} aviso(s) ({ms} ms)\n\n",
            problems.len() - errors
        ));
        out.push_str(
            &problems
                .iter()
                .map(Problem::text)
                .collect::<Vec<_>>()
                .join("\n\n"),
        );
        out.push('\n');
    }
    if !a.flag("fix") || problems.is_empty() {
        return (out, String::new(), i32::from(!problems.is_empty()));
    }
    print!("{out}");
    for p in &problems {
        if let Some(fix) = &p.fix {
            let command = fix.join(" ");
            let (rc, msg) = fix_problem(p, &|| ask(&command));
            if rc == 0 {
                println!("{msg}");
            } else {
                eprintln!("{msg}");
            }
        }
    }
    let remaining = diagnose_now().map_or(1, |p| i32::from(!p.is_empty()));
    (String::new(), String::new(), remaining)
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;
    use std::path::PathBuf;

    struct Env {
        root: PathBuf,
        repo: PathBuf,
    }

    fn g(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
                "-C",
            ])
            .arg(repo)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn env(tag: &str) -> Env {
        let root = kf_test::scratch(&format!("kf-preflight-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo ção");
        std::fs::create_dir_all(&repo).unwrap();
        g(&repo, &["init", "-q"]);
        std::fs::write(repo.join("a.txt"), "a\n").unwrap();
        g(&repo, &["add", "a.txt"]);
        g(&repo, &["commit", "-q", "-m", "base"]);
        Env {
            root: std::fs::canonicalize(&root).unwrap(),
            repo: std::fs::canonicalize(&repo).unwrap(),
        }
    }

    fn wt(e: &Env, slug: &str, branch: Option<&str>) -> PathBuf {
        let path = e.root.join(format!("wt-{slug}"));
        let branch = branch.map_or(format!("agent/{slug}"), String::from);
        g(
            &e.repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &branch,
                path.to_str().unwrap(),
            ],
        );
        path
    }

    fn all_tools(_: &str) -> bool {
        true
    }

    fn diag_with(
        repo: &Path,
        slug: Option<&str>,
        ignore_orphan: bool,
        which: &dyn Fn(&str) -> bool,
        path_limit: Option<usize>,
    ) -> Result<Vec<Problem>, UsageError> {
        diagnose(&Options {
            slug,
            repo,
            branch: None,
            ignore_orphan,
            which,
            path_limit,
        })
    }

    fn diag(repo: &Path, slug: Option<&str>) -> Vec<Problem> {
        diag_with(repo, slug, false, &all_tools, None).unwrap()
    }

    fn ecs(p: &[Problem]) -> Vec<&str> {
        p.iter().map(|p| p.ec.as_str()).collect()
    }

    #[test]
    fn clean_repo_has_no_problems() {
        let e = env("clean");
        assert!(diag(&e.repo, None).is_empty());
    }

    #[test]
    fn clean_slug_worktree_has_no_problems() {
        let e = env("slug-clean");
        let w = wt(&e, "x", None);
        assert!(diag(&w, Some("x")).is_empty());
        assert!(diag(&e.repo, Some("x")).is_empty());
    }

    #[test]
    fn dirty_tree_lists_files_without_changing_anything() {
        let e = env("dirty");
        let w = wt(&e, "x", None);
        std::fs::write(w.join("novo.txt"), "n").unwrap();
        std::fs::write(w.join("a.txt"), "mudado\n").unwrap();
        let before = g(&w, &["status", "--porcelain"]);
        let p = diag(&w, Some("x"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-040");
        assert_eq!(p[0].level, "aviso");
        assert!(p[0].what.contains("novo.txt") && p[0].what.contains("a.txt"));
        assert!(p[0].next.contains("stash push -u -m"));
        assert_eq!(g(&w, &["status", "--porcelain"]), before);
    }

    #[test]
    fn kf_state_is_not_a_dirty_tree() {
        let e = env("kfstate");
        let w = wt(&e, "x", None);
        std::fs::create_dir_all(w.join(".kaizen/estado")).unwrap();
        std::fs::write(w.join(".kaizen/estado/outro.journal.jsonl"), "{}").unwrap();
        assert!(diag(&w, Some("x")).is_empty());
    }

    #[test]
    fn wrong_branch_is_ec_041() {
        let e = env("wrong");
        let w = wt(&e, "x", Some("outro"));
        let p = diag(&w, Some("x"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-041");
        assert_eq!(p[0].level, "erro");
        assert!(p[0].what.contains("outro") && p[0].next.contains("agent/x"));
    }

    #[test]
    fn main_checkout_off_the_main_branch_is_ec_024() {
        let e = env("offmain");
        g(&e.repo, &["checkout", "-q", "-b", "feature"]);
        let p = diag(&e.repo, None);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-024");
        assert!(p[0].next.contains("checkout main"));
    }

    #[test]
    fn missing_worktree_is_ec_042() {
        let e = env("missing");
        let p = diag(&e.repo, Some("y"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-042");
        assert!(p[0].next.contains("worktree add") && p[0].next.contains("-b agent/y"));
    }

    #[test]
    fn prunable_worktree_is_ec_043_with_a_prune_fix() {
        let e = env("prune");
        let w = wt(&e, "z", None);
        std::fs::remove_dir_all(&w).unwrap();
        let p = diag(&e.repo, None);
        assert_eq!(ecs(&p), ["EC-043"]);
        assert_eq!(p[0].level, "aviso");
        let fix = p[0].fix.clone().unwrap();
        assert_eq!(&fix[3..], ["worktree", "prune"]);
    }

    fn diverge(e: &Env) {
        g(&e.repo, &["checkout", "-q", "-b", "lado"]);
        std::fs::write(e.repo.join("a.txt"), "lado\n").unwrap();
        g(&e.repo, &["commit", "-q", "-am", "lado"]);
        g(&e.repo, &["checkout", "-q", "main"]);
        std::fs::write(e.repo.join("a.txt"), "main\n").unwrap();
        g(&e.repo, &["commit", "-q", "-am", "main"]);
    }

    #[test]
    fn merge_in_progress_is_ec_044_and_only_suggests() {
        let e = env("merge");
        diverge(&e);
        g(&e.repo, &["merge", "lado"]);
        let p = diag(&e.repo, None);
        let found = p.iter().find(|p| p.ec == "EC-044").unwrap();
        assert_eq!(found.level, "erro");
        assert!(found.what.contains("merge") && found.fix.is_none());
        assert!(found.next.contains("--abort"));
    }

    #[test]
    fn rebase_in_progress_is_ec_044() {
        let e = env("rebase");
        diverge(&e);
        g(&e.repo, &["checkout", "-q", "lado"]);
        g(&e.repo, &["rebase", "main"]);
        let p = diag(&e.repo, None);
        assert!(p
            .iter()
            .any(|p| p.ec == "EC-044" && p.what.contains("rebase")));
    }

    #[test]
    fn behind_main_is_ec_020() {
        let e = env("behind");
        let w = wt(&e, "x", None);
        std::fs::write(e.repo.join("b.txt"), "b").unwrap();
        g(&e.repo, &["add", "b.txt"]);
        g(&e.repo, &["commit", "-q", "-m", "mais"]);
        let p = diag(&w, Some("x"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-020");
        assert_eq!(p[0].level, "aviso");
        assert!(p[0].what.contains("1 commit") && p[0].fix.is_none());
    }

    #[test]
    fn orphan_is_ec_021_and_can_be_ignored() {
        let e = env("orphan");
        let w = wt(&e, "x", None);
        std::fs::create_dir_all(w.join(".kaizen/estado")).unwrap();
        std::fs::write(w.join(".kaizen/estado/x.json"), "{}").unwrap();
        std::fs::write(w.join(".gitignore"), ".kaizen/\n").unwrap();
        g(&w, &["add", ".gitignore"]);
        g(&w, &["commit", "-q", "-m", "ign"]);
        let p = diag(&w, Some("x"));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].ec, "EC-021");
        assert!(p[0].next.contains("kaizen resume x"));
        assert!(diag_with(&w, Some("x"), true, &all_tools, None)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn missing_git_is_ec_045() {
        let e = env("nogit");
        let p = diag_with(&e.repo, None, false, &|n| n != "git", None).unwrap();
        assert_eq!(ecs(&p), ["EC-045"]);
        assert!(p[0].what.contains("git"));
    }

    #[test]
    fn not_a_git_repo_is_a_usage_error() {
        let e = env("nogitrepo");
        let plain = e.root.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(diag_with(&plain, None, false, &all_tools, None).is_err());
    }

    #[test]
    fn invalid_slug_is_a_usage_error() {
        let e = env("badslug");
        let err = diag_with(&e.repo, Some("../x"), false, &all_tools, None).unwrap_err();
        assert_eq!(err.ec, "EC-046");
    }

    #[test]
    fn invalid_slug_cli_uses_the_ec_format() {
        let e = env("badslug-cli");
        let (out, err, rc) = run_inner(&[
            "../x".into(),
            "--repo".into(),
            e.repo.to_string_lossy().into(),
        ]);
        assert_eq!(rc, 2);
        assert!(out.is_empty());
        assert!(err.starts_with("EC-046 O quê: slug inválido") && err.contains("  Próximo: "));
    }

    #[test]
    fn fix_without_confirmation_does_nothing() {
        let e = env("fix-no");
        let w = wt(&e, "x", None);
        std::fs::write(w.join("novo.txt"), "n").unwrap();
        let p = diag(&w, Some("x")).remove(0);
        let (rc, _) = fix_problem(&p, &|| false);
        assert_eq!(rc, 1);
        assert!(w.join("novo.txt").exists());
        assert!(g(&w, &["stash", "list"]).is_empty());
    }

    #[test]
    fn fix_with_confirmation_stashes_without_losing_work() {
        let e = env("fix-yes");
        let w = wt(&e, "x", None);
        std::fs::write(w.join("novo.txt"), "n").unwrap();
        let p = diag(&w, Some("x")).remove(0);
        let (rc, _) = fix_problem(&p, &|| true);
        assert_eq!(rc, 0);
        assert!(g(&w, &["stash", "list"]).contains("preflight-x"));
        assert!(g(&w, &["status", "--porcelain"]).is_empty());
        g(&w, &["stash", "pop", "-q"]);
        assert_eq!(std::fs::read_to_string(w.join("novo.txt")).unwrap(), "n");
    }

    #[test]
    fn fix_without_command_only_suggests() {
        let p = Problem::new(
            "EC-044",
            "erro",
            "merge a meio".into(),
            "x",
            "git merge --abort".into(),
        );
        let (rc, msg) = fix_problem(&p, &|| true);
        assert_eq!(rc, 1);
        assert!(msg.contains("à mão"));
    }

    #[test]
    fn unsafe_fix_commands_are_refused() {
        for fix in [
            vec!["git", "push"],
            vec!["rm", "-rf", "x"],
            vec!["git", "-C", "r", "stash", "drop"],
            vec!["git"],
        ] {
            let p = Problem {
                fix: Some(fix.iter().map(|s| s.to_string()).collect()),
                ..Problem::new("EC-040", "aviso", "a".into(), "b", "c".into())
            };
            let (rc, msg) = fix_problem(&p, &|| true);
            assert_eq!(rc, 2, "{fix:?}");
            assert!(msg.contains("recusada"));
        }
    }

    #[test]
    fn no_dangerous_command_in_the_source() {
        let source = include_str!("sp_preflight.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        for pattern in [
            r"reset\W+--hard",
            r"clean\W+-[a-z]*f",
            r"branch\W+-D",
            r"remove\W+--force",
            r"remove_dir_all",
            r"remove_file",
            r"stash\W+(drop|clear)",
            r"push\W+--force",
            r"checkout\W+--\W",
        ] {
            assert!(
                !Regex::new(pattern).unwrap().is_match(production),
                "{pattern}"
            );
        }
    }

    #[test]
    fn every_generated_fix_is_safe() {
        let e = env("fixes-safe");
        let w = wt(&e, "x", None);
        std::fs::write(w.join("n.txt"), "n").unwrap();
        let z = wt(&e, "z", None);
        std::fs::remove_dir_all(&z).unwrap();
        for p in diag(&w, Some("x")).into_iter().chain(diag(&e.repo, None)) {
            if let Some(fix) = &p.fix {
                assert!(safe_fix(fix), "{fix:?}");
            }
        }
    }

    #[test]
    fn cli_clean_is_rc_0() {
        let e = env("cli-clean");
        let (out, _, rc) = run_inner(&["--repo".into(), e.repo.to_string_lossy().into()]);
        assert_eq!(rc, 0);
        assert!(out.contains("limpo"));
    }

    #[test]
    fn cli_problems_are_rc_1_in_the_ec_format() {
        let e = env("cli-problems");
        let (out, _, rc) =
            run_inner(&["y".into(), "--repo".into(), e.repo.to_string_lossy().into()]);
        assert_eq!(rc, 1);
        assert!(Regex::new(r"(?m)^EC-042 O quê: ").unwrap().is_match(&out));
        assert!(out.contains("  Porquê: ") && out.contains("  Estado guardado: nada alterado"));
    }

    #[test]
    fn cli_json_has_problems_and_timing() {
        let e = env("cli-json");
        let (out, _, rc) = run_inner(&[
            "y".into(),
            "--repo".into(),
            e.repo.to_string_lossy().into(),
            "--json".into(),
        ]);
        assert_eq!(rc, 1);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["problemas"][0]["ec"], "EC-042");
        assert_eq!(v["problemas"][0]["nivel"], "erro");
        assert!(v.get("ms").is_some());
    }

    #[test]
    fn cli_not_a_repo_is_rc_2() {
        let e = env("cli-norepo");
        let plain = e.root.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let (_, err, rc) = run_inner(&["--repo".into(), plain.to_string_lossy().into()]);
        assert_eq!(rc, 2);
        assert!(err.contains("EC-"));
    }

    #[test]
    fn long_worktree_path_is_ec_036_without_creating_anything() {
        let e = env("longpath");
        let before = std::fs::read_dir(&e.root).unwrap().count();
        let p = diag_with(&e.repo, Some("y"), false, &all_tools, Some(10)).unwrap();
        assert_eq!(ecs(&p), ["EC-042", "EC-036"]);
        assert_eq!(p[1].level, "erro");
        assert!(p[1].next.contains("core.longpaths"));
        assert_eq!(std::fs::read_dir(&e.root).unwrap().count(), before);
    }

    #[test]
    fn short_worktree_path_has_no_ec_036() {
        let e = env("shortpath");
        let p = diag_with(&e.repo, Some("y"), false, &all_tools, Some(10_000)).unwrap();
        assert_eq!(ecs(&p), ["EC-042"]);
    }

    #[test]
    fn branch_of_sp_cost_does_not_scale_with_worktrees_times_sps() {
        let slugs: Vec<String> = (0..1200)
            .map(|i| format!("project-task-{i}-2026-12-15"))
            .collect();
        let start = std::time::Instant::now();
        let mut hits = 0;
        for _ in 0..18 {
            for slug in &slugs {
                if branch_of_sp(slug, Some("agent/foodlister-redesign-mockups-e-i")) {
                    hits += 1;
                }
            }
        }
        assert_eq!(hits, 0);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "branch_of_sp too slow: {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn branch_of_sp_accepts_date_less_and_numbered_branches() {
        assert!(branch_of_sp("foo-2026-12-03", Some("agent/foo-2026-12-03")));
        assert!(branch_of_sp("foo-2026-12-03", Some("agent/foo")));
        assert!(branch_of_sp("foo-2026-12-03", Some("agent/foo-2")));
        assert!(!branch_of_sp("foo-2026-12-03", Some("agent/foobar")));
        assert!(!branch_of_sp("foo", None));
    }

    #[test]
    fn fast_with_real_worktrees() {
        let e = env("perf");
        for s in ["a", "b", "c"] {
            let w = wt(&e, s, None);
            std::fs::write(w.join("x.txt"), "x").unwrap();
        }
        let started = std::time::Instant::now();
        diag(&e.root.join("wt-a"), Some("a"));
        assert!(started.elapsed().as_secs_f64() < 2.0);
    }
}
