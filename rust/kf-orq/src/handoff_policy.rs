use kf_sp::pytext::repr_laxo;
use kf_sp::sp_state::progress_field;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub const MAX_CHARS: usize = 2000;
pub const MAX_READ: usize = 5;
pub const MAX_STALLED: u64 = 2;
pub const STATE_DIR: &str = ".progress";
pub const RESUME_RULE: &str = "Executa logo o Próximo passo: lê só os ficheiros em Ler, sem explorar o repo; lê mais só quando o passo o exigir.";
const OWN_FILES: &str = ":(exclude,glob)**/handoffs/**";
const SAME_SESSION_SECS: i64 = 300;
const FORMAT_HINT: &str = "Objetivo, Próximo passo, Ler, Factos, Reversões (opcional), Em aberto";
pub const TEMPLATE: &str = "\
Objetivo: <resultado pretendido, 1 linha>
Próximo passo: <comando ou ficheiro:linha exato>
Ler: <ficheiro:10-40, outro/ficheiro>
Factos:
- <o que descobriste e a sessão seguinte não deve reler>
Reversões: <opcional: abordagem abandonada -> escolha atual, razão; não repetir>
Em aberto: <decisões ou gates por correr>
";

type Res<T> = Result<T, String>;

fn content(body: &str) -> Vec<&str> {
    body.lines()
        .take_while(|l| !l.starts_with("## Verify"))
        .filter(|l| !l.trim().is_empty())
        .collect()
}

pub fn field(body: &str, label: &str) -> Option<String> {
    let lines: Vec<String> = content(body).into_iter().map(str::to_string).collect();
    progress_field(&lines, label)
}

pub fn next_step(body: &str) -> Option<String> {
    field(body, "Próximo passo").or_else(|| field(body, "Próximo comando"))
}

fn is_none_word(value: &str) -> bool {
    let first = value
        .trim()
        .trim_matches(['*', '`', '.', ' '])
        .to_lowercase();
    ["nenhum", "nenhuma", "nada", "none", "n/a", "-"]
        .iter()
        .any(|w| {
            first == *w
                || first
                    .strip_prefix(w)
                    .is_some_and(|rest| rest.starts_with([';', '.', ',', ':']))
        })
}

const NOTHING_TO_HAND_OFF: &str =
    "Próximo passo vazio: sem trabalho por retomar não se escreve handoff; termina o turno";

pub fn nothing_left(body: &str) -> bool {
    next_step(body).is_some_and(|n| is_none_word(&n))
}

