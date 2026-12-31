//! `kf wt-curator [--aplicar] [--json] [--hook] [--refresh] [--dias N] [--repo DIR]`: curador de worktrees `agent/*`.
//! Referência: `scripts/wt-curator.py`. Camada por cima de `kf sb-worktree` (`report`, `clean`) e do `prune`; dry-run por defeito.
//! `--hook` nunca falha: erro = silêncio e rc 0; refresca a cache em segundo plano.

use kf_guard::push_guard::kf_bin;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::cli;
use crate::time;

type R<T> = Result<T, String>;

const DIAS_DEFEITO: i64 = 7;
const CACHE_TTL: i64 = 600;
const IDLE_HOURS: i64 = 24;

thread_local! {
    static ESPIONAGEM: RefCell<Vec<Vec<String>>> = const { RefCell::new(Vec::new()) };
    static SPAWN_FALSO: RefCell<Option<Vec<(PathBuf, i64)>>> = const { RefCell::new(None) };
}

fn exec_git(repo: &Path, args: &[&str]) -> (i32, String, String) {
    ESPIONAGEM.with(|e| {
        e.borrow_mut()
            .push(args.iter().map(|s| s.to_string()).collect());
    });
    match kf_git::command_in(repo).args(args).output() {
        Ok(o) => (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        ),
        Err(e) => (-1, String::new(), e.to_string()),
    }
}

fn curator_git(repo: &Path, args: &[&str]) -> R<String> {
    let (rc, out, err) = exec_git(repo, args);
    if rc != 0 {
        let msg = if !err.trim().is_empty() { err } else { out };
        return Err(format!("git {}: {}", args.join(" "), msg.trim()));
    }
    Ok(out.trim().to_string())
}

fn git_ok(repo: &Path, args: &[&str]) -> (bool, String) {
    let (rc, out, _) = exec_git(repo, args);
    (rc == 0, out)
}

pub fn common_dir(repo: &Path) -> R<PathBuf> {
    Ok(PathBuf::from(
        curator_git(
            repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?
        .trim(),
    ))
}

pub fn main_root(repo: &Path) -> R<PathBuf> {
    Ok(common_dir(repo)?
        .parent()
        .unwrap_or(Path::new("/"))
        .to_path_buf())
}

fn toplevel(cwd: &Path) -> R<PathBuf> {
    Ok(PathBuf::from(curator_git(
        cwd,
        &["rev-parse", "--show-toplevel"],
    )?))
}

struct ReportRow {
    slug: String,
    path: String,
    dirty: bool,
    ahead: i64,
    motivo: String,
}

fn report(repo: &Path, atual: Option<&Path>) -> R<Vec<ReportRow>> {
    let mut c = Command::new(kf_bin());
    c.args([
        "sb-worktree",
        "report",
        "--json",
        "--repo",
        &repo.to_string_lossy(),
    ]);
    if let Some(a) = atual {
        c.current_dir(a);
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "kf sb-worktree report falhou".into()
        } else {
            err
        });
    }
    let texto = String::from_utf8_lossy(&out.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(texto.trim()).unwrap_or_default();
    let mut rows = Vec::new();
    if let Some(arr) = v.as_array() {
        for r in arr {
            rows.push(ReportRow {
                slug: r["slug"].as_str().unwrap_or("").to_string(),
                path: r["path"].as_str().unwrap_or("").to_string(),
                dirty: r["dirty"].as_bool().unwrap_or(false),
                ahead: r["ahead"].as_i64().unwrap_or(0),
                motivo: r["motivo"].as_str().unwrap_or("").to_string(),
            });
        }
    }
    Ok(rows)
}

fn clean(repo: &Path, slug: &str) -> R<String> {
    let out = Command::new(kf_bin())
        .args([
            "sb-worktree",
            "clean",
            slug,
            "--repo",
            &repo.to_string_lossy(),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "kf sb-worktree clean falhou".into()
        });
    }
    Ok(stdout)
}

fn sbwt_map(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let (rc, texto, _) = exec_git(root, &["config", "--get-regexp", r"^sbwt\."]);
    if rc == 0 {
        for linha in texto.lines() {
            if let Some((chave, valor)) = linha.split_once(' ') {
                out.insert(chave.to_string(), valor.to_string());
            }
        }
    }
    out
}

fn cfg(sbwt: &HashMap<String, String>, chave: &str) -> String {
    sbwt.get(chave).cloned().unwrap_or_default()
}

fn unique_prefix(sps_root: &HashMap<String, String>, prefix: &str) -> Option<String> {
    if prefix.len() < 8 {
        return None;
    }
    let mut found = sps_root.keys().filter(|k| k.starts_with(prefix));
    let first = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some(first.clone())
}

