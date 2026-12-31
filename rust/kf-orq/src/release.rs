//! `kf release plan|prepare|publish`: porte de `kf_release.py` (mesmo argv, stdout e rc).
//! Contrato: `docs/contratos-orquestracao.md`.

use crate::proc;
use regex::Regex;
use std::path::Path;
use std::time::Duration;

const GATES: [&str; 4] = [
    "cargo nextest run --manifest-path rust/Cargo.toml",
    "cargo clippy --manifest-path rust/Cargo.toml -- -D warnings",
    "kf privacy-audit .",
    "kf catalog --check",
];
const SEP: char = '\x1e';
const CAMPO: char = '\x1f';
const T_GIT: Duration = Duration::from_secs(300);
const T_GATE: Duration = Duration::from_secs(3600);

type Commits = Vec<(String, String)>;

enum Falha {
    Recusa(String),
    Erro(String),
}

impl From<String> for Falha {
    fn from(s: String) -> Self {
        Falha::Erro(s)
    }
}

fn tipo_re() -> &'static Regex {
    kf_core::rx!(r"^(\w+)(\([^)]*\))?(!)?:\s*(.+)$")
}

fn seccao(tipo: &str) -> Option<&'static str> {
    match tipo {
        "feat" => Some("Added"),
        "fix" => Some("Fixed"),
        "perf" | "refactor" => Some("Changed"),
        _ => None,
    }
}

pub(crate) fn calcular_bump(commits: &Commits) -> Option<&'static str> {
    let re = tipo_re();
    let mut nivel = None;
    for (assunto, corpo) in commits {
        let m = re.captures(assunto);
        let tipo = m
            .as_ref()
            .and_then(|c| c.get(1).map(|t| t.as_str()))
            .unwrap_or("");
        if m.as_ref().is_some_and(|c| c.get(3).is_some()) || corpo.contains("BREAKING CHANGE") {
            return Some("major");
        }
        if tipo == "feat" {
            nivel = Some("minor");
        } else if (tipo == "fix" || tipo == "perf") && nivel.is_none() {
            nivel = Some("patch");
        }
    }
    nivel
}

pub fn subir(versao: &str, nivel: &str) -> Result<String, String> {
    let p: Result<Vec<u64>, _> = versao.split('.').map(|x| x.trim().parse::<u64>()).collect();
    let p = p.map_err(|e| e.to_string())?;
    if p.len() != 3 {
        return Err("versão não tem 3 partes".into());
    }
    let (a, b, c) = (p[0], p[1], p[2]);
    Ok(match nivel {
        "major" => format!("{}.0.0", a + 1),
        "minor" => format!("{a}.{}.0", b + 1),
        _ => format!("{a}.{b}.{}", c + 1),
    })
}

fn entradas(commits: &Commits) -> String {
    let re = tipo_re();
    let mut por: Vec<(&str, Vec<String>)> = Vec::new();
    for (assunto, _) in commits {
        if let Some(m) = re.captures(assunto) {
            if let Some(s) = seccao(&m[1]) {
                let t = m[4].to_string();
                match por.iter_mut().find(|(k, _)| *k == s) {
                    Some((_, v)) => v.push(t),
                    None => por.push((s, vec![t])),
                }
            }
        }
    }
    por.iter()
        .map(|(s, itens)| {
            format!(
                "### {s}\n{}\n",
                itens.iter().map(|t| format!("- {t}\n")).collect::<String>()
            )
        })
        .collect()
}

fn recusa_cl<T>(m: &str) -> Result<T, Falha> {
    Err(Falha::Recusa(m.to_string()))
}