pub fn report(problems: Vec<String>) -> Res<()> {
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

pub fn problems(body: &str) -> Vec<String> {
    if nothing_left(body) {
        return vec![NOTHING_TO_HAND_OFF.into()];
    }
    let mut out = Vec::new();
    let lines = content(body);
    let section = kf_core::rx!(
        r"(?i)^#{1,6}\s*(?:\d+\.\s*)?(role|context|objective|success criteria|constraints|seams|steps|done-when)"
    );
    if let Some(dup) = lines.iter().find(|l| section.is_match(l)) {
        out.push(format!(
            "handoff repete uma secção do SP ({}): apontar para o SP em vez de copiar",
            repr_laxo(dup.trim())
        ));
    }
    let closed = kf_core::rx!(
        r"(?i)^\s*(?:#{1,6}\s+|[-*]\s+)?\**(feito|estado|último passo|ficheiros tocados|gates por correr|decisões)\**\s*(?::|$)"
    );
    if let Some(l) = lines.iter().find(|l| closed.is_match(l)) {
        out.push(format!(
            "handoff com o campo {}: trabalho fechado não passa à sessão seguinte. Campos: {FORMAT_HINT} (gates por correr vão em Em aberto)",
            repr_laxo(l.trim())
        ));
    }
    let chars: usize = lines.iter().map(|l| l.chars().count()).sum();
    if chars > MAX_CHARS {
        let excess = chars - MAX_CHARS;
        let longest = lines.iter().max_by_key(|l| l.chars().count());
        let start: String = longest.map_or("", |l| l.trim()).chars().take(60).collect();
        out.push(format!(
            "handoff com {chars} caracteres (máx {MAX_CHARS}): corta pelo menos {excess}; só o que a sessão seguinte precisa para o Próximo passo. Linha maior: {start}"
        ));
    }
    let read = field(body, "Ler").map_or(0, |v| {
        v.split([',', '·']).filter(|p| !p.trim().is_empty()).count()
    });
    if read > MAX_READ {
        out.push(format!(
            "Ler com {read} ficheiros (máx {MAX_READ}): só os do Próximo passo, com as linhas"
        ));
    }
    out
}

pub fn check(body: &str) -> Res<()> {
    report(problems(body))
}

pub fn template_help() -> String {
    format!(
        "body.md (obrigatórios: Objetivo e Próximo passo; máx {MAX_CHARS} caracteres, {MAX_READ} ficheiros em Ler):\n\n{TEMPLATE}"
    )
}

fn free_problems(body: &str) -> Vec<String> {
    let mut out = problems(body);
    if nothing_left(body) {
        return out;
    }
    if next_step(body).is_none() {
        out.push("handoff sem `Próximo passo: <comando ou ficheiro:linha exato>`".into());
    }
    if field(body, "Objetivo").is_none() && field(body, "SP").is_none() {
        out.push("handoff sem `Objetivo: <resultado pretendido, 1 linha>`".into());
    }
    out
}

pub fn check_free(body: &str) -> Res<()> {
    validate_free(body, None, Vec::new())
}

pub fn validate_free(body: &str, bases: Option<&[PathBuf]>, extra: Vec<String>) -> Res<()> {
    let mut all = free_problems(body);
    if nothing_left(body) {
        return report(all);
    }
    let template = !all.is_empty();
    all.extend(extra);
    all.extend(bases.map_or_else(Vec::new, |b| read_problems(body, b)));
    report(all).map_err(|e| {
        if template {
            format!("{e}\n\n{}", template_help())
        } else {
            e
        }
    })
}

fn moved_sp(name: &str) -> Option<PathBuf> {
    let old = Path::new(name);
    let slug = old.file_name()?.to_str()?.strip_suffix(".md")?;
    let folder = old.parent()?;
    let status = folder.file_name()?.to_str()?;
    if !["TODO", "Doing", "Done"].contains(&status) {
        return None;
    }
    let project = folder.parent()?.file_name()?;
    let sps = kf_sp::sp_resolve::central_sps();
    let mut found = kf_sp::sp_find::find(&sps, slug, "")
        .into_iter()
        .filter(|sp| sp.slug == slug)
        .filter(|sp| {
            sp.path
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                == Some(project)
        });
    let first = found.next()?;
    found.next().is_none().then(|| first.path.clone())
}

fn read_items(body: &str) -> Vec<String> {
    field(body, "Ler")
        .unwrap_or_default()
        .split([',', '·'])
        .filter_map(|item| {
            let item = item.trim().trim_matches('`').split_whitespace().next()?;
            Some(item.trim_matches('`').to_string())
        })
        .filter(|item| !item.is_empty())
        .collect()
}

pub fn current_paths(body: &str, bases: &[PathBuf]) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let target = kf_core::rx!(r"^(.*?)(?::\d+(?:-\d+)?)?$");
    let mut out = body.to_string();
    for item in read_items(body) {
        let Some(c) = target.captures(&item) else {
            continue;
        };
        let name = c[1].replacen("~/", &format!("{home}/"), 1);
        if bases.iter().any(|b| b.join(&name).is_file()) {
            continue;
        }
        if let Some(path) = moved_sp(&name) {
            out = out.replace(&c[1], &path.display().to_string());
        }
    }
    out
}

pub fn check_read(body: &str, bases: &[PathBuf]) -> Res<()> {
    report(read_problems(body, bases))
}