fn resolve_slug(
    sbwt: &HashMap<String, String>,
    sps_root: &HashMap<String, String>,
    name: &str,
) -> String {
    let mut candidates = vec![cfg(sbwt, &format!("sbwt.{name}.slug"))];
    for (k, v) in sbwt {
        if let Some(key) = k
            .strip_prefix("sbwt.")
            .and_then(|x| x.strip_suffix(".slug"))
        {
            if key != name && (name.ends_with(key) || key.starts_with(name)) {
                candidates.push(v.clone());
            }
        }
    }
    let candidates: Vec<String> = candidates.into_iter().filter(|c| !c.is_empty()).collect();
    for c in &candidates {
        if sps_root.contains_key(c) {
            return c.clone();
        }
        if let Some(full) = unique_prefix(sps_root, c) {
            return full;
        }
    }
    if let Some(c) = candidates.first() {
        return c.clone();
    }
    unique_prefix(sps_root, name).unwrap_or_default()
}

fn base_valida(root: &Path, base: &str) -> R<String> {
    for cand in [base, "origin/HEAD", "main", "master"] {
        let spec = format!("{cand}^{{commit}}");
        let (ok, _) = git_ok(root, &["rev-parse", "--verify", "--quiet", &spec]);
        if ok {
            return Ok(cand.to_string());
        }
    }
    Err(format!(
        "base '{base}' inexistente e sem origin/HEAD, main ou master"
    ))
}

fn sps(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let c = kf_config::ler(root);
    let raiz = root.join(kf_config::sp_root(&c));
    let mut avisos = String::new();
    for s in kf_sp::sp_list::collect(&raiz, true, &mut avisos) {
        out.insert(s.slug, s.status);
    }
    out
}

fn state_in_worktree(wt: &Path, slug: &str) -> Option<String> {
    let spec = format!(":(glob)**/sp/*/{slug}-*.md");
    let (_, out) = git_ok(wt, &["ls-files", "--cached", &spec]);
    for linha in out.lines() {
        let partes: Vec<&str> = linha.trim().split('/').collect();
        if partes.len() >= 3 && matches!(partes[partes.len() - 2], "TODO" | "Doing" | "Done") {
            return Some(partes[partes.len() - 2].to_string());
        }
    }
    None
}

fn idade_dias(repo: &Path, ramo: &str) -> f64 {
    let (_, out) = git_ok(repo, &["log", "-1", "--format=%ct", ramo]);
    let ts = out.trim();
    if cli::e_inteiro(ts) {
        (time::agora() - ts.parse::<i64>().unwrap_or(0)) as f64 / 86400.0
    } else {
        0.0
    }
}

#[derive(Clone)]
pub struct Linha {
    pub slug: String,
    pub path: String,
    pub branch: String,
    pub classe: String,
    pub acao: String,
    pub motivo: String,
}

fn worktree_linha(
    root: &Path,
    r: &ReportRow,
    sps_root: &HashMap<String, String>,
    sbwt: &HashMap<String, String>,
    dias: f64,
) -> Linha {
    let name = r.slug.clone();
    let branch = format!("agent/{name}");
    let slug = resolve_slug(sbwt, sps_root, &name);
    let mk = |classe: &str, acao: &str, motivo: String| Linha {
        slug: name.clone(),
        path: r.path.clone(),
        branch: branch.clone(),
        classe: classe.to_string(),
        acao: acao.to_string(),
        motivo,
    };
    if r.motivo == "worktree da sessão atual" {
        return mk("atual", "ficar", r.motivo.clone());
    }
    if r.dirty {
        return mk("suja", "ficar", r.motivo.clone());
    }
    let mut estado = if !slug.is_empty() {
        sps_root.get(&slug).cloned()
    } else {
        None
    };
    if estado.is_none() && !slug.is_empty() {
        estado = state_in_worktree(Path::new(&r.path), &slug);
    }
    let Some(estado) = estado else {
        return mk(
            "sem-sp",
            "rever",
            "sem slug gravado ou SP inexistente em sp/{TODO,Doing,Done}".into(),
        );
    };
    if r.ahead > 0 {
        let idade = idade_dias(root, &branch);
        if idade > dias {
            return mk(
                "parada",
                "rever",
                format!(
                    "{} commit(s) por integrar, parada há {} dias",
                    r.ahead, idade as i64
                ),
            );
        }
        return mk("por-integrar", "ficar", r.motivo.clone());
    }
    if estado == "Done" {
        return mk(
            "sp-done-viva",
            "limpar",
            "SP em Done, integrada e limpa".into(),
        );
    }
    mk("integrada", "limpar", r.motivo.clone())
}

fn linha_orfa(name: &str, ramo: &str, acao: &str, motivo: String) -> Linha {
    Linha {
        slug: name.to_string(),
        path: "-".into(),
        branch: ramo.to_string(),
        classe: "ramo-orfao".into(),
        acao: acao.into(),
        motivo,
    }
}

