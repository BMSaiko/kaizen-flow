use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use kf_orq::proc::{self, RunError, Saida};
use kf_sp::sp_preflight::{main_branch, worktrees};

pub const ROLE: &str = "revisor";
pub const RC_FAILED: i32 = 1;
pub const RC_USAGE: i32 = 2;
pub const RC_TIMEOUT: i32 = 3;
const DEFAULT_TIMEOUT: u64 = 900;
const SHIPPED_CONFIG: &str = include_str!("../../../../core/.claude/modelos.json");
const SESSION_PLACEHOLDER: &str = "<uuid>";
pub const FORMAT: &str =
    "[bloqueante|menor] ficheiro:linha descrição | verificar: como confirmar a correção";
pub const VERDICT_FORMAT: &str = "VEREDICTO: <N> bloqueantes, <M> menores";
const TOOLS: &str = "Read,Grep,Glob,Bash";
pub const READ_ONLY: [&str; 7] = [
    "Read",
    "Grep",
    "Glob",
    "Bash(git diff:*)",
    "Bash(git log:*)",
    "Bash(git show:*)",
    "Bash(git status:*)",
];
const NO_MAIN_BRANCH: &str = "sem ramo principal detetável";
const DENIED: &str = "Bash(git * --output*)";
static FINDING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[(bloqueante|menor)\]\s+\S+:\d\S*\s+[^\s|].*\s\|\s*verificar:\s*\S")
        .expect("regex")
});
pub const CHECKLISTS: [&str; 3] = ["codigo", "ui", "docs"];

pub type Res<T> = Result<T, String>;
pub type Runner<'a> = &'a dyn Fn(&[String], &str, &str, Duration) -> Result<Saida, RunError>;

pub fn slug_of(sp: &Path) -> String {
    sp.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read(path: &Path) -> Res<String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Debug, PartialEq)]
pub struct Pinned {
    pub model: String,
    pub effort: String,
}