pub fn read_problems(body: &str, bases: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let target = kf_core::rx!(r"^(.*?)(?::(\d+)(?:-(\d+))?)?$");
    for item in read_items(body) {
        let Some(c) = target.captures(&item) else {
            continue;
        };
        let name = c[1].replacen("~/", &format!("{home}/"), 1);
        let Some(path) = bases.iter().map(|b| b.join(&name)).find(|p| p.is_file()) else {
            out.push(format!(
                "Ler aponta para um ficheiro que não existe: {item} (usa o caminho absoluto se for noutro repo)"
            ));
            continue;
        };
        let last = c.get(3).or(c.get(2)).and_then(|m| m.as_str().parse().ok());
        let total = std::fs::read(&path).map_or(0, |b| String::from_utf8_lossy(&b).lines().count());
        if last.is_some_and(|n: usize| n > total) {
            out.push(format!(
                "Ler com linhas fora do ficheiro: {item} (tem {total})"
            ));
        }
    }
    out
}

pub fn git_trim_end(dir: &Path, args: &[&str]) -> Option<String> {
    let o = kf_git::command_in(dir).args(args).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

pub fn toplevel(path: &Path) -> Option<PathBuf> {
    let dir = if path.is_dir() { path } else { path.parent()? };
    git_trim_end(dir, &["rev-parse", "--show-toplevel"])
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn roots(body: &str, cwd: &Path) -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut out: Vec<PathBuf> = Vec::new();
    for c in kf_core::rx!(r#"(?:^|[\s`"'(,])((?:~/|/)[^\s`"'),:]+)"#)
        .captures_iter(&content(body).join("\n"))
    {
        let path = match c[1].strip_prefix("~/") {
            Some(rest) => Path::new(&home).join(rest),
            None => PathBuf::from(&c[1]),
        };
        if path.exists() {
            out.extend(toplevel(&path));
        }
    }
    if out.is_empty() {
        out.extend(toplevel(cwd));
    }
    out.sort();
    out.dedup();
    out
}

pub fn sp_worktree(sp_text: &str, slug: &str, cwd: &Path) -> Option<PathBuf> {
    let undated = kf_core::rx!(r"-\d{4}-\d{2}-\d{2}$")
        .replace(slug, "")
        .into_owned();
    let mut repos: Vec<PathBuf> = kf_sp::sp_report::parse_gate_specs(sp_text)
        .iter()
        .map(|g| PathBuf::from(&g.cwd))
        .filter(|p| p.is_absolute() && p.is_dir())
        .collect();
    repos.push(cwd.to_path_buf());
    repos.iter().find_map(|repo| {
        git_trim_end(repo, &["worktree", "list", "--porcelain"])?
            .lines()
            .filter_map(|l| l.strip_prefix("worktree "))
            .map(PathBuf::from)
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().contains(&undated))
            })
    })
}

pub fn fingerprint(roots: &[PathBuf], extra: &str) -> Option<String> {
    if roots.is_empty() && extra.is_empty() {
        return None;
    }
    let mut h = DefaultHasher::new();
    extra.hash(&mut h);
    for root in roots {
        root.hash(&mut h);
        git_trim_end(root, &["rev-parse", "HEAD"]).hash(&mut h);
        git_trim_end(root, &["diff", "HEAD"]).hash(&mut h);
        let untracked = git_trim_end(
            root,
            &["ls-files", "-o", "--exclude-standard", "--", ".", OWN_FILES],
        )
        .unwrap_or_default();
        for name in untracked.lines() {
            name.hash(&mut h);
            if let Ok(m) = std::fs::metadata(root.join(name)) {
                m.len().hash(&mut h);
                m.modified().ok().hash(&mut h);
            }
        }
    }
    Some(format!("{:016x}", h.finish()))
}

fn state_path(folder: &Path, key: &str) -> PathBuf {
    folder.join(STATE_DIR).join(format!("{key}.json"))
}

fn load(folder: &Path, key: &str) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(state_path(folder, key)).ok()?).ok()
}

pub struct Session<'a> {
    pub id: Option<&'a str>,
    pub now: i64,
}

#[derive(Debug)]
pub struct Verdict {
    record: Value,
    pub halted: bool,
}