fn orfao(
    root: &Path,
    ramo: &str,
    fundidos_head: &HashSet<String>,
    head: &str,
    sbwt: &HashMap<String, String>,
    bases: &HashMap<String, R<String>>,
) -> Linha {
    let name = ramo.strip_prefix("agent/").unwrap_or(ramo).to_string();
    let c = cfg(sbwt, &format!("sbwt.{name}.base"));
    let (base, fundido) = if c.is_empty() {
        (head.to_string(), fundidos_head.contains(ramo))
    } else {
        match bases.get(&c) {
            Some(Ok(b)) => {
                let (ok, _) = git_ok(root, &["merge-base", "--is-ancestor", ramo, b]);
                (b.clone(), ok)
            }
            _ => (c, false),
        }
    };
    if fundido {
        let spec = format!("{ramo}@{{upstream}}");
        let (ok_up, up_out) = git_ok(root, &["rev-parse", "--abbrev-ref", &spec]);
        let up = up_out.trim().to_string();
        if ok_up && !up.is_empty() {
            let (ok, _) = git_ok(root, &["merge-base", "--is-ancestor", ramo, &up]);
            if !ok {
                return linha_orfa(
                    &name,
                    ramo,
                    "rever",
                    format!(
                        "fundido em {base} mas à frente de {up}: push do ramo ou apagar o remoto"
                    ),
                );
            }
        }
        return linha_orfa(
            &name,
            ramo,
            "limpar",
            format!("ramo sem worktree, já fundido em {base}"),
        );
    }
    linha_orfa(
        &name,
        ramo,
        "rever",
        format!("ramo sem worktree com commits fora de {base}"),
    )
}

fn paralelo<T, O>(itens: &[T], f: impl Fn(&T) -> O + Sync + Send) -> Vec<O>
where
    T: Sync,
    O: Send,
{
    let f = std::sync::Arc::new(f);
    std::thread::scope(|s| {
        itens
            .iter()
            .map(|i| {
                let f = f.clone();
                s.spawn(move || f(i))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| panic!("thread falhou")))
            .collect()
    })
}

fn orphans(root: &Path, vistos: &HashSet<String>, sbwt: &HashMap<String, String>) -> R<Vec<Linha>> {
    let ramos: Vec<String> = curator_git(
        root,
        &["branch", "--list", "agent/*", "--format=%(refname:short)"],
    )?
    .lines()
    .map(|l| l.trim().to_string())
    .filter(|r| !r.is_empty() && !vistos.contains(r))
    .collect();
    if ramos.is_empty() {
        return Ok(Vec::new());
    }
    let head = curator_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let fundidos: HashSet<String> = curator_git(
        root,
        &[
            "branch",
            "--merged",
            "HEAD",
            "--list",
            "agent/*",
            "--format=%(refname:short)",
        ],
    )?
    .lines()
    .map(|l| l.trim().to_string())
    .collect();
    let mut bases: HashMap<String, R<String>> = HashMap::new();
    for (_chave, valor) in sbwt {
        if _chave.ends_with(".base") && !bases.contains_key(valor.as_str()) {
            bases.insert(valor.clone(), base_valida(root, valor));
        }
    }
    Ok(paralelo(&ramos, |r| {
        orfao(root, r, &fundidos, &head, sbwt, &bases)
    }))
}

pub(crate) fn inventario(repo: &Path, atual: Option<&Path>, dias: i64) -> R<Vec<Linha>> {
    let root = main_root(repo)?;
    let sps_root = sps(&root);
    let sbwt = sbwt_map(&root);
    let rows = report(repo, atual)?;
    let linhas: Vec<Linha> = paralelo(&rows, |r| {
        worktree_linha(&root, r, &sps_root, &sbwt, dias as f64)
    });
    let vistos: HashSet<String> = linhas.iter().map(|l| l.branch.clone()).collect();
    let mut out = linhas;
    out.extend(orphans(&root, &vistos, &sbwt)?);
    Ok(out)
}

fn is_vault(root: &Path) -> bool {
    root.join("scripts").join("sb.py").exists()
}

fn ramo_principal_ok(root: &Path) -> (bool, String) {
    let ramo = curator_git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    if is_vault(root) {
        (ramo == "master", ramo)
    } else {
        (ramo != "HEAD" && !ramo.starts_with("agent/"), ramo)
    }
}

fn prune(root: &Path, name: &str) -> R<String> {
    curator_git(root, &["worktree", "prune"])?;
    let ramo = format!("agent/{name}");
    if !curator_git(root, &["branch", "--list", &ramo])?.is_empty() {
        curator_git(root, &["branch", "-d", &ramo])?;
    }
    Ok(format!("agente '{name}' limpo"))
}

pub fn aplicar(repo: &Path, linhas: &[Linha]) -> R<Vec<String>> {
    let root = main_root(repo)?;
    let (ok, ramo) = ramo_principal_ok(&root);
    if !ok {
        return Ok(vec![format!(
            "SB-VERIFY: checkout principal em '{ramo}', não em master; nada removido"
        )]);
    }
    let mut out = Vec::new();
    for l in linhas.iter().filter(|l| l.acao == "limpar") {
        let res = if l.classe == "ramo-orfao" {
            prune(&root, &l.slug)
        } else {
            clean(repo, &l.slug)
        };
        match res {
            Ok(s) => out.push(format!("{}: {s}", l.slug)),
            Err(e) => out.push(format!("{}: erro: {e}", l.slug)),
        }
    }
    let (ok, ramo) = ramo_principal_ok(&root);
    if !ok {
        out.push(format!(
            "SB-VERIFY: checkout principal ficou em '{ramo}'; correr git checkout master"
        ));
    }
    Ok(out)
}

fn texto(linhas: &[Linha]) -> Vec<String> {
    if linhas.is_empty() {
        return vec!["sem worktrees nem ramos agent/*".into()];
    }
    linhas
        .iter()
        .map(|l| format!("{:<13} {:<6} {} — {}", l.classe, l.acao, l.slug, l.motivo))
        .collect()
}