pub(crate) fn promote_changelog(
    texto: &str,
    versao: &str,
    data: &str,
    commits: &Commits,
) -> Result<String, String> {
    // `^## \[Unreleased\][ \t]*\n(.*?)(?=^## \[|\Z)` (re.S|re.M), sem lookahead.
    let mut pos = 0usize;
    let mut achado: Option<(usize, usize, usize)> = None; // início, início do corpo, fim do corpo
    for linha in texto.split_inclusive('\n') {
        let sem = linha.strip_suffix('\n');
        if let Some(l) = sem {
            if let Some(resto) = l.strip_prefix("## [Unreleased]") {
                if resto.chars().all(|c| c == ' ' || c == '\t') {
                    let ini_corpo = pos + linha.len();
                    let mut fim = texto.len();
                    let mut q = ini_corpo;
                    for l2 in texto[ini_corpo..].split_inclusive('\n') {
                        if l2.starts_with("## [") {
                            fim = q;
                            break;
                        }
                        q += l2.len();
                    }
                    achado = Some((pos, ini_corpo, fim));
                    break;
                }
            }
        }
        pos += linha.len();
    }
    let (ini, ic, fim) = achado.ok_or("CHANGELOG sem secção `## [Unreleased]`")?;
    let mut corpo = texto[ic..fim].trim_matches('\n').to_string();
    if corpo.trim().is_empty() {
        corpo = entradas(commits).trim_matches('\n').to_string();
    }
    if corpo.trim().is_empty() {
        return Err("CHANGELOG sem entradas e commits sem feat/fix".into());
    }
    let novo = format!("## [Unreleased]\n\n## [{versao}] - {data}\n\n{corpo}\n\n");
    Ok(format!("{}{}{}", &texto[..ini], novo, &texto[fim..]))
}

fn run(argv: &[&str], cwd: Option<&str>, t: Duration) -> Result<proc::Saida, Falha> {
    Ok(proc::run(argv, cwd, t)?)
}

fn git_with_timeout(repo: &str, args: &[&str], check: bool) -> Result<proc::Saida, Falha> {
    let mut a = vec!["git", "-C", repo];
    a.extend_from_slice(args);
    let p = run(&a, None, T_GIT)?;
    if check && p.rc != 0 {
        return Err(Falha::Erro(format!(
            "git {}: {}",
            args.join(" "),
            p.stderr.trim()
        )));
    }
    Ok(p)
}

fn cargo_manifest(repo: &str) -> Option<&'static str> {
    if Path::new(repo).join("package.json").is_file() {
        return None;
    }
    ["rust/Cargo.toml", "Cargo.toml"]
        .into_iter()
        .find(|m| Path::new(repo).join(m).is_file())
}