fn role_text(role: &Value, field: &str) -> String {
    role.get(field)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn shipped() -> Res<Pinned> {
    let data: Value = serde_json::from_str(SHIPPED_CONFIG)
        .map_err(|e| format!("config embutida inválida: {e}"))?;
    let role = kf_modelos::papel(&data, ROLE)?;
    Ok(Pinned {
        model: role_text(role, "model"),
        effort: role_text(role, "effort"),
    })
}

pub fn check_config(models: &Path) -> Res<Pinned> {
    let pinned = shipped()?;
    let data = kf_modelos::load(models)?;
    let role = kf_modelos::papel(&data, ROLE)?;
    let (model, effort) = (role_text(role, "model"), role_text(role, "effort"));
    let refuse = |field: &str, found: &str, expected: &str| {
        Err(format!(
            "papel {ROLE} em {}: {field} é '{found}', esperado '{expected}'",
            models.display()
        ))
    };
    if model != pinned.model {
        return refuse("model", &model, &pinned.model);
    }
    if effort != pinned.effort {
        return refuse("effort", &effort, &pinned.effort);
    }
    match role.get("fallback") {
        Some(f) => refuse("fallback", &f.to_string(), "sem fallback"),
        None => Ok(pinned),
    }
}

pub fn command(models: &Path, session: &str) -> Res<Vec<String>> {
    let pinned = check_config(models)?;
    let mut cmd: Vec<&str> = vec![
        "claude",
        "-p",
        "--model",
        &pinned.model,
        "--effort",
        &pinned.effort,
        "--session-id",
        session,
        "--restricted",
        "--strict-mcp-config",
        "--tools",
        TOOLS,
        "--permission-prompts",
        "none",
        "--allowedTools",
    ];
    cmd.extend(READ_ONLY);
    cmd.extend(["--disallowedTools", DENIED]);
    Ok(cmd.into_iter().map(String::from).collect())
}

fn new_session() -> String {
    let word = || RandomState::new().build_hasher().finish();
    let (a, b) = (word(), word());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

#[derive(Debug, PartialEq)]
pub struct Review {
    pub findings: Vec<String>,
    pub blocking: usize,
    pub minor: usize,
}

fn verdict(line: &str) -> Option<(usize, usize)> {
    let (n, m) = line
        .strip_prefix("VEREDICTO: ")?
        .strip_suffix(" menores")?
        .split_once(" bloqueantes, ")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(n) || !digits(m) {
        return None;
    }
    Some((n.parse().ok()?, m.parse().ok()?))
}

pub fn parse_review(stdout: &str) -> Res<Review> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some((last, body)) = lines.split_last() else {
        return Err("o revisor não escreveu nada".into());
    };
    let Some((blocking, minor)) = verdict(last) else {
        return Err(format!(
            "sem veredicto: a última linha é '{last}', esperado '{VERDICT_FORMAT}'"
        ));
    };
    let mut review = Review {
        findings: vec![],
        blocking: 0,
        minor: 0,
    };
    for line in body {
        match FINDING.captures(line).map(|c| c[1].to_string()).as_deref() {
            Some("bloqueante") => review.blocking += 1,
            Some(_) => review.minor += 1,
            None if line.starts_with("[bloqueante") || line.starts_with("[menor") => {
                return Err(format!("achado malformado: {line}"));
            }
            None => continue,
        }
        review.findings.push(line.to_string());
    }
    if (review.blocking, review.minor) != (blocking, minor) {
        return Err(format!(
            "veredicto não bate com os achados: diz {blocking} bloqueantes e {minor} menores, há {} e {}",
            review.blocking, review.minor
        ));
    }
    Ok(review)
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

pub fn main_base(cwd: &str) -> Option<String> {
    let repo = Path::new(cwd);
    let main_checkout = worktrees(repo).into_iter().next()?.path;
    main_branch(repo, &main_checkout)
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

pub fn prompt(sp: &Path, base: &str, stat: &str, kind: &str, only: &[String]) -> Res<String> {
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
    let range = diff_range(base);
    let lines = vec![
        format!("# Review independente de {}", slug_of(sp)),
        String::new(),
        format!("És o revisor. Lê o diff com `git diff {range}` e o código à volta com Read, Grep e Glob."),
        "Só lês: nunca corrijas, não faças commit, não edites nada. As correções são do executor.".into(),
        "Critérios: bloqueante = bug, regressão, falha de segurança ou teste em falta; menor = estilo e nomes.".into(),
        String::new(),
        sections.join("\n\n"),
        String::new(),
        format!("## Diff (`git diff {range} --stat`)"),
        stat.to_string(),
        String::new(),
        scope,
        String::new(),
        format!("## Checklist ({kind})"),
        checklist(kind)?,
        String::new(),
        "## Resposta".into(),
        "Texto simples, sem listas nem blocos de código. Um achado por linha, a começar por `[`, neste formato:".into(),
        FORMAT.into(),
        "O número de linha e o `| verificar:` são obrigatórios; se o achado for do ficheiro todo, usa a linha 1.".into(),
        "A última linha é sempre o veredicto, com as contagens exatas dos achados (0 e 0 se não houver nenhum):".into(),
        VERDICT_FORMAT.into(),
        String::new(),
    ];
    Ok(lines.join("\n"))
}

#[derive(Debug, Default)]
pub struct Args {
    pub sp: String,
    pub achados: String,
    pub base: Option<String>,
    pub cwd: Option<String>,
    pub checklist: String,
    pub only: Vec<String>,
    pub models: Option<String>,
    pub timeout: u64,
    pub dry_run: bool,
}

pub const USAGE: &str = "kf sp-revisor --sp SP.md --achados F [--base B] [--cwd D] [--checklist codigo|ui|docs] [--rever-so ITEM...] [--modelos F] [--timeout S] [--dry-run]";

pub const FLAGS: [&str; 8] = [
    "--sp",
    "--base",
    "--achados",
    "--cwd",
    "--checklist",
    "--rever-so",
    "--modelos",
    "--timeout",
];

pub fn parse(args: &[String]) -> Res<Args> {
    let mut a = Args {
        checklist: "codigo".into(),
        timeout: DEFAULT_TIMEOUT,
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
            "--sp" => a.sp = val(&mut i, "--sp")?,
            "--base" => a.base = Some(val(&mut i, "--base")?),
            "--achados" => a.achados = val(&mut i, "--achados")?,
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
            "--modelos" => a.models = Some(val(&mut i, "--modelos")?),
            "--timeout" => {
                a.timeout = val(&mut i, "--timeout")?
                    .parse()
                    .ok()
                    .filter(|s| *s > 0)
                    .ok_or("argument --timeout: expected a positive number of seconds")?
            }
            "--dry-run" => a.dry_run = true,
            other => return Err(format!("unrecognized arguments: {other}\nuso: {USAGE}")),
        }
        i += 1;
    }
    for (flag, value) in [("--sp", &a.sp), ("--achados", &a.achados)] {
        if value.is_empty() {
            return Err(format!("the following arguments are required: {flag}"));
        }
    }
    Ok(a)
}

pub struct Ctx<'a> {
    pub models: PathBuf,
    pub main_base: &'a dyn Fn(&str) -> Option<String>,
    pub stat: &'a dyn Fn(&str, &str) -> Res<String>,
    pub run: Runner<'a>,
}

struct Failure {
    rc: i32,
    reason: String,
    retry: String,
}

pub fn execute(argv: &[String], ctx: &Ctx, out: &mut String, err: &mut String) -> i32 {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            discard_stale_after_usage_error(argv, err);
            err.push_str(&format!(
                "error: {e}\ncorrer: {}\n",
                full_command(&known_options(argv))
            ));
            return RC_USAGE;
        }
    };
    match review(&a, argv, ctx, out) {
        Ok(()) => 0,
        Err(f) => {
            err.push_str(&format!("erro: {}\ncorrer: {}\n", f.reason, f.retry));
            f.rc
        }
    }
}

