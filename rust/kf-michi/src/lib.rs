//! `kf michi-checkpoint`: checkpoint e rollback seguro do michi (save | restore | list).
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

type Res<T> = Result<T, String>;

fn slug_ok(s: &str) -> bool {
    let mut cs = s.chars();
    match cs.next() {
        Some(c) if c.is_ascii_alphanumeric() => {
            cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        }
        _ => false,
    }
}

fn git(repo: &str, args: &[&str]) -> Res<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .output()
        .map_err(|e| format!("git {} falhou: {e}", args[0]))?;
    if !out.status.success() {
        return Err(format!(
            "git {} falhou: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

fn head(repo: &str) -> Res<String> {
    Ok(String::from_utf8_lossy(&git(repo, &["rev-parse", "HEAD"])?)
        .trim()
        .to_string())
}

fn dirty(repo: &str) -> Res<BTreeSet<String>> {
    let raw = git(repo, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let parts: Vec<&str> = text.split('\0').collect();
    let mut paths = BTreeSet::new();
    let mut i = 0;
    while i < parts.len() {
        let entry: Vec<char> = parts[i].chars().collect();
        i += 1;
        if entry.len() < 4 {
            continue;
        }
        paths.insert(entry[3..].iter().collect::<String>());
        if matches!(entry[0], 'R' | 'C') || matches!(entry[1], 'R' | 'C') {
            if i < parts.len() && !parts[i].is_empty() {
                paths.insert(parts[i].to_string());
            }
            i += 1;
        }
    }
    Ok(paths)
}

fn sha(path: &Path) -> Option<String> {
    let b = fs::read(path).ok()?;
    Some(
        Sha256::digest(&b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect(),
    )
}

fn slug_dir(store: &str, slug: &str) -> Res<PathBuf> {
    if !slug_ok(slug) {
        return Err(format!("slug inválido '{slug}'"));
    }
    Ok(Path::new(store).join(slug))
}

/// Equivalente a `Path.resolve()` não estrito: normaliza `.`/`..` e resolve links da parte existente.
fn resolve(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut norm = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::ParentDir => {
                norm.pop();
            }
            Component::CurDir => {}
            o => norm.push(o.as_os_str()),
        }
    }
    let mut existente = norm.clone();
    let mut resto = Vec::new();
    while !existente.exists() {
        match existente.file_name() {
            Some(n) => resto.push(n.to_os_string()),
            None => break,
        }
        existente.pop();
    }
    let mut out = fs::canonicalize(&existente).unwrap_or(existente);
    for n in resto.iter().rev() {
        out.push(n);
    }
    out
}

fn inside(repo: &str, rel: &str) -> Res<PathBuf> {
    let target = resolve(&Path::new(repo).join(rel));
    let base = resolve(Path::new(repo));
    if target == base || !target.starts_with(&base) {
        return Err(format!("caminho fora do repo: {rel}"));
    }
    Ok(target)
}

fn list_checkpoints(store: &str, slug: &str) -> Res<Vec<Value>> {
    let base = slug_dir(store, slug)?;
    let mut itens: Vec<(i64, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(&base) {
        for e in rd.flatten() {
            let nome = e.file_name().to_string_lossy().into_owned();
            if nome.starts_with("checkpoint-") && nome.ends_with(".json") {
                let stem = &nome[..nome.len() - 5];
                let n = stem
                    .rsplit('-')
                    .next()
                    .and_then(|x| x.parse::<i64>().ok())
                    .ok_or_else(|| format!("nome inválido: {nome}"))?;
                itens.push((n, e.path()));
            }
        }
    }
    itens.sort();
    itens
        .into_iter()
        .map(|(_, p)| {
            let t = fs::read_to_string(&p).map_err(|e| e.to_string())?;
            serde_json::from_str(&t).map_err(|e| e.to_string())
        })
        .collect()
}

fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e && (c as u32) != 0x7f => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    o.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `json.dumps(manifest, indent=1)` (ensure_ascii) com a ordem de inserção do Python.
fn manifest_json(
    n: usize,
    slug: &str,
    head: &str,
    files: &[(String, Option<String>, Option<String>)],
) -> String {
    let mut o = format!(
        "{{\n \"n\": {n},\n \"slug\": {},\n \"head\": {},\n \"files\": ",
        jstr(slug),
        jstr(head)
    );
    if files.is_empty() {
        o.push_str("{}");
    } else {
        o.push_str("{\n");
        for (i, (rel, sha, blob)) in files.iter().enumerate() {
            o.push_str(&format!(
                "  {}: {{\n   \"sha\": {}",
                jstr(rel),
                sha.as_deref().map_or("null".to_string(), jstr)
            ));
            if let Some(b) = blob {
                o.push_str(&format!(",\n   \"blob\": {}", jstr(b)));
            }
            o.push_str("\n  }");
            o.push_str(if i + 1 < files.len() { ",\n" } else { "\n" });
        }
        o.push_str(" }");
    }
    o.push_str("\n}");
    o
}

fn save(repo: &str, store: &str, slug: &str) -> Res<usize> {
    let base = slug_dir(store, slug)?;
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let n = list_checkpoints(store, slug)?.len() + 1;
    let blobs = base.join(format!("blobs-{n}"));
    let mut files = Vec::new();
    for (i, rel) in dirty(repo)?.iter().enumerate() {
        let src = Path::new(repo).join(rel);
        let h = sha(&src);
        let mut blob = None;
        if h.is_some() {
            fs::create_dir_all(&blobs).map_err(|e| e.to_string())?;
            fs::write(
                blobs.join(i.to_string()),
                fs::read(&src).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            blob = Some(format!("blobs-{n}/{i}"));
        }
        files.push((rel.clone(), h, blob));
    }
    fs::write(
        base.join(format!("checkpoint-{slug}-{n}.patch")),
        git(repo, &["diff", "HEAD"])?,
    )
    .map_err(|e| e.to_string())?;
    let m = manifest_json(n, slug, &head(repo)?, &files);
    fs::write(base.join(format!("checkpoint-{slug}-{n}.json")), m).map_err(|e| e.to_string())?;
    Ok(n)
}

fn restore_one(
    repo: &str,
    base: &Path,
    rel: &str,
    saved: Option<&Value>,
    apply: bool,
) -> Res<bool> {
    let target = inside(repo, rel)?;
    if let Some(s) = saved {
        if let Some(h) = s["sha"].as_str() {
            if sha(&target).as_deref() == Some(h) {
                return Ok(false);
            }
            if apply {
                if let Some(p) = target.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let blob = base.join(s["blob"].as_str().unwrap_or(""));
                fs::write(&target, fs::read(blob).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            }
            return Ok(true);
        }
    }
    let in_head = !String::from_utf8_lossy(&git(repo, &["ls-tree", "HEAD", "--", rel])?)
        .trim()
        .is_empty();
    if saved.is_none() && in_head {
        if apply {
            git(
                repo,
                &[
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--",
                    rel,
                ],
            )?;
        }
        return Ok(true);
    }
    if !target.exists() {
        return Ok(false);
    }
    if apply {
        fs::remove_file(&target).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

fn restore(
    repo: &str,
    store: &str,
    slug: &str,
    n: Option<i64>,
    only: &[String],
    apply: bool,
) -> Res<Vec<String>> {
    let cps = list_checkpoints(store, slug)?;
    if cps.is_empty() {
        return Err(format!("sem checkpoints para '{slug}'"));
    }
    let cp = match n {
        Some(k) if k != 0 => cps
            .iter()
            .find(|c| c["n"].as_i64() == Some(k))
            .ok_or_else(|| format!("checkpoint {k} não existe para '{slug}'"))?,
        _ => cps
            .last()
            .ok_or_else(|| format!("sem checkpoints para '{slug}'"))?,
    };
    if head(repo)? != cp["head"].as_str().unwrap_or("") {
        return Err("o HEAD mudou desde o checkpoint; rollback manual".to_string());
    }
    let base = slug_dir(store, slug)?;
    let empty = serde_json::Map::new();
    let files = cp["files"].as_object().unwrap_or(&empty);
    let mut cand: BTreeSet<String> = dirty(repo)?;
    cand.extend(files.keys().cloned());
    if !only.is_empty() {
        let wanted: BTreeSet<String> = only.iter().map(|p| p.replace('\\', "/")).collect();
        for rel in &wanted {
            inside(repo, rel)?;
        }
        cand = cand.intersection(&wanted).cloned().collect();
    }
    let mut feitos = Vec::new();
    for rel in cand {
        if restore_one(repo, &base, &rel, files.get(&rel), apply)? {
            feitos.push(rel);
        }
    }
    Ok(feitos)
}

struct Args {
    cmd: String,
    slug: String,
    repo: String,
    dir: String,
    n: Option<i64>,
    only: Vec<String>,
    apply: bool,
}

fn flag(a: &str) -> bool {
    a.starts_with('-') && a.len() > 1 && a.trim_start_matches('-').parse::<f64>().is_err()
        || a == "--"
}

const OPCOES: [&str; 6] = ["--slug", "--repo", "--dir", "--n", "--only", "--apply"];

fn parse(args: &[String], dir_defeito: &str) -> Result<Args, String> {
    let (mut cmd, mut slug, mut repo, mut dir, mut n, mut only, mut apply) = (
        None,
        None,
        ".".to_string(),
        dir_defeito.to_string(),
        None,
        Vec::new(),
        false,
    );
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if !flag(a) || a == "--" {
            if cmd.is_none() && a != "--" {
                cmd = Some(a.clone());
                continue;
            }
            return Err(format!("unrecognized arguments: {a}"));
        }
        if !a.starts_with("--") {
            return Err(format!("unrecognized arguments: {a}"));
        }
        let (nome, valor) = match a.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (a.clone(), None),
        };
        let nome = if OPCOES.contains(&nome.as_str()) {
            nome
        } else {
            let c: Vec<&&str> = OPCOES
                .iter()
                .filter(|o| o.starts_with(nome.as_str()))
                .collect();
            if c.len() == 1 {
                c[0].to_string()
            } else {
                return Err(format!("unrecognized arguments: {a}"));
            }
        };
        if nome == "--apply" {
            if valor.is_some() {
                return Err("ignored explicit argument".to_string());
            }
            apply = true;
            continue;
        }
        if nome == "--only" {
            if let Some(v) = valor {
                only.push(v);
            }
            while i < args.len() && !flag(&args[i]) {
                only.push(args[i].clone());
                i += 1;
            }
            continue;
        }
        let v = match valor {
            Some(v) => v,
            None if i < args.len() && !flag(&args[i]) => {
                i += 1;
                args[i - 1].clone()
            }
            None => return Err(format!("expected one argument: {nome}")),
        };
        match nome.as_str() {
            "--slug" => slug = Some(v),
            "--repo" => repo = v,
            "--dir" => dir = v,
            _ => {
                n = Some(
                    v.trim()
                        .parse::<i64>()
                        .map_err(|_| format!("invalid int value: '{v}'"))?,
                )
            }
        }
    }
    let cmd = cmd.ok_or("the following arguments are required: cmd")?;
    if !["save", "restore", "list"].contains(&cmd.as_str()) {
        return Err(format!("invalid choice: '{cmd}'"));
    }
    Ok(Args {
        cmd,
        slug: slug.ok_or("the following arguments are required: --slug")?,
        repo,
        dir,
        n,
        only,
        apply,
    })
}

/// (stdout, stderr, rc).
pub fn run(args: &[String]) -> (String, String, i32) {
    let dir_defeito = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(|h| format!("{h}/.claude/michi-checkpoints"))
        .unwrap_or_default();
    let a = match parse(args, &dir_defeito) {
        Ok(a) => a,
        Err(e) => {
            return (
                String::new(),
                format!("kf michi-checkpoint: error: {e}\n"),
                2,
            )
        }
    };
    let r: Res<String> = (|| match a.cmd.as_str() {
        "save" => {
            let n = save(&a.repo, &a.dir, &a.slug)?;
            Ok(format!(
                "checkpoint {n} guardado em {}\n",
                slug_dir(&a.dir, &a.slug)?.display()
            ))
        }
        "list" => {
            let mut o = String::new();
            for c in list_checkpoints(&a.dir, &a.slug)? {
                let h: String = c["head"].as_str().unwrap_or("").chars().take(9).collect();
                o.push_str(&format!(
                    "{}  HEAD {}  {} ficheiros sujos\n",
                    c["n"],
                    h,
                    c["files"].as_object().map_or(0, |m| m.len())
                ));
            }
            Ok(o)
        }
        _ => {
            let feitos = restore(&a.repo, &a.dir, &a.slug, a.n, &a.only, a.apply)?;
            let verb = if a.apply {
                "revertidos"
            } else {
                "a reverter (use --apply)"
            };
            let mut o = format!("{} {}", feitos.len(), verb);
            for p in &feitos {
                o.push_str(&format!("\n- {p}"));
            }
            o.push('\n');
            Ok(o)
        }
    })();
    match r {
        Ok(o) => (o, String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}