fn cargo_version(manifest: &str) -> Option<String> {
    let mut in_section = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line == "[workspace.package]" || line == "[package]";
        } else if in_section {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "version" {
                    return Some(value.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    None
}

fn versao_atual(repo: &str) -> Result<String, Falha> {
    let manifest = cargo_manifest(repo);
    let t = std::fs::read_to_string(Path::new(repo).join(manifest.unwrap_or("package.json")))
        .map_err(|e| e.to_string())?;
    if let Some(m) = manifest {
        return cargo_version(&t).ok_or_else(|| Falha::Erro(format!("no version in {m}")));
    }
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
    v.get("version")
        .and_then(|x| x.as_str())
        .map(String::from)
        .ok_or_else(|| Falha::Erro("'version'".into()))
}

fn replace_in_file(path: &Path, old: &str, new: &str) -> Result<bool, Falha> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if !text.contains(old) {
        return Ok(false);
    }
    std::fs::write(path, text.replace(old, new)).map_err(|e| e.to_string())?;
    Ok(true)
}

fn bump_version(repo: &str, old: &str, new: &str) -> Result<Vec<String>, Falha> {
    let root = Path::new(repo);
    let from = format!("version = \"{old}\"");
    let to = format!("version = \"{new}\"");
    let Some(manifest) = cargo_manifest(repo) else {
        let pkg = root.join("package.json");
        let text = std::fs::read_to_string(&pkg).map_err(|e| e.to_string())?;
        let bumped = text.replacen(
            &format!("\"version\": \"{old}\""),
            &format!("\"version\": \"{new}\""),
            1,
        );
        std::fs::write(&pkg, bumped).map_err(|e| e.to_string())?;
        return Ok(vec!["package.json".into()]);
    };
    replace_in_file(&root.join(manifest), &from, &to)?;
    let mut changed = vec![manifest.to_string()];
    let listed = git_with_timeout(repo, &["ls-files", "--", "*/Cargo.toml"], true)?.stdout;
    for member in listed.lines().filter(|m| *m != manifest) {
        let path_dep_from = format!("{from}, path");
        if replace_in_file(&root.join(member), &path_dep_from, &format!("{to}, path"))? {
            changed.push(member.to_string());
        }
    }
    let lock = manifest.replace("Cargo.toml", "Cargo.lock");
    if root.join(&lock).is_file() {
        let update = [
            "cargo",
            "update",
            "--workspace",
            "--offline",
            "--manifest-path",
            manifest,
        ];
        let p = run(&update, Some(repo), T_GATE)?;
        if p.rc != 0 {
            return Err(Falha::Erro(format!("cargo update: {}", p.stderr.trim())));
        }
        changed.push(lock);
    }
    Ok(changed)
}

fn ultima_tag(repo: &str) -> Result<String, Falha> {
    let p = git_with_timeout(
        repo,
        &["describe", "--tags", "--abbrev=0", "--match", "v*"],
        false,
    )?;
    Ok(if p.rc == 0 {
        p.stdout.trim().to_string()
    } else {
        String::new()
    })
}

fn commits_desde(repo: &str, tag: &str) -> Result<Commits, Falha> {
    let intervalo = if tag.is_empty() {
        "HEAD".to_string()
    } else {
        format!("{tag}..HEAD")
    };
    let fmt = format!("--format=%s{CAMPO}%b{SEP}");
    let saida = git_with_timeout(repo, &["log", &intervalo, &fmt], true)?.stdout;
    Ok(saida
        .split(SEP)
        .filter(|b| !b.trim().is_empty())
        .filter_map(|b| {
            let (a, c) = b.split_once(CAMPO)?;
            Some((
                a.trim_matches('\n').to_string(),
                c.trim_matches('\n').to_string(),
            ))
        })
        .collect())
}

fn planear(repo: &str) -> Result<Option<(String, String, Commits)>, Falha> {
    let commits = commits_desde(repo, &ultima_tag(repo)?)?;
    let Some(nivel) = calcular_bump(&commits) else {
        return Ok(None);
    };
    let atual = versao_atual(repo)?;
    let nova = subir(&atual, nivel)?;
    Ok(Some((atual, nova, commits)))
}

fn hoje() -> String {
    let dias = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86400)
        .unwrap_or(0) as i64;
    let z = dias + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// `shlex.split(posix=True)`.
fn shlex(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut tem) = (Vec::new(), String::new(), false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\'' => {
                tem = true;
                for q in it.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    cur.push(q);
                }
            }
            '"' => {
                tem = true;
                while let Some(q) = it.next() {
                    match q {
                        '"' => break,
                        '\\' if matches!(
                            it.peek(),
                            Some('"') | Some('\\') | Some('$') | Some('`')
                        ) =>
                        {
                            cur.extend(it.next())
                        }
                        _ => cur.push(q),
                    }
                }
            }
            '\\' => {
                tem = true;
                if let Some(q) = it.next() {
                    cur.push(q);
                }
            }
            c if c.is_whitespace() => {
                if tem || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    tem = false;
                }
            }
            c => cur.push(c),
        }
    }
    if tem || !cur.is_empty() {
        out.push(cur);
    }
    out
}