fn json_linhas(linhas: &[Linha]) -> String {
    let arr: Vec<serde_json::Value> = linhas
        .iter()
        .map(|l| {
            serde_json::json!({
                "slug": l.slug,
                "path": l.path,
                "branch": l.branch,
                "classe": l.classe,
                "acao": l.acao,
                "motivo": l.motivo,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::Value::Array(arr)).unwrap_or_default()
}

fn cache(repo: &Path) -> R<PathBuf> {
    Ok(common_dir(repo)?.join("wt-curator-hook.txt"))
}

fn linha_hook(repo: &Path, dias: i64) -> String {
    let atual = toplevel(&std::env::current_dir().unwrap_or_default()).ok();
    match inventario(repo, atual.as_deref(), dias) {
        Ok(linhas) => {
            let n = linhas.iter().filter(|l| l.acao == "limpar").count();
            let m = linhas.iter().filter(|l| l.acao == "rever").count();
            if n + m > 0 {
                format!("wt-curator: {n} a limpar, {m} a rever → /wt-clean")
            } else {
                String::new()
            }
        }
        Err(_) => String::new(),
    }
}

fn refresh(repo: &Path, dias: i64) -> i32 {
    if let Ok(c) = cache(repo) {
        let _ = std::fs::write(c, linha_hook(repo, dias));
    }
    0
}

fn lanc_refresh(repo: &Path, dias: i64) {
    if SPAWN_FALSO.with(|s| s.borrow().is_some()) {
        SPAWN_FALSO.with(|s| {
            if let Some(v) = s.borrow_mut().as_mut() {
                v.push((repo.to_path_buf(), dias));
            }
        });
        return;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let args = [
        "wt-curator".to_string(),
        "--refresh".to_string(),
        "--repo".to_string(),
        repo.to_string_lossy().into_owned(),
        "--dias".to_string(),
        dias.to_string(),
    ];
    let base = || {
        let mut c = Command::new(&exe);
        c.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    {
        if Command::new("setsid")
            .arg(&exe)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_err()
        {
            let _ = base().spawn();
        }
    }
}

fn hook(repo: &Path, dias: i64) -> (String, i32) {
    let Ok(c) = cache(repo) else {
        return (String::new(), 0);
    };
    let mut out = String::new();
    if let Ok(linha) = std::fs::read_to_string(&c) {
        let linha = linha.trim();
        if !linha.is_empty() {
            out = format!("{linha}\n");
        }
    }
    let velho = match std::fs::metadata(&c).and_then(|m| m.modified()) {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => time::agora() - d.as_secs() as i64 > CACHE_TTL,
            Err(_) => true,
        },
        Err(_) => true,
    };
    if velho {
        lanc_refresh(repo, dias);
    }
    (out, 0)
}

fn git_dir(wt: &Path) -> Option<PathBuf> {
    curator_git(wt, &["rev-parse", "--absolute-git-dir"])
        .ok()
        .map(PathBuf::from)
}

fn idle_seconds(wt: &Path) -> Option<i64> {
    let dir = git_dir(wt)?;
    let latest = [wt.join(".git"), dir.join("HEAD"), dir.join("logs/HEAD")]
        .iter()
        .filter_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .max()?;
    Some(time::agora() - latest)
}

fn occupied(wt: &Path) -> bool {
    let Ok(target) = wt.canonicalize() else {
        return false;
    };
    let Ok(procs) = std::fs::read_dir("/proc") else {
        return false;
    };
    procs
        .flatten()
        .filter_map(|p| std::fs::read_link(p.path().join("cwd")).ok())
        .any(|cwd| cwd.starts_with(&target))
}

fn apply_idle_rule(repo: &Path, lines: &mut [Linha], hours: i64) {
    let merged = merged_and_clean(repo);
    for l in lines.iter_mut() {
        let orphan_session = l.classe == "sem-sp" && merged.contains(&l.slug);
        if l.classe == "ramo-orfao" || !(orphan_session || l.acao == "limpar") {
            continue;
        }
        let wt = PathBuf::from(&l.path);
        if occupied(&wt) {
            l.acao = "ficar".into();
            l.motivo = "processo ativo dentro da worktree".into();
        } else if idle_seconds(&wt).is_none_or(|s| s < hours * 3600) {
            l.acao = "ficar".into();
            l.motivo = format!("usada há menos de {hours} h");
        } else {
            l.acao = "limpar".into();
            l.motivo = format!("integrada, limpa e parada há mais de {hours} h");
        }
    }
}

fn merged_and_clean(repo: &Path) -> HashSet<String> {
    report(repo, None)
        .map(|rows| {
            rows.into_iter()
                .filter(|r| !r.dirty && r.ahead == 0)
                .map(|r| r.slug)
                .collect()
        })
        .unwrap_or_default()
}

fn repositories(dir: &Path) -> Vec<PathBuf> {
    if dir.join(".git").is_dir() {
        return vec![dir.to_path_buf()];
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(".git").is_dir())
        .collect();
    found.sort();
    found
}

fn sweep(dirs: &[String], days: i64, hours: i64, apply: bool) -> (String, String, i32) {
    let atual = toplevel(&std::env::current_dir().unwrap_or_default()).ok();
    let (mut out, mut err, mut rc) = (String::new(), String::new(), 0);
    for repo in dirs.iter().flat_map(|d| repositories(Path::new(d))) {
        let result = inventario(&repo, atual.as_deref(), days).and_then(|mut lines| {
            apply_idle_rule(&repo, &mut lines, hours);
            let targets = lines.iter().filter(|l| l.acao == "limpar").count();
            if targets == 0 {
                return Ok(Vec::new());
            }
            if apply {
                aplicar(&repo, &lines)
            } else {
                Ok(texto(&lines))
            }
        });
        match result {
            Ok(done) if done.is_empty() => {}
            Ok(done) => {
                if done.iter().any(|l| l.contains(": erro: ")) {
                    rc = 1;
                }
                out.push_str(&format!("== {}\n{}\n", repo.display(), done.join("\n")));
            }
            Err(e) => {
                err.push_str(&format!("{}: erro: {e}\n", repo.display()));
                rc = 1;
            }
        }
    }
    if out.is_empty() && rc == 0 {
        out.push_str("nada a limpar\n");
    }
    (out, err, rc)
}

fn values(args: &[String], flag: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

pub fn executar(args: &[String]) -> (String, String, i32) {
    let dias = match cli::valor(args, "--dias") {
        Some(v) => match v.parse::<i64>() {
            Ok(d) => d,
            Err(_) => {
                return (
                    String::new(),
                    format!("wt-curator: --dias inválido: {v}\n"),
                    2,
                )
            }
        },
        None => DIAS_DEFEITO,
    };
    let repo_arg = cli::valor(args, "--repo");
    let all = values(args, "--all");
    if args.iter().any(|a| a == "--all") {
        if all.is_empty() || all.iter().any(|d| !Path::new(d).is_dir()) {
            return (
                String::new(),
                "wt-curator: --all needs an existing directory\n".into(),
                2,
            );
        }
        let hours = match cli::valor(args, "--idle-hours").map(|v| v.parse::<i64>()) {
            None => IDLE_HOURS,
            Some(Ok(h)) if h >= 0 => h,
            Some(_) => {
                return (
                    String::new(),
                    "wt-curator: --idle-hours inválido\n".into(),
                    2,
                )
            }
        };
        return sweep(&all, dias, hours, cli::tem(args, "--aplicar"));
    }
    if cli::tem(args, "--hook") {
        let (out, rc) = hook(Path::new(&repo_arg.unwrap_or_else(|| ".".into())), dias);
        return (out, String::new(), rc);
    }
    if cli::tem(args, "--refresh") {
        return (
            String::new(),
            String::new(),
            refresh(Path::new(&repo_arg.unwrap_or_else(|| ".".into())), dias),
        );
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let repo = match &repo_arg {
        Some(r) => PathBuf::from(r),
        None => match toplevel(&cwd) {
            Ok(r) => r,
            Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
        },
    };
    let atual = toplevel(&cwd).ok();
    match inventario(&repo, atual.as_deref(), dias) {
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        Ok(linhas) => {
            if cli::tem(args, "--json") {
                (format!("{}\n", json_linhas(&linhas)), String::new(), 0)
            } else {
                let mut saida = texto(&linhas);
                let alvo = linhas.iter().filter(|l| l.acao == "limpar").count();
                if cli::tem(args, "--aplicar") {
                    match aplicar(&repo, &linhas) {
                        Ok(v) => saida.extend(v),
                        Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
                    }
                } else if alvo > 0 {
                    saida.push(format!(
                        "dry-run: {alvo} a limpar; repetir com --aplicar para confirmar"
                    ));
                }
                (format!("{}\n", saida.join("\n")), String::new(), 0)
            }
        }
    }
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = executar(args);
    if !out.is_empty() {
        print!("{out}");
    }
    if !err.is_empty() {
        eprint!("{err}");
    }
    rc as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git_cmd(repo: &Path, args: &[&str]) -> String {
        let out = kf_test::git_command_in(repo)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn git_env(repo: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
        let mut c = kf_test::git_command();
        c.arg("-C").arg(repo).args(args);
        for (k, v) in env {
            c.env(k, v);
        }
        let out = c.output().expect("git");
        assert!(
            out.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn ensure(repo: &Path, slug: &str) -> PathBuf {
        let name = slug;
        let base = git_cmd(repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
        let wt = repo.parent().unwrap().join("code-wt").join(format!(
            "{}-{name}",
            repo.file_name().unwrap().to_string_lossy()
        ));
        fs::create_dir_all(wt.parent().unwrap()).unwrap();
        git_cmd(
            repo,
            &[
                "worktree",
                "add",
                "-b",
                &format!("agent/{name}"),
                &wt.to_string_lossy(),
                &base,
            ],
        );
        git_cmd(repo, &["config", &format!("sbwt.{name}.base"), &base]);
        git_cmd(repo, &["config", &format!("sbwt.{name}.slug"), slug]);
        wt
    }

    const SLUGS: [(&str, &str); 6] = [
        ("s-int", "Doing"),
        ("s-done", "Done"),
        ("s-suja", "Doing"),
        ("s-ahead", "Doing"),
        ("s-parada", "Doing"),
        ("s-orf", "Doing"),
    ];

    fn repo_tmp(dir: &Path) -> PathBuf {
        let r = dir.join("proj");
        fs::create_dir_all(&r).unwrap();
        git_cmd(&r, &["init", "-b", "main"]);
        git_cmd(&r, &["config", "user.email", "t@t"]);
        git_cmd(&r, &["config", "user.name", "t"]);
        fs::write(r.join("a.txt"), "a\n").unwrap();
        fs::write(
            r.join("kaizen.config.json"),
            "{\"spRoot\": \"knowledge/projects/projeto-teste\"}\n",
        )
        .unwrap();
        for (slug, pasta) in SLUGS {
            let d = r.join("knowledge/projects/projeto-teste/p/sp").join(pasta);
            fs::create_dir_all(&d).unwrap();
            fs::write(
                d.join(format!("{slug}-2026-10-27.md")),
                format!(
                    "---\nstatus: {pasta}\nslug: {slug}\nproject: p\npriority: P2\n---\n# SP\n"
                ),
            )
            .unwrap();
        }
        git_cmd(&r, &["add", "."]);
        git_cmd(&r, &["commit", "-m", "init"]);
        r
    }

    fn commit(wt: &Path, nome: &str, data: Option<&str>) {
        fs::write(wt.join(nome), "x\n").unwrap();
        git_cmd(wt, &["add", "."]);
        match data {
            Some(d) => git_env(
                wt,
                &["commit", "-m", "c"],
                &[("GIT_COMMITTER_DATE", d), ("GIT_AUTHOR_DATE", d)],
            ),
            None => git_cmd(wt, &["commit", "-m", "c"]),
        };
    }

    fn classe(linhas: &[Linha], nome: &str) -> Linha {
        linhas
            .iter()
            .find(|l| l.slug == nome)
            .cloned()
            .unwrap_or_else(|| panic!("slug {nome} ausente"))
    }

    fn estado(repo: &Path) -> (String, String) {
        (
            git_cmd(repo, &["worktree", "list"]),
            git_cmd(repo, &["branch", "--list", "agent/*"]),
        )
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn espiao_ativar() {
        ESPIONAGEM.with(|e| e.borrow_mut().clear());
    }

    fn espiao_chamadas() -> Vec<Vec<String>> {
        ESPIONAGEM.with(|e| e.borrow().clone())
    }

    fn spawner_ativar() {
        SPAWN_FALSO.with(|s| *s.borrow_mut() = Some(Vec::new()));
    }

    fn spawner_lancados() -> Vec<(PathBuf, i64)> {
        SPAWN_FALSO.with(|s| s.borrow().clone().unwrap_or_default())
    }

    fn limpar_espionagem() {
        ESPIONAGEM.with(|e| e.borrow_mut().clear());
        SPAWN_FALSO.with(|s| *s.borrow_mut() = None);
    }

    #[test]
    fn integrada() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        let l = classe(&inventario(&repo, None, 7).unwrap(), "s-int");
        assert_eq!(
            (l.classe.as_str(), l.acao.as_str()),
            ("integrada", "limpar")
        );
    }

    #[test]
    fn sp_done_viva() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-done");
        let l = classe(&inventario(&repo, None, 7).unwrap(), "s-done");
        assert_eq!(
            (l.classe.as_str(), l.acao.as_str()),
            ("sp-done-viva", "limpar")
        );
    }

    #[test]
    fn suja() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let wt = ensure(&repo, "s-suja");
        fs::write(wt.join("novo.txt"), "n\n").unwrap();
        let l = classe(&inventario(&repo, None, 7).unwrap(), "s-suja");
        assert_eq!((l.classe.as_str(), l.acao.as_str()), ("suja", "ficar"));
    }

    #[test]
    fn por_integrar() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let wt = ensure(&repo, "s-ahead");
        commit(&wt, "f.txt", None);
        let l = classe(&inventario(&repo, None, 7).unwrap(), "s-ahead");
        assert_eq!(
            (l.classe.as_str(), l.acao.as_str()),
            ("por-integrar", "ficar")
        );
    }

    #[test]
    fn parada() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let wt = ensure(&repo, "s-parada");
        commit(&wt, "f.txt", Some("2020-01-01T00:00:00"));
        let l = classe(&inventario(&repo, None, 7).unwrap(), "s-parada");
        assert_eq!((l.classe.as_str(), l.acao.as_str()), ("parada", "rever"));
        assert_eq!(
            classe(&inventario(&repo, None, 100000).unwrap(), "s-parada").classe,
            "por-integrar"
        );
    }

    #[test]
    fn orphan_branch_longer_than_the_slug_limit_is_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let name = "orphan-with-a-name-well-past-thirty-one-chars";
        git_cmd(&repo, &["branch", &format!("agent/{name}")]);
        let lines = inventario(&repo, None, 7).unwrap();
        let out = aplicar(&repo, &lines).unwrap();
        assert_eq!(out, vec![format!("{name}: agente '{name}' limpo")]);
        assert_eq!(git_cmd(&repo, &["branch", "--list", "agent/*"]).trim(), "");
    }

    #[test]
    fn ramo_orfao_fundido_e_nao_fundido() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        git_cmd(&repo, &["branch", "agent/orf-ok"]);
        git_cmd(&repo, &["branch", "agent/orf-ahead"]);
        let wt = ensure(&repo, "tmp");
        commit(&wt, "f.txt", None);
        git_cmd(
            &repo,
            &["worktree", "remove", "--force", &wt.to_string_lossy()],
        );
        git_cmd(&repo, &["branch", "-m", "agent/tmp", "agent/orf-ahead2"]);
        let linhas = inventario(&repo, None, 7).unwrap();
        let ok = classe(&linhas, "orf-ok");
        assert_eq!(
            (ok.classe.as_str(), ok.acao.as_str()),
            ("ramo-orfao", "limpar")
        );
        let nao = classe(&linhas, "orf-ahead2");
        assert_eq!(
            (nao.classe.as_str(), nao.acao.as_str()),
            ("ramo-orfao", "rever")
        );
    }

    #[test]
    fn ramo_orfao_fundido_mas_a_frente_do_upstream() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let remoto = dir.path().join("remoto.git");
        git_cmd(dir.path(), &["init", "--bare", &remoto.to_string_lossy()]);
        git_cmd(
            &repo,
            &["remote", "add", "origin", &remoto.to_string_lossy()],
        );
        git_cmd(&repo, &["branch", "agent/orf-up"]);
        git_cmd(&repo, &["push", "-q", "-u", "origin", "agent/orf-up"]);
        commit(&repo, "up.txt", None);
        git_cmd(&repo, &["branch", "-f", "agent/orf-up", "main"]);
        git_cmd(
            &repo,
            &[
                "branch",
                "--set-upstream-to",
                "origin/agent/orf-up",
                "agent/orf-up",
            ],
        );
        let l = classe(&inventario(&repo, None, 7).unwrap(), "orf-up");
        assert_eq!(
            (l.classe.as_str(), l.acao.as_str()),
            ("ramo-orfao", "rever")
        );
        assert!(l.motivo.contains("origin/agent/orf-up"));
    }

    #[test]
    fn resolve_slug_handles_truncated_and_prefixed() {
        let mut sps_root = HashMap::new();
        sps_root.insert(
            "proj-comandos-sp-so-central-2026-12-15".to_string(),
            "Done".to_string(),
        );
        let mut sbwt = HashMap::new();
        sbwt.insert(
            "sbwt.proj-comandos-sp-so-centr.slug".to_string(),
            "proj-comandos-sp-so-centr".to_string(),
        );
        assert_eq!(
            resolve_slug(&sbwt, &sps_root, "proj-comandos-sp-so-centr"),
            "proj-comandos-sp-so-central-2026-12-15"
        );
        assert_eq!(
            resolve_slug(&sbwt, &sps_root, "kaizen-flow-proj-comandos-sp-so-centr"),
            "proj-comandos-sp-so-central-2026-12-15"
        );
        assert_eq!(resolve_slug(&sbwt, &sps_root, "other-thing-here"), "");
    }

    #[test]
    fn sem_sp() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "sem-slug");
        git_cmd(&repo, &["config", "--unset", "sbwt.sem-slug.slug"]);
        let l = classe(&inventario(&repo, None, 7).unwrap(), "sem-slug");
        assert_eq!((l.classe.as_str(), l.acao.as_str()), ("sem-sp", "rever"));
        ensure(&repo, "slug-sem-ficheiro");
        assert_eq!(
            classe(&inventario(&repo, None, 7).unwrap(), "slug-sem-ficheiro").classe,
            "sem-sp"
        );
    }

    #[test]
    fn sessao_atual_nunca_limpa() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let wt = ensure(&repo, "s-int");
        let l = classe(&inventario(&repo, Some(&wt), 7).unwrap(), "s-int");
        assert_eq!(l.acao, "ficar");
    }

    #[test]
    fn dry_run_nao_altera() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        let antes = estado(&repo);
        let (out, err, rc) = executar(&args(&["--repo", &repo.to_string_lossy()]));
        assert_eq!((rc, err.as_str()), (0, ""));
        assert!(out.contains("s-int"));
        assert_eq!(estado(&repo), antes);
    }

    #[test]
    fn aplicar_so_remove_integradas() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        ensure(&repo, "s-done");
        let wt_suja = ensure(&repo, "s-suja");
        fs::write(wt_suja.join("novo.txt"), "n\n").unwrap();
        let wt_ahead = ensure(&repo, "s-ahead");
        commit(&wt_ahead, "f.txt", None);
        git_cmd(&repo, &["branch", "agent/orf-ok"]);
        let out = aplicar(&repo, &inventario(&repo, None, 7).unwrap()).unwrap();
        assert!(!out.is_empty());
        let (wts, ramos) = estado(&repo);
        assert!(!ramos.contains("agent/s-int"));
        assert!(!ramos.contains("agent/s-done"));
        assert!(!ramos.contains("agent/orf-ok"));
        assert!(ramos.contains("agent/s-suja"));
        assert!(ramos.contains("agent/s-ahead"));
        assert!(wt_suja.exists() && wt_suja.join("novo.txt").exists());
        assert!(wts.contains("s-suja") || wts.contains(&wt_suja.to_string_lossy().into_owned()));
    }

    #[test]
    fn aplicar_nunca_usa_force() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        espiao_ativar();
        aplicar(&repo, &inventario(&repo, None, 7).unwrap()).unwrap();
        limpar_espionagem();
        let chamadas = espiao_chamadas();
        assert!(!chamadas
            .iter()
            .any(|a| { a.iter().any(|x| x == "--force" || x == "-f" || x == "-D") }));
    }

    #[test]
    fn aplicar_aborta_se_checkout_principal_em_ramo_agent() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        git_cmd(&repo, &["checkout", "-b", "agent/intruso"]);
        let out = aplicar(&repo, &inventario(&repo, None, 7).unwrap()).unwrap();
        assert!(out.iter().any(|l| l.contains("SB-VERIFY")));
        assert!(git_cmd(&repo, &["branch", "--list", "agent/*"]).contains("agent/s-int"));
    }

    #[test]
    fn json_saida() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        let (out, err, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--json"]));
        assert_eq!((rc, err.as_str()), (0, ""));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let arr = v.as_array().unwrap();
        assert!(!arr.is_empty());
        let obj = arr[0].as_object().unwrap();
        for k in ["slug", "path", "branch", "classe", "acao", "motivo"] {
            assert!(obj.contains_key(k));
        }
    }

    #[test]
    fn hook_uma_linha_ou_nada() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        assert_eq!(
            executar(&args(&["--repo", &repo.to_string_lossy(), "--refresh"])).2,
            0
        );
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        assert_eq!((rc, out.as_str()), (0, ""));
        ensure(&repo, "s-int");
        git_cmd(&repo, &["branch", "agent/orf-ok"]);
        assert_eq!(
            executar(&args(&["--repo", &repo.to_string_lossy(), "--refresh"])).2,
            0
        );
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        assert_eq!(rc, 0);
        let linhas: Vec<&str> = out.trim().lines().collect();
        assert_eq!(linhas.len(), 1);
        assert!(linhas[0].starts_with("wt-curator: 2 a limpar"));
        assert!(linhas[0].contains("/wt-clean"));
    }

    #[test]
    fn hook_sem_cache_lanca_refresh_e_nao_bloqueia() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        spawner_ativar();
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        let lancados = spawner_lancados();
        limpar_espionagem();
        assert_eq!((rc, out.as_str()), (0, ""));
        assert!(!lancados.is_empty());
    }

    #[test]
    fn hook_silencia_excecoes() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("nao-existe");
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        assert_eq!((rc, out.as_str()), (0, ""));
    }

    fn sweep_args(root: &Path, hours: &str) -> Vec<String> {
        args(&[
            "--all",
            &root.to_string_lossy(),
            "--idle-hours",
            hours,
            "--aplicar",
        ])
    }

    #[test]
    fn sweep_removes_only_idle_merged_clean_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "no-sp");
        git_cmd(&repo, &["config", "--unset", "sbwt.no-sp.slug"]);
        let dirty = ensure(&repo, "dirty");
        fs::write(dirty.join("new.txt"), "n\n").unwrap();
        let ahead = ensure(&repo, "ahead");
        commit(&ahead, "f.txt", None);

        let (_, _, rc) = executar(&sweep_args(dir.path(), "1"));
        assert_eq!(rc, 0);
        assert!(git_cmd(&repo, &["branch", "--list", "agent/*"]).contains("agent/no-sp"));

        let (out, err, rc) = executar(&sweep_args(dir.path(), "0"));
        assert_eq!((rc, err.as_str()), (0, ""), "{out}");
        let branches = git_cmd(&repo, &["branch", "--list", "agent/*"]);
        assert!(!branches.contains("agent/no-sp"), "{out}");
        assert!(branches.contains("agent/dirty"));
        assert!(branches.contains("agent/ahead"));
    }

    #[test]
    fn sweep_keeps_a_worktree_with_a_process_inside() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        let busy = ensure(&repo, "busy");
        let mut child = Command::new("sleep")
            .arg("30")
            .current_dir(&busy)
            .spawn()
            .unwrap();
        let (_, _, rc) = executar(&sweep_args(dir.path(), "0"));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(rc, 0);
        assert!(busy.exists());
    }

    #[test]
    fn sweep_rejects_bad_arguments_without_touching_anything() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_tmp(dir.path());
        ensure(&repo, "s-int");
        let before = estado(&repo);
        let root = dir.path().to_string_lossy().into_owned();
        for bad in [
            vec!["--repo", &repo.to_string_lossy(), "--aplicar", "--all"],
            vec!["--all", "/no/such/dir", "--aplicar"],
            vec!["--all", &root, "--idle-hours", "-1", "--aplicar"],
            vec!["--all", &root, "--idle-hours", "x", "--aplicar"],
        ] {
            assert_eq!(executar(&args(&bad)).2, 2, "{bad:?}");
        }
        assert_eq!(estado(&repo), before);
    }
}