fn is_findings(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .all(|l| l.is_empty() || l.starts_with("[bloqueante]") || l.starts_with("[menor]"))
}

fn remove_stale(findings: &Path) -> Res<()> {
    let at = |e: std::io::Error| format!("{}: {e}", findings.display());
    let old = match std::fs::read(findings) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other.map_err(at)?,
    };
    if !is_findings(&String::from_utf8_lossy(&old)) {
        return Err(format!(
            "{} já existe e não é um ficheiro de achados: escolher outro --achados",
            findings.display()
        ));
    }
    std::fs::remove_file(findings).map_err(at)
}

fn discard_stale_after_usage_error(argv: &[String], err: &mut String) {
    if argv.iter().any(|x| x == "--dry-run") {
        return;
    }
    let known = known_options(argv);
    let at = known.iter().position(|x| x == "--achados");
    if let Some(Err(e)) = at.map(|i| remove_stale(Path::new(&known[i + 1]))) {
        err.push_str(&format!("erro: {e}\n"));
    }
}

fn save(findings: &Path, review: &Review) -> Res<()> {
    let mut name = findings.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = findings.with_file_name(name);
    let text: String = review.findings.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, findings))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", findings.display())
        })
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.trim().lines().collect();
    lines[lines.len().saturating_sub(5)..].join("\n")
}

fn exit_reason(done: &Saida) -> String {
    let detail = [&done.stderr, &done.stdout]
        .into_iter()
        .map(|s| tail(s))
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "sem saída".into());
    format!("o revisor saiu com rc {}: {detail}", done.rc)
}