struct Args {
    sub: String,
    repo: String,
    base: String,
    data: Option<String>,
    gate: Vec<String>,
    confirmo: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        sub: String::new(),
        repo: ".".into(),
        base: "main".into(),
        data: None,
        gate: vec![],
        confirmo: false,
    };
    let mut i = 0;
    while i < args.len() {
        let x = args[i].as_str();
        let (k, inline) = match x.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (x, None),
        };
        let val = |i: &mut usize| -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or(format!("argument {k}: expected one argument"))
        };
        match k {
            "--repo" => a.repo = val(&mut i)?,
            "--base" => a.base = val(&mut i)?,
            "--data" => a.data = Some(val(&mut i)?),
            "--gate" => a.gate.push(val(&mut i)?),
            "--confirmo" => a.confirmo = true,
            "plan" | "prepare" | "publish" if a.sub.is_empty() => a.sub = k.to_string(),
            _ if k.starts_with("--") => return Err(format!("unrecognized arguments: {x}")),
            _ if a.sub.is_empty() => {
                return Err(format!(
                "argument sub: invalid choice: '{x}' (choose from 'plan', 'prepare', 'publish')"
            ))
            }
            _ => return Err(format!("unrecognized arguments: {x}")),
        }
        i += 1;
    }
    if a.sub.is_empty() {
        return Err("the following arguments are required: sub".into());
    }
    Ok(a)
}

fn cmd_plan(a: &Args, out: &mut String) -> Result<i32, Falha> {
    let Some((atual, nova, commits)) = planear(&a.repo)? else {
        out.push_str("nada a lançar: sem feat/fix/breaking desde a última tag\n");
        return Ok(2);
    };
    let data = a.data.clone().unwrap_or_else(hoje);
    let texto = std::fs::read_to_string(Path::new(&a.repo).join("CHANGELOG.md"))
        .map_err(|e| e.to_string())?;
    let cl = match promote_changelog(&texto, &nova, &data, &commits) {
        Ok(c) => c,
        Err(e) => {
            out.push_str(&format!("recusado: {e}\n"));
            return Ok(4);
        }
    };
    let tag = ultima_tag(&a.repo)?;
    out.push_str(&format!(
        "versão: {atual} -> {nova} ({} commits desde {})\n",
        commits.len(),
        if tag.is_empty() { "o início" } else { &tag }
    ));
    let marca = format!("## [{nova}]");
    let corte = &cl[cl.find(&marca).unwrap_or(0)..];
    let corte = corte.split("\n## [").next().unwrap_or("");
    out.push_str(&format!("{}\n", corte.trim_end()));
    Ok(0)
}

fn correr_gates(repo: &str, gates: &[String]) -> Result<(bool, String), Falha> {
    let (mut ok, mut linhas) = (true, Vec::new());
    for g in gates {
        let partes = shlex(g);
        let refs: Vec<&str> = partes.iter().map(String::as_str).collect();
        let p = run(&refs, Some(repo), T_GATE)?;
        ok &= p.rc == 0;
        linhas.push(format!("- `{g}` -> rc {}", p.rc));
    }
    Ok((ok, linhas.join("\n")))
}