pub fn evaluate(
    folder: &Path,
    key: &str,
    body: &str,
    fingerprint: Option<&str>,
    session: &Session,
) -> Res<Verdict> {
    let prev = load(folder, key);
    let same_session = prev
        .as_ref()
        .is_some_and(|p| match (p["session"].as_str(), session.id) {
            (Some(a), Some(b)) => a == b,
            _ => session.now - p["ts"].as_i64().unwrap_or(0) < SAME_SESSION_SECS,
        });
    let base = match prev {
        Some(p) if same_session => p["base"].clone(),
        Some(p) => {
            json!({"fingerprint": p["fingerprint"], "next": p["next"], "stalled": p["stalled"]})
        }
        None => Value::Null,
    };
    let next = next_step(body).unwrap_or_default();
    let mut stalled = 0;
    if fingerprint.is_some() && base["fingerprint"].as_str() == fingerprint {
        stalled = base["stalled"].as_u64().unwrap_or(0) + 1;
        if stalled < MAX_STALLED {
            if base["next"].as_str() == Some(next.as_str()) {
                return Err("sessão sem progresso (nada mudou no git nem nos passos do SP) e o Próximo passo é igual ao anterior: parte-o num passo mais pequeno, que caiba numa sessão".into());
            }
            if field(body, "Factos").is_none() {
                return Err("sessão sem progresso (nada mudou no git nem nos passos do SP): escreve em `Factos:` o que descobriste, para a sessão seguinte não reler".into());
            }
        }
    }
    let halted = stalled >= MAX_STALLED;
    Ok(Verdict {
        record: json!({
            "session": session.id,
            "ts": session.now,
            "fingerprint": fingerprint,
            "next": next,
            "stalled": stalled,
            "base": base,
        }),
        halted,
    })
}

pub fn commit(folder: &Path, key: &str, verdict: &Verdict) -> Res<()> {
    let path = state_path(folder, key);
    std::fs::create_dir_all(folder.join(STATE_DIR)).map_err(|e| e.to_string())?;
    std::fs::write(path, verdict.record.to_string()).map_err(|e| e.to_string())
}

pub fn halted(folder: &Path, key: &str) -> bool {
    load(folder, key).is_some_and(|p| p["stalled"].as_u64().unwrap_or(0) >= MAX_STALLED)
}

pub fn halt_message() -> String {
    format!("{MAX_STALLED} sessões seguidas sem progresso: não lanço outra. Diz ao utilizador o que bloqueia e termina o turno; só com ordem dele: --allow-stalled")
}

fn chain_path(folder: &Path, session: &str) -> PathBuf {
    let safe: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    folder.join(STATE_DIR).join(format!("{safe}.chain"))
}

pub fn remember_chain(folder: &Path, session: Option<&str>, key: &str) {
    if let Some(s) = session {
        let _ = std::fs::create_dir_all(folder.join(STATE_DIR));
        let _ = std::fs::write(chain_path(folder, s), key);
    }
}

pub fn chain_key(folder: &Path, session: Option<&str>, slug: &str) -> String {
    session
        .and_then(|s| std::fs::read_to_string(chain_path(folder, s)).ok())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| slug.to_string())
}

pub fn closed_steps(slug: &str, root: &Path) -> Vec<String> {
    let (_, journal) = kf_sp::sp_journal::paths(root, slug);
    std::fs::read_to_string(journal)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|e| e["evento"] == "fim")
        .map(|e| {
            format!(
                "{}/{}",
                e["fase"].as_str().unwrap_or("?"),
                e["passo"].as_str().unwrap_or("?")
            )
        })
        .collect()
}