fn review(a: &Args, argv: &[String], ctx: &Ctx, out: &mut String) -> Result<(), Failure> {
    let fail = |rc: i32| {
        move |reason: String| Failure {
            rc,
            retry: retry_after(&reason, a, argv),
            reason,
        }
    };
    let findings = Path::new(&a.achados);
    let cwd = a.cwd.clone().unwrap_or_else(|| {
        std::env::current_dir()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let session = if a.dry_run {
        SESSION_PLACEHOLDER.to_string()
    } else {
        remove_stale(findings).map_err(fail(RC_USAGE))?;
        new_session()
    };
    let models = a.models.as_ref().map_or(ctx.models.as_path(), Path::new);
    let cmd = command(models, &session).map_err(fail(RC_USAGE))?;
    let base = a
        .base
        .clone()
        .or_else(|| (ctx.main_base)(&cwd))
        .ok_or_else(|| format!("{NO_MAIN_BRANCH} em {cwd}: indicar --base"))
        .map_err(fail(RC_USAGE))?;
    let stat = (ctx.stat)(&base, &cwd).map_err(fail(RC_FAILED))?;
    let text =
        prompt(Path::new(&a.sp), &base, &stat, &a.checklist, &a.only).map_err(fail(RC_FAILED))?;
    if a.dry_run {
        out.push_str(&format!("{} · {cwd}\n{text}", cmd.join(" ")));
        return Ok(());
    }
    let parent = findings.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(p) = parent.filter(|p| !p.is_dir()) {
        let reason = format!("pasta inexistente: {}", p.display());
        return Err(fail(RC_FAILED)(reason));
    }
    let done = (ctx.run)(&cmd, &text, &cwd, Duration::from_secs(a.timeout));
    if let Err(RunError::Failed(e)) = &done {
        return Err(fail(RC_FAILED)(format!("o revisor não arrancou: {e}")));
    }
    out.push_str(&format!("sessão {session}\n"));
    let done = done.map_err(|_| Failure {
        rc: RC_TIMEOUT,
        reason: format!("o revisor excedeu {}s e foi terminado", a.timeout),
        retry: full_command(&replaced(
            argv,
            "--timeout",
            &a.timeout.saturating_mul(2).max(DEFAULT_TIMEOUT).to_string(),
        )),
    })?;
    if done.rc != 0 {
        return Err(fail(RC_FAILED)(exit_reason(&done)));
    }
    let review = parse_review(&done.stdout).map_err(fail(RC_FAILED))?;
    save(findings, &review).map_err(fail(RC_FAILED))?;
    out.push_str(&format!(
        "{} bloqueantes, {} menores · {}\n",
        review.blocking,
        review.minor,
        findings.display()
    ));
    Ok(())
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
        .filter(|x| x.as_str() != "--dry-run")
        .map(|x| quoted(x))
        .collect();
    for (flag, missing) in [("--sp", "<SP.md>"), ("--achados", "<ficheiro>")] {
        if !argv.iter().any(|x| x == flag) {
            parts.push(format!("{flag} {missing}"));
        }
    }
    format!("kf sp-revisor {}", parts.join(" "))
}

fn known_options(argv: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    for flag in ["--sp", "--achados", "--base", "--cwd"] {
        let value = argv
            .iter()
            .rposition(|x| x == flag)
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
    match out.iter().rposition(|x| x == flag) {
        Some(i) if i + 1 < out.len() => out[i + 1] = value.to_string(),
        _ => out.extend([flag.to_string(), value.to_string()]),
    }
    out
}

fn retry_after(error: &str, a: &Args, argv: &[String]) -> String {
    let mut argv = argv.to_vec();
    if !Path::new(&a.sp).is_file() {
        argv = replaced(&argv, "--sp", "<SP.md>");
    }
    if a.cwd.as_deref().is_some_and(|d| !Path::new(d).is_dir()) {
        argv = replaced(&argv, "--cwd", "<dir>");
    } else if error.starts_with("git diff") || error.starts_with(NO_MAIN_BRANCH) {
        argv = replaced(&argv, "--base", "<ramo>");
    }
    full_command(&argv)
}

fn run_process(
    argv: &[String],
    input: &str,
    cwd: &str,
    timeout: Duration,
) -> Result<Saida, RunError> {
    let value = |flag: &str| {
        argv.iter()
            .position(|x| x == flag)
            .and_then(|i| argv.get(i + 1))
            .map_or("", String::as_str)
    };
    eprintln!(
        "revisor a correr em {} (até {}s) · sessão {}",
        value("--model"),
        timeout.as_secs(),
        value("--session-id")
    );
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    proc::run_with_input(&argv, Some(cwd), input, timeout)
}

pub fn run(args: &[String]) -> u8 {
    let root = crate::root::vault_root();
    let ctx = Ctx {
        models: root.join(".claude").join("modelos.json"),
        main_base: &main_base,
        stat: &git_diff,
        run: &run_process,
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