fn cmd_prepare(a: &Args, out: &mut String) -> Result<i32, Falha> {
    let repo = a.repo.as_str();
    if !git_with_timeout(repo, &["status", "--porcelain"], true)?
        .stdout
        .trim()
        .is_empty()
    {
        out.push_str("recusado: árvore de trabalho suja\n");
        return Ok(4);
    }
    let Some((atual, nova, commits)) = planear(repo)? else {
        out.push_str("nada a lançar: sem feat/fix/breaking desde a última tag\n");
        return Ok(2);
    };
    let ramo = format!("agent/release-{}", nova.replace('.', "-"));
    let data = a.data.clone().unwrap_or_else(hoje);
    let cl_path = Path::new(repo).join("CHANGELOG.md");
    let texto = std::fs::read_to_string(&cl_path).map_err(|e| e.to_string())?;
    let cl = match promote_changelog(&texto, &nova, &data, &commits) {
        Ok(c) => c,
        Err(e) => {
            out.push_str(&format!("recusado: {e}\n"));
            return Ok(4);
        }
    };
    git_with_timeout(repo, &["switch", "-c", &ramo], true)?;
    let changed = bump_version(repo, &atual, &nova)?;
    std::fs::write(&cl_path, cl).map_err(|e| e.to_string())?;
    let gates: Vec<String> = if a.gate.is_empty() {
        GATES.iter().map(|s| s.to_string()).collect()
    } else {
        a.gate.clone()
    };
    let (ok, prova) = correr_gates(repo, &gates)?;
    if !ok {
        out.push_str(&format!(
            "gates vermelhos, sem PR (ramo {ramo} com as edições por commitar):\n{prova}\n"
        ));
        return Ok(1);
    }
    let mut add = vec!["add", "CHANGELOG.md"];
    add.extend(changed.iter().map(String::as_str));
    git_with_timeout(repo, &add, true)?;
    git_with_timeout(
        repo,
        &["commit", "-q", "-m", &format!("chore: release v{nova}")],
        true,
    )?;
    git_with_timeout(repo, &["push", "-q", "-u", "origin", &ramo], true)?;
    let tag = ultima_tag(repo)?;
    let desde = if tag.is_empty() { "o início" } else { &tag };
    let corpo = format!(
        "## Release v{nova}\n\nBump {atual} -> {nova} e CHANGELOG pelos commits convencionais desde {desde}.\n\n## Prova (gates)\n\n{prova}\n\n## Depois do merge\n\nTag e publish são decisão humana: `kf release publish --confirmo`.\n"
    );
    let titulo = format!("chore: release v{nova}");
    let r = run(
        &[
            "gh", "pr", "create", "--base", &a.base, "--head", &ramo, "--title", &titulo, "--body",
            &corpo,
        ],
        Some(repo),
        T_GIT,
    )?;
    if r.rc != 0 {
        out.push_str(&format!("gh pr create falhou: {}\n", r.stderr.trim()));
        return Ok(5);
    }
    out.push_str(&format!(
        "PR aberto ({}); merge só com CI verde (`kf pr-fechar`), sem tag\n",
        r.stdout.trim()
    ));
    Ok(0)
}

fn verify_publish(repo: &str, base: &str) -> Result<String, Falha> {
    if !git_with_timeout(repo, &["status", "--porcelain"], true)?
        .stdout
        .trim()
        .is_empty()
    {
        return recusa_cl("árvore de trabalho suja");
    }
    if git_with_timeout(repo, &["rev-parse", "--abbrev-ref", "HEAD"], true)?
        .stdout
        .trim()
        != base
    {
        return recusa_cl(&format!("tag só a partir de `{base}`"));
    }
    git_with_timeout(repo, &["fetch", "-q", "origin", base], true)?;
    let origem = format!("origin/{base}");
    if git_with_timeout(repo, &["rev-parse", "HEAD"], true)?.stdout
        != git_with_timeout(repo, &["rev-parse", &origem], true)?.stdout
    {
        return recusa_cl(&format!("`{base}` local difere de origin/{base}"));
    }
    let tag = format!("v{}", versao_atual(repo)?);
    let ref_ = format!("refs/tags/{tag}");
    if !git_with_timeout(repo, &["tag", "--list", &tag], true)?
        .stdout
        .trim()
        .is_empty()
        || !git_with_timeout(repo, &["ls-remote", "--tags", "origin", &ref_], true)?
            .stdout
            .trim()
            .is_empty()
    {
        return recusa_cl(&format!("a tag {tag} já existe (nunca se reescreve)"));
    }
    let cl =
        std::fs::read_to_string(Path::new(repo).join("CHANGELOG.md")).map_err(|e| e.to_string())?;
    if !cl.contains(&format!("## [{}]", &tag[1..])) {
        return recusa_cl(&format!("CHANGELOG sem secção [{}]", &tag[1..]));
    }
    Ok(tag)
}