pub fn sp_signature(sp_text: &str, closed: usize) -> String {
    let mut skip = false;
    let mut out = String::new();
    for l in sp_text.lines() {
        if l.starts_with("## ") {
            skip = l.starts_with("## Progresso");
        }
        if !skip && !l.trim().is_empty() && !l.starts_with("updated:") {
            out.push_str(l);
            out.push('\n');
        }
    }
    format!("{closed}\n{out}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "Objetivo: x\nPróximo passo: edit a.rs:10";

    fn s(id: &str) -> Session<'_> {
        Session {
            id: Some(id),
            now: 1000,
        }
    }

    fn step(d: &Path, id: &str, body: &str, fp: &str) -> Res<bool> {
        let v = evaluate(d, "k", body, Some(fp), &s(id))?;
        commit(d, "k", &v)?;
        Ok(v.halted)
    }

    #[test]
    fn accepts_the_minimal_body() {
        check_free("**Objetivo**: x\n**Próximo passo**: cargo test\n**Ler**: a.rs:1-9, b.rs\n**Factos**:\n- z\n**Em aberto**: gate full").unwrap();
    }

    #[test]
    fn template_is_accepted_and_shown_only_when_a_handoff_is_due() {
        check_free(TEMPLATE).unwrap();
        for bad in ["# Handoff\nrever src", "Objetivo: x", "## Estado\nx"] {
            assert!(check_free(bad).unwrap_err().contains(TEMPLATE), "{bad}");
        }
        let closed = check_free("Objetivo: x\nPróximo passo: nenhum").unwrap_err();
        assert!(!closed.contains(TEMPLATE));
    }

    #[test]
    fn reversals_field_is_optional_with_and_without() {
        check_free(BODY).unwrap();
        check_free(
            "Objetivo: x\nPróximo passo: edit a.rs:10\nReversões: adapter -> trait Rust, razão: v1.0 neutro-harness",
        )
        .unwrap();
        assert!(check_free(TEMPLATE).is_ok());
    }

    #[test]
    fn verify_block_and_blank_lines_do_not_count() {
        let verify = "- file: /tmp/x\n".repeat(30);
        check_free(&format!("{BODY}\n\n\n## Verify\n{verify}")).unwrap();
    }

    #[test]
    fn accepts_many_lines_and_rejects_wide_and_closed_work() {
        let long = format!("{BODY}\n{}", "- a\n".repeat(30));
        check_free(&long).unwrap();
        let used: usize = content(BODY).iter().map(|l| l.chars().count()).sum();
        let filled = |n: usize| format!("{BODY}\n{}", "a".repeat(n - used));
        check(&filled(MAX_CHARS)).unwrap();
        let over = check(&filled(MAX_CHARS + 1)).unwrap_err().to_string();
        assert!(over.contains("pelo menos 1;"), "{over}");
        assert!(over.contains("Linha maior: "), "{over}");
        let wide = format!("{BODY}\nFactos: {}", "a".repeat(MAX_CHARS));
        assert!(check(&wide).unwrap_err().contains("caracteres"));
        for l in [
            "## Último passo",
            "**Estado**",
            "- **Decisões**: a",
            "Ficheiros tocados: a",
        ] {
            assert!(
                check(&format!("{BODY}\n{l}"))
                    .unwrap_err()
                    .contains("trabalho fechado"),
                "{l}"
            );
        }
        check(&format!("{BODY}\nFactos: o estado do build é verde")).unwrap();
    }

    #[test]
    fn rejects_missing_next_step_objective_and_closed_task() {
        assert!(check_free("Objetivo: x")
            .unwrap_err()
            .contains("Próximo passo"));
        assert!(check_free("Próximo passo: x")
            .unwrap_err()
            .contains("Objetivo"));
        assert!(check_free("Objetivo: x\nPróximo comando: nenhum; tarefa fechada").is_err());
        check_free("Objetivo: x\nPróximo passo: nada-cli run").unwrap();
    }

    #[test]
    fn reports_every_problem_at_once() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), "1\n").unwrap();
        let bases = [d.path().to_path_buf()];
        let go = |body: &str| validate_free(body, Some(&bases), Vec::new());
        go("Objetivo: x\nPróximo passo: y\nLer: a.rs").unwrap();
        let wide = "a".repeat(MAX_CHARS);
        let e = go(&format!(
            "Objetivo: x\nPróximo passo: y\nLer: a.rs, a.rs, a.rs, a.rs, b.rs, c.rs:2\nFactos: {wide}"
        ))
        .unwrap_err();
        for part in [
            "caracteres",
            "6 ficheiros",
            "existe: b.rs",
            "existe: c.rs:2",
        ] {
            assert!(e.contains(part), "{part}: {e}");
        }
        assert_eq!(e.matches(TEMPLATE).count(), 1);
        let e = go("Factos: z").unwrap_err();
        assert!(e.contains("sem `Próximo passo") && e.contains("sem `Objetivo"));
        assert_eq!(e.matches(TEMPLATE).count(), 1);
        assert_eq!(
            go("Próximo passo: nenhum\nLer: b.rs").unwrap_err(),
            NOTHING_TO_HAND_OFF
        );
    }

    #[test]
    fn rejects_too_many_files_to_read() {
        check(&format!("{BODY}\nLer: a, b, c, d, e")).unwrap();
        assert!(check(&format!("{BODY}\nLer: a, b, c, d, e, f"))
            .unwrap_err()
            .contains("Ler"));
    }

    #[test]
    fn read_targets_must_exist_with_those_lines() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), "1\n2\n3\n").unwrap();
        let bases = [d.path().to_path_buf()];
        let abs = d.path().join("a.rs").display().to_string();
        let go = |v: &str| check_read(&format!("{BODY}\nLer: {v}"), &bases);
        go(&format!("`a.rs:1-3`, a.rs:2 (parser), a.rs, {abs}:3")).unwrap();
        check_read(BODY, &bases).unwrap();
        assert!(go("a.rs, b.rs").unwrap_err().contains("não existe: b.rs"));
        assert!(go("a.rs:2-9").unwrap_err().contains("tem 3"));
        assert!(go(".").unwrap_err().contains("não existe"));
    }

    #[test]
    fn stalled_session_must_split_then_halts() {
        let d = tempfile::tempdir().unwrap();
        let d = d.path();
        assert!(!step(d, "s1", BODY, "f").unwrap());
        assert!(step(d, "s2", BODY, "f")
            .unwrap_err()
            .contains("igual ao anterior"));
        let split = "Objetivo: x\nPróximo passo: edit a.rs:11";
        assert!(step(d, "s2", split, "f").unwrap_err().contains("Factos"));
        let split = format!("{split}\nFactos: parser is in b.rs");
        assert!(!step(d, "s2", &split, "f").unwrap());
        assert!(!step(d, "s2", &split, "f").unwrap());
        assert!(!halted(d, "k"));
        assert!(step(d, "s3", BODY, "f").unwrap());
        assert!(halted(d, "k"));
        assert!(!step(d, "s4", BODY, "g").unwrap());
        assert!(!halted(d, "k"));
    }

    #[test]
    fn unmeasurable_work_never_stalls() {
        let d = tempfile::tempdir().unwrap();
        for id in ["a", "b", "c", "d"] {
            let v = evaluate(d.path(), "k", BODY, None, &s(id)).unwrap();
            commit(d.path(), "k", &v).unwrap();
            assert!(!v.halted);
        }
    }

    #[test]
    fn chain_survives_a_new_slug() {
        let d = tempfile::tempdir().unwrap();
        remember_chain(d.path(), Some("s2"), "first");
        assert_eq!(chain_key(d.path(), Some("s2"), "renamed"), "first");
        assert_eq!(chain_key(d.path(), Some("s9"), "other"), "other");
    }

    #[test]
    fn fingerprint_sees_edits_and_new_files() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        git_trim_end(p, &["init", "-q"]).unwrap();
        let r = vec![p.to_path_buf()];
        let a = fingerprint(&r, "");
        assert_eq!(a, fingerprint(&r, ""));
        std::fs::write(p.join("n.txt"), "x").unwrap();
        assert_ne!(a, fingerprint(&r, ""));
        assert!(fingerprint(&[], "").is_none());
    }

    #[test]
    fn sp_signature_ignores_only_the_handoff_itself() {
        let a = "---\nupdated: 1\n---\n## 4. S\n- [ ] a\n## Progresso (sessão x)\nold\n";
        let b = "---\nupdated: 2\n---\n## 4. S\n- [ ] a\n## Progresso (sessão y)\nnew\n";
        assert_eq!(sp_signature(a, 1), sp_signature(b, 1));
        assert_ne!(sp_signature(a, 1), sp_signature(a, 2));
        assert_ne!(
            sp_signature(a, 1),
            sp_signature(&a.replace("[ ]", "[x]"), 1)
        );
    }
}