fn cmd_publish(a: &Args, out: &mut String) -> Result<i32, Falha> {
    if !a.confirmo {
        out.push_str("recusado: tag e publish pedem confirmação humana explícita (`--confirmo`)\n");
        return Ok(3);
    }
    let tag = match verify_publish(&a.repo, &a.base) {
        Ok(t) => t,
        Err(Falha::Recusa(e)) => {
            out.push_str(&format!("recusado: {e}\n"));
            return Ok(4);
        }
        Err(e) => return Err(e),
    };
    git_with_timeout(&a.repo, &["tag", "-a", &tag, "-m", &tag], true)?;
    git_with_timeout(
        &a.repo,
        &["push", "origin", &format!("refs/tags/{tag}")],
        true,
    )?;
    let workflow = match cargo_manifest(&a.repo) {
        Some(_) => "`release.yml`",
        None => "`publish.yml` (provenance)",
    };
    out.push_str(&format!(
        "tag {tag} empurrada; o publish segue pelo workflow {workflow}\n"
    ));
    Ok(0)
}

/// `kf release <plan|prepare|publish> ...` → (stdout, stderr, rc).
pub fn run_cli(args: &[String]) -> (String, String, i32) {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => return (String::new(), format!("error: {e}\n"), 2),
    };
    let mut out = String::new();
    let r = match a.sub.as_str() {
        "plan" => cmd_plan(&a, &mut out),
        "prepare" => cmd_prepare(&a, &mut out),
        _ => cmd_publish(&a, &mut out),
    };
    match r {
        Ok(rc) => (out, String::new(), rc),
        Err(Falha::Erro(e)) | Err(Falha::Recusa(e)) => {
            out.push_str(&format!("falhou: {e}\n"));
            (out, String::new(), 5)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn bump() {
        assert_eq!(calcular_bump(&vec![c("fix: x", "")]), Some("patch"));
        assert_eq!(
            calcular_bump(&vec![c("fix: x", ""), c("feat(a): y", "")]),
            Some("minor")
        );
        assert_eq!(calcular_bump(&vec![c("feat!: y", "")]), Some("major"));
        assert_eq!(
            calcular_bump(&vec![c("docs: y", "BREAKING CHANGE: z")]),
            Some("major")
        );
        assert_eq!(calcular_bump(&vec![c("docs: y", "")]), None);
    }

    #[test]
    fn semver() {
        assert_eq!(subir("1.2.3", "minor").unwrap(), "1.3.0");
        assert_eq!(subir("1.2.3", "patch").unwrap(), "1.2.4");
        assert_eq!(subir("1.2.3", "major").unwrap(), "2.0.0");
    }

    #[test]
    fn changelog() {
        let t = "# C\n\n## [Unreleased]\n\n### Added\n- a\n\n## [1.0.0] - x\n\n- velho\n";
        let r = promote_changelog(t, "1.1.0", "2026-01-01", &vec![]).unwrap();
        assert_eq!(r, "# C\n\n## [Unreleased]\n\n## [1.1.0] - 2026-01-01\n\n### Added\n- a\n\n## [1.0.0] - x\n\n- velho\n");
        let vazio = "## [Unreleased]\n\n## [1.0.0] - x\n";
        let r = promote_changelog(vazio, "1.0.1", "d", &vec![c("fix: b", "")]).unwrap();
        assert!(r.contains("## [1.0.1] - d\n\n### Fixed\n- b\n\n"));
        assert!(promote_changelog("x\n", "1", "d", &vec![]).is_err());
    }

    #[test]
    fn data_civil() {
        assert_eq!(hoje().len(), 10);
    }

    #[test]
    fn shlex_basico() {
        assert_eq!(shlex("npm test"), vec!["npm", "test"]);
        assert_eq!(shlex("a 'b c' \"d\\\"e\""), vec!["a", "b c", "d\"e"]);
    }
}
