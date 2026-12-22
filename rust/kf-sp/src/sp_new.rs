use crate::gates::{forbidden, problems, Gate};
use chrono::NaiveDate;
use std::path::{Path, PathBuf};

pub type Res<T> = Result<T, String>;

pub const NIVEIS: [&str; 4] = ["simples", "default", "complexo", "critico"];
pub const AUTH_VALUES: [&str; 3] = ["auto", "pergunta", "nunca"];
pub const PERFIS: [&str; 3] = ["cauteloso", "normal", "autonomo"];
pub const PARAR_SE: [&str; 4] = [
    "gate-falha",
    "ambiguidade",
    "ficheiro-fora-de-escopo",
    "custo",
];
pub const SECTIONS: [&str; 8] = [
    "1. Role",
    "2. Context",
    "3. Objective (single sentence)",
    "4. Success criteria (verifiable)",
    "5. Constraints / invariants",
    "6. Seams (public interfaces to test / change)",
    "7. Steps (numbered, ordered)",
    "8. Done-when",
];

#[derive(Default, Clone, Debug)]
pub struct Auth {
    pub commit: Option<String>,
    pub push: Option<String>,
    pub pr: Option<String>,
    pub merge: Option<String>,
    pub restricoes: Option<String>,
}

#[derive(Default, Clone, Debug)]
pub struct Perfil {
    pub perfil: Option<String>,
    pub max_tentativas: Option<i64>,
    pub max_requests: Option<i64>,
    pub escalar: Option<String>,
    pub parar_se: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct NewSp {
    pub root: PathBuf,
    pub project: String,
    pub slug: String,
    pub priority: String,
    pub today: NaiveDate,
    pub parent: Option<String>,
    pub depends_on: Vec<String>,
    pub extra: Vec<String>,
    pub modo: String,
    pub auth: Auth,
    pub gates: Vec<String>,
    pub prova: Option<String>,
    pub perfil: Perfil,
    pub escopo: Vec<String>,
    pub fora_de_escopo: Vec<String>,
    pub permitir: Vec<String>,
    pub decisoes: Vec<String>,
    pub michi: String,
    pub escalao: Option<String>,
    pub programa: bool,
    pub ui: bool,
    pub origem: Option<String>,
    pub central: Option<PathBuf>,
    pub docs: bool,
    pub docs_repo: Option<PathBuf>,
    pub docs_files: Vec<String>,
    pub context: Vec<String>,
}

impl NewSp {
    pub fn new(root: &Path, project: &str, slug: &str, priority: &str, today: NaiveDate) -> NewSp {
        NewSp {
            root: root.to_path_buf(),
            project: project.into(),
            slug: slug.into(),
            priority: priority.into(),
            today,
            parent: None,
            depends_on: Vec::new(),
            extra: Vec::new(),
            modo: "manual".into(),
            auth: Auth::default(),
            gates: Vec::new(),
            prova: None,
            perfil: Perfil::default(),
            escopo: Vec::new(),
            fora_de_escopo: Vec::new(),
            permitir: Vec::new(),
            decisoes: Vec::new(),
            michi: "default".into(),
            escalao: None,
            programa: false,
            ui: false,
            origem: None,
            central: None,
            docs: false,
            docs_repo: None,
            docs_files: Vec::new(),
            context: Vec::new(),
        }
    }

    pub fn apply_docs(&mut self) -> Vec<String> {
        let mut avisos = Vec::new();
        if !self.docs {
            return avisos;
        }
        let repo = self
            .docs_repo
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let mut base = vec!["--repo".to_string(), repo.display().to_string()];
        let mut for_args = base.clone();
        for_args.extend([
            "--task".to_string(),
            self.slug.clone(),
            "--json".to_string(),
        ]);
        match kf_projdocs::cli::run_for(&for_args) {
            (out, _, 0) => match serde_json::from_str::<serde_json::Value>(&out) {
                Ok(v) => {
                    let mut picks: Vec<(String, [usize; 2])> = Vec::new();
                    let docs: Vec<String> = v
                        .get("docs")
                        .and_then(|d| d.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|d| {
                                    let path = d.get("path").and_then(|p| p.as_str())?.to_string();
                                    let lines = d
                                        .get("lines")
                                        .and_then(|l| l.as_array())
                                        .map(|l| {
                                            [
                                                l.first().and_then(|x| x.as_u64()).unwrap_or(0)
                                                    as usize,
                                                l.get(1).and_then(|x| x.as_u64()).unwrap_or(0)
                                                    as usize,
                                            ]
                                        })
                                        .unwrap_or([0, 0]);
                                    picks.push((path.clone(), lines));
                                    Some(path)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if docs.is_empty() {
                        avisos
                            .push("aviso: docs-for sem resultados; considera kf docs-init".into());
                    }
                    self.docs_files = docs;
                    self.context = context_lines(&repo, &picks);
                }
                Err(_) => {
                    avisos.push("aviso: kf docs-for sem JSON válido; a seguir sem docs".into())
                }
            },
            (_, e, _) => avisos.push(format!(
                "aviso: kf docs-for falhou; a seguir sem docs ({})",
                e.trim()
            )),
        }
        base.push("--json".to_string());
        let (out, _, rc) = kf_projdocs::cli::run_profile(&base);
        if rc == 0 {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&out) {
                let col = |k: &str| -> Vec<String> {
                    v.get(k)
                        .and_then(|d| d.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let gates = col("gates");
                let restricoes = col("restricoes");
                let fora = col("out_of_scope");
                let perfil = v
                    .get("perfil")
                    .and_then(|p| p.as_str())
                    .unwrap_or("")
                    .to_string();
                if self.gates.is_empty() && !gates.is_empty() {
                    self.gates = gates;
                }
                if self.auth.restricoes.is_none() && !restricoes.is_empty() {
                    self.auth.restricoes = Some(restricoes.join("; "));
                }
                if self.fora_de_escopo.is_empty() && !self.escopo.is_empty() && !fora.is_empty() {
                    self.fora_de_escopo = fora;
                }
                if self.perfil.perfil.is_none() && !perfil.is_empty() {
                    self.perfil.perfil = Some(perfil);
                }
            }
        }
        avisos
    }
}

fn context_lines(repo: &Path, picks: &[(String, [usize; 2])]) -> Vec<String> {
    use kf_projdocs::index::Source;
    let entries = kf_projdocs::index::build(repo);
    let mut out: Vec<String> = Vec::new();
    for (path, lines) in picks {
        let Some(entry) = entries.iter().find(|e| &e.path == path) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(repo.join(path)) else {
            continue;
        };
        match entry.source {
            Source::FeatureMap => {
                for (i, line) in text.lines().enumerate() {
                    let n = i + 1;
                    if n >= lines[0] && n <= lines[1] && !line.trim().is_empty() {
                        out.push(line.trim().to_string());
                    }
                }
            }
            Source::Adr => {
                if let Some(title) = text.lines().find(|l| !l.trim().is_empty()) {
                    out.push(format!("{path}: {}", title.trim()));
                }
            }
            _ => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|l| seen.insert(l.clone()));
    out
}

fn slug_ok(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn multiline(s: &str) -> bool {
    s.contains('\n') || s.contains('\r')
}

pub fn check(
    root: &Path,
    project: &str,
    slug: &str,
    priority: &str,
    modo: &str,
    central: bool,
) -> Res<()> {
    if !slug_ok(slug) {
        return Err(format!(
            "slug inválido '{slug}' (minúsculas, dígitos e hífens)"
        ));
    }
    if !["P1", "P2", "P3", "P4"].contains(&priority) {
        return Err(format!("prioridade inválida '{priority}' (P1|P2|P3|P4)"));
    }
    if !["auto", "manual"].contains(&modo) {
        return Err(format!("modo inválido '{modo}' (auto|manual)"));
    }
    if !root.join(project).is_dir()
        && !(central
            && (crate::sp_resolve::sp_root().join(project).is_dir()
                || kf_wt::gates_repo::gates_repo(project, "").is_some()))
    {
        return Err(format!(
            "projeto '{project}' não existe em {}",
            root.display()
        ));
    }
    if crate::sp_resolve::central_sps()
        .iter()
        .any(|s| s.slug == slug && s.project == project)
    {
        return Err(format!("SP '{slug}' já existe no projeto '{project}'"));
    }
    Ok(())
}

pub(crate) fn check_auth(a: &Auth) -> Res<()> {
    if let Some(m) = &a.merge {
        if m != "auto" && m != "nunca" {
            return Err(format!("merge inválido '{m}' (auto|nunca)"));
        }
    }
    for (k, v) in [("commit", &a.commit), ("push", &a.push), ("pr", &a.pr)] {
        if let Some(v) = v {
            if !AUTH_VALUES.contains(&v.as_str()) {
                return Err(format!("{k} inválido '{v}' ({})", AUTH_VALUES.join("|")));
            }
        }
    }
    if a.restricoes.as_deref().is_some_and(multiline) {
        return Err("restricoes tem de ser uma só linha".into());
    }
    let is = |v: &Option<String>, x: &str| v.as_deref() == Some(x);
    if is(&a.push, "auto") && is(&a.commit, "nunca") {
        return Err("push auto exige commit ≠ nunca".into());
    }
    if is(&a.pr, "auto") && !is(&a.push, "auto") {
        return Err("pr auto exige push auto".into());
    }
    if is(&a.merge, "auto") && !is(&a.pr, "auto") {
        return Err("merge auto exige pr auto".into());
    }
    Ok(())
}

pub(crate) fn check_perfil(p: &Perfil, gates: &[String]) -> Res<()> {
    if let Some(v) = &p.perfil {
        if !PERFIS.contains(&v.as_str()) {
            return Err(format!("perfil inválido '{v}' ({})", PERFIS.join("|")));
        }
    }
    for (k, v) in [
        ("max_tentativas", p.max_tentativas),
        ("max_requests", p.max_requests),
    ] {
        if v.is_some_and(|n| n < 1) {
            return Err(format!("{k} tem de ser um inteiro ≥ 1"));
        }
    }
    if let Some(v) = &p.escalar {
        if v != "sim" && v != "nao" {
            return Err(format!("escalar inválido '{v}' (sim|nao)"));
        }
    }
    let bad: Vec<&String> = p
        .parar_se
        .iter()
        .filter(|x| !PARAR_SE.contains(&x.as_str()))
        .collect();
    if !bad.is_empty() {
        let lista = bad
            .iter()
            .map(|x| format!("'{x}'"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "parar_se inválido [{lista}] ({})",
            PARAR_SE.join("|")
        ));
    }
    if p.perfil.as_deref() == Some("autonomo") && gates.is_empty() {
        return Err("perfil autonomo exige gates".into());
    }
    Ok(())
}

pub(crate) fn check_escopo(escopo: &[String], fora: &[String]) -> Res<(Vec<String>, Vec<String>)> {
    for g in escopo.iter().chain(fora) {
        let norm = g.replace('\\', "/");
        if g.trim().is_empty() || norm.split('/').any(|p| p == "..") || g.contains([',', '[', ']'])
        {
            return Err(format!("glob de escopo inválido '{g}'"));
        }
    }
    if !fora.is_empty() && escopo.is_empty() {
        return Err("fora_de_escopo exige escopo".into());
    }
    let t = |v: &[String]| v.iter().map(|g| g.trim().to_string()).collect();
    Ok((t(escopo), t(fora)))
}

pub(crate) fn check_gates(gates: &[String], prova: Option<&str>) -> Res<()> {
    if gates
        .iter()
        .map(String::as_str)
        .chain([prova.unwrap_or("")])
        .any(multiline)
    {
        return Err("gates e prova têm de ser uma só linha".into());
    }
    let gs: Vec<Gate> = gates.iter().map(|c| Gate { cmd: c.clone() }).collect();
    let mut found = problems(&gs);
    match prova {
        Some(p) if p.trim().is_empty() => found.push("prova vazia".into()),
        Some(p) if !p.is_empty() => {
            if let Some(f) = forbidden(p) {
                found.push(format!("prova proibida ({f}): {p}"));
            }
        }
        _ => {}
    }
    if found.is_empty() {
        Ok(())
    } else {
        Err(found.join("; "))
    }
}

pub(crate) fn check_permitir(permitir: &[String]) -> Res<()> {
    for cmd in permitir {
        if cmd.trim().is_empty() || cmd.contains(['\n', '\r', ';']) {
            return Err(format!(
                "permitir inválido (uma linha, sem ';'): {}",
                crate::pytext::repr(cmd)
            ));
        }
        if let Some(f) = forbidden(cmd) {
            return Err(format!("permitir proibido ({f}): {cmd}"));
        }
    }
    Ok(())
}

fn listas(campos: &[(&str, &[String])]) -> Vec<String> {
    campos
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| {
            let items: Vec<String> = v
                .iter()
                .map(|x| {
                    let x = x.trim();
                    if x.contains(',') {
                        format!("'{}'", x.replace('\'', "''"))
                    } else {
                        crate::frontmatter::yaml_citar(x)
                    }
                })
                .collect();
            format!("{k}: [{}]", items.join(", "))
        })
        .collect()
}

fn corpo(
    slug: &str,
    today: &str,
    decisoes: &[String],
    ui: bool,
    context: &[String],
) -> Vec<String> {
    let mut b = vec![format!("# Super Prompt - {slug} ({today})"), String::new()];
    for t in SECTIONS {
        b.push(format!("## {t}"));
        b.push(String::new());
        if t == "2. Context" {
            for c in context {
                b.push(format!("- {}", c.trim()));
            }
        }
        b.push(String::new());
    }
    if !decisoes.is_empty() {
        b.extend(["## Decisões".to_string(), String::new()]);
        b.extend(decisoes.iter().map(|d| format!("- {}", d.trim())));
        b.push(String::new());
    }
    if ui {
        b.extend([
            "## Esboço".to_string(),
            String::new(),
            "(ASCII ou mermaid do ecrã; o resumo mostra-o)".to_string(),
            String::new(),
        ]);
    }
    b
}

pub type Writer<'a> = &'a dyn Fn(&Path, &str) -> Res<()>;

pub fn write_atomic(path: &Path, text: &str) -> Res<()> {
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn create(n: &NewSp) -> Res<PathBuf> {
    create_with(n, &write_atomic)
}

pub fn create_with(n: &NewSp, write: Writer) -> Res<PathBuf> {
    check(
        &n.root,
        &n.project,
        &n.slug,
        &n.priority,
        &n.modo,
        n.central.is_some(),
    )?;
    if !NIVEIS.contains(&n.michi.as_str()) {
        return Err(format!(
            "michi '{}' inválido ({})",
            n.michi,
            NIVEIS.join("|")
        ));
    }
    check_auth(&n.auth)?;
    check_gates(&n.gates, n.prova.as_deref())?;
    check_permitir(&n.permitir)?;
    check_perfil(&n.perfil, &n.gates)?;
    let (escopo, fora) = check_escopo(&n.escopo, &n.fora_de_escopo)?;
    let today = n.today.format("%Y-%m-%d").to_string();
    let stamp = format!("{today}T00:00:00Z");
    let mut head: Vec<String> = vec![
        "---".into(),
        "status: TODO".into(),
        format!("created: {stamp}"),
        format!("updated: {stamp}"),
        "phase: SP".into(),
        format!("slug: {}", n.slug),
        format!("date: {today}"),
        format!("project: {}", n.project),
        format!("priority: {}", n.priority),
        format!("modo: {}", n.modo),
        format!("michi_modelo: {}", n.michi),
    ];
    if let Some(tier) = &n.escalao {
        head.push(format!("escalao: {tier}"));
    }
    if n.programa {
        head.push("execucao:".into());
    }
    let a = &n.auth;
    for (k, v) in [
        ("commit", &a.commit),
        ("push", &a.push),
        ("pr", &a.pr),
        ("merge", &a.merge),
        ("restricoes", &a.restricoes),
    ] {
        if let Some(v) = v {
            head.push(format!("{k}: {v}"));
        }
    }
    let p = &n.perfil;
    if let Some(v) = &p.perfil {
        head.push(format!("perfil: {v}"));
    }
    if let Some(v) = p.max_tentativas {
        head.push(format!("max_tentativas: {v}"));
    }
    if let Some(v) = p.max_requests {
        head.push(format!("max_requests: {v}"));
    }
    if let Some(v) = &p.escalar {
        head.push(format!("escalar: {v}"));
    }
    head.extend(listas(&[
        ("docs", &n.docs_files),
        ("parar_se", &p.parar_se),
        ("escopo", &escopo),
        ("fora_de_escopo", &fora),
    ]));
    if !n.gates.is_empty() {
        head.push("gates:".into());
        head.extend(
            n.gates
                .iter()
                .map(|g| format!("  - cmd: {}", crate::frontmatter::yaml_citar(g))),
        );
    }
    if !n.permitir.is_empty() {
        let l: Vec<&str> = n.permitir.iter().map(|c| c.trim()).collect();
        head.push(format!(
            "permitir: {}",
            crate::frontmatter::yaml_citar(&l.join("; "))
        ));
    }
    if let Some(p) = &n.prova {
        head.push(format!("prova: {}", crate::frontmatter::yaml_citar(p)));
    }
    head.extend(n.extra.iter().cloned());
    if n.ui {
        head.push("ui: sim".into());
    }
    if let Some(o) = n.origem.as_deref().filter(|o| !o.is_empty()) {
        head.push(format!("origem: {}", o.trim()));
    }
    if let Some(p) = n.parent.as_deref().filter(|p| !p.is_empty()) {
        head.push(format!("parent: {p}"));
    }
    head.extend(listas(&[("depends_on", &n.depends_on)]));
    head.push("---".into());
    head.extend(corpo(&n.slug, &today, &n.decisoes, n.ui, &n.context));
    let todo = match &n.central {
        Some(dir) => dir.clone(),
        None => n.root.join(&n.project).join("TODO"),
    };
    let path = todo.join(format!("{}.md", n.slug));
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write(&path, &head.join("\n"))?;
    Ok(path)
}

pub fn check_links(
    _root: &Path,
    project: &str,
    parent: Option<&str>,
    depends_on: &[String],
) -> Res<()> {
    let all = crate::sp_resolve::central_sps();
    let known = |s: &str| all.iter().any(|x| x.project == project && x.slug == s);
    for link in parent
        .into_iter()
        .chain(depends_on.iter().map(String::as_str))
        .filter(|l| !l.is_empty())
    {
        if !slug_ok(link) {
            return Err(format!("slug inválido '{link}' em --parent/--depends-on"));
        }
        if !known(link) {
            return Err(format!("'{link}' não existe no projeto '{project}'"));
        }
    }
    if let Some(p) = parent.filter(|p| !p.is_empty()) {
        let mother = all.iter().find(|x| x.project == project && x.slug == p);
        if mother.is_some_and(|m| m.kind != "program") {
            return Err(format!("'{p}' não é um programa (falta kind: program)"));
        }
    }
    Ok(())
}

pub fn link_parent(
    _root: &Path,
    project: &str,
    parent: &str,
    slug: &str,
    depends_on: &[String],
) -> Res<PathBuf> {
    let all = crate::sp_resolve::central_sps();
    let mother = all
        .iter()
        .find(|x| x.project == project && x.slug == parent && x.kind == "program")
        .ok_or_else(|| format!("'{parent}' não é um programa (falta kind: program)"))?;
    let data = std::fs::read(&mother.path).map_err(|e| e.to_string())?;
    let data = String::from_utf8(data).map_err(|e| e.to_string())?;
    let eol = if data.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = data.split(eol).map(String::from).collect();
    let end = lines
        .iter()
        .skip(1)
        .position(|l| l == "---")
        .map(|i| i + 1)
        .ok_or_else(|| format!("'{parent}' sem frontmatter"))?;
    if lines[..end]
        .iter()
        .any(|l| *l == format!("  - slug: {slug}"))
    {
        return Ok(mother.path.clone());
    }
    let at = lines[..end]
        .iter()
        .position(|l| l == "children:")
        .ok_or_else(|| format!("'{parent}' não tem children:"))?
        + 1;
    let mut at = at;
    while at < end && lines[at].starts_with(' ') {
        at += 1;
    }
    let entry = [
        format!("  - slug: {slug}"),
        format!("    depends_on: [{}]", depends_on.join(", ")),
        "    state: TODO".to_string(),
    ];
    lines.splice(at..at, entry);
    write_atomic(&mother.path, &lines.join(eol))?;
    Ok(mother.path.clone())
}

pub type Children = Vec<(String, Vec<String>)>;

pub fn parse_children(text: &str) -> Children {
    text.split(',')
        .map(|item| {
            let (slug, deps) = item.trim().split_once(':').unwrap_or((item.trim(), ""));
            let slug = slug.split('@').next().unwrap_or("").trim().to_string();
            (
                slug,
                deps.split('+')
                    .filter(|d| !d.is_empty())
                    .map(String::from)
                    .collect(),
            )
        })
        .collect()
}

pub fn parse_niveis(text: &str) -> Res<std::collections::BTreeMap<String, String>> {
    let mut out = std::collections::BTreeMap::new();
    for item in text.split(',') {
        let head = item.trim().split(':').next().unwrap_or("");
        if let Some((slug, nivel)) = head.split_once('@') {
            let nivel = nivel.trim();
            if !NIVEIS.contains(&nivel) {
                return Err(format!(
                    "michi '{nivel}' inválido em --children ({})",
                    NIVEIS.join("|")
                ));
            }
            out.insert(slug.trim().to_string(), nivel.to_string());
        }
    }
    Ok(out)
}

fn sem_ciclos(children: &Children) -> Res<()> {
    let graph: std::collections::HashMap<&str, &Vec<String>> =
        children.iter().map(|(n, d)| (n.as_str(), d)).collect();
    for (name, _) in children {
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![name.as_str()];
        while let Some(cur) = stack.pop() {
            for dep in graph[cur] {
                if dep == name {
                    return Err(format!("dependências cíclicas em '{name}'"));
                }
                if seen.insert(dep.as_str()) {
                    stack.push(dep);
                }
            }
        }
    }
    Ok(())
}

fn validar_filhos(n: &NewSp, children: &Children) -> Res<()> {
    let names: Vec<&str> = children.iter().map(|(a, _)| a.as_str()).collect();
    if children.is_empty() {
        return Err("programa sem filhos (--children)".into());
    }
    let uniq: std::collections::HashSet<&&str> = names.iter().collect();
    if uniq.len() != names.len() {
        return Err("filho repetido em --children".into());
    }
    for (name, deps) in children {
        for dep in deps {
            if !names.contains(&dep.as_str()) {
                return Err(format!(
                    "'{name}' depende de '{dep}', que não é filho do programa"
                ));
            }
        }
    }
    if names.contains(&n.slug.as_str()) {
        return Err(format!(
            "o programa '{}' não pode ser filho de si próprio",
            n.slug
        ));
    }
    for name in std::iter::once(n.slug.as_str()).chain(names.iter().copied()) {
        check(
            &n.root,
            &n.project,
            name,
            &n.priority,
            &n.modo,
            n.central.is_some(),
        )?;
    }
    sem_ciclos(children)
}

pub fn create_program(
    base: &NewSp,
    children: &Children,
    niveis: &std::collections::BTreeMap<String, String>,
) -> Res<Vec<PathBuf>> {
    create_program_with(base, children, niveis, &write_atomic)
}

pub fn create_program_with(
    base: &NewSp,
    children: &Children,
    niveis: &std::collections::BTreeMap<String, String>,
    write: Writer,
) -> Res<Vec<PathBuf>> {
    check_auth(&base.auth)?;
    validar_filhos(base, children)?;
    let mut mother = NewSp::new(
        &base.root,
        &base.project,
        &base.slug,
        &base.priority,
        base.today,
    );
    mother.modo = base.modo.clone();
    mother.central = base.central.clone();
    mother.auth = base.auth.clone();
    mother.extra = base.extra.clone();
    mother
        .extra
        .extend(["kind: program".into(), "children:".into()]);
    for (name, deps) in children {
        mother.extra.extend([
            format!("  - slug: {name}"),
            format!("    depends_on: [{}]", deps.join(", ")),
            "    state: TODO".into(),
        ]);
    }
    mother.programa = true;
    let mut paths = vec![create_with(&mother, write)?];
    for (name, deps) in children {
        let mut c = NewSp::new(&base.root, &base.project, name, &base.priority, base.today);
        c.modo = base.modo.clone();
        c.central = base.central.clone();
        c.auth = base.auth.clone();
        c.gates = base.gates.clone();
        c.decisoes = base.decisoes.clone();
        c.parent = Some(base.slug.clone());
        c.depends_on = deps.clone();
        c.michi = niveis
            .get(name)
            .cloned()
            .unwrap_or_else(|| base.michi.clone());
        match create_with(&c, write) {
            Ok(p) => paths.push(p),
            Err(e) => {
                for p in &paths {
                    let _ = std::fs::remove_file(p);
                }
                return Err(e);
            }
        }
    }
    Ok(paths)
}

fn date_tail(s: &str) -> bool {
    let b = s.as_bytes();
    let n = b.len();
    if n < 11 || b[n - 11] != b'-' {
        return false;
    }
    let t = &b[n - 10..];
    t.iter().enumerate().all(|(i, c)| {
        if i == 4 || i == 7 {
            *c == b'-'
        } else {
            c.is_ascii_digit()
        }
    })
}

pub(crate) fn full_slug(project: &str, name: &str, today: NaiveDate) -> String {
    if name.is_empty() {
        return String::new();
    }
    if !slug_ok(name) {
        return name.to_string();
    }
    let mut name = name.to_string();
    if !date_tail(&name) {
        name = format!("{name}-{}", today.format("%Y-%m-%d"));
    }
    if slug_ok(project) && !name.starts_with(&format!("{project}-")) {
        name = format!("{project}-{name}");
    }
    name
}

#[derive(Default)]
struct Cli {
    project: String,
    slug: Option<String>,
    program: Option<String>,
    children: Option<String>,
    priority: Option<String>,
    ficheiros: Option<i64>,
    horas: Option<f64>,
    risco: String,
    modo: String,
    michi: String,
    auth: Auth,
    permissoes: Option<String>,
    gates: Vec<String>,
    prova: Option<String>,
    permitir: Vec<String>,
    decisoes: Vec<String>,
    ui: bool,
    origem: Option<String>,
    perfil: Perfil,
    escopo: Option<String>,
    fora: Option<String>,
    parent: Option<String>,
    depends_on: Vec<String>,
    root: Option<String>,
    date: Option<String>,
    docs: bool,
    docs_repo: Option<String>,
    sem_aviso_janela: bool,
    passos: Option<usize>,
    replaces: Option<String>,
    force_reason: Option<String>,
}

fn split(v: Option<&str>) -> Vec<String> {
    v.map(|s| {
        s.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

fn parse_cli(args: &[String]) -> Result<Cli, (String, i32)> {
    let mut c = Cli {
        risco: "baixo".into(),
        modo: "auto".into(),
        michi: "default".into(),
        ..Cli::default()
    };
    let mut have_project = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--ui" {
            c.ui = true;
            i += 1;
            continue;
        }
        if a == "--sem-aviso-janela" {
            c.sem_aviso_janela = true;
            i += 1;
            continue;
        }
        if a == "--docs" {
            c.docs = true;
            if let Some(next) = args.get(i + 1) {
                if !next.starts_with("--") {
                    if !PathBuf::from(next).is_dir() {
                        return Err((
                            format!("kf sp-new: --docs: repositório não existe: {next}\n"),
                            2,
                        ));
                    }
                    c.docs_repo = Some(next.clone());
                    i += 1;
                }
            }
            i += 1;
            continue;
        }
        if a == "--depends-on" {
            i += 1;
            while i < args.len() && !args[i].starts_with("--") {
                c.depends_on.push(args[i].clone());
                i += 1;
            }
            continue;
        }
        let Some(v) = args.get(i + 1).cloned() else {
            return Err((format!("kf sp-new: {a} sem valor\n"), 2));
        };
        let bad = |a: &str| (format!("kf sp-new: valor inválido para {a}: {v}\n"), 2);
        match a {
            "--project" => {
                c.project = v
                    .replace('\\', "/")
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .to_string();
                if c.project.is_empty() || c.project == "." || c.project == ".." {
                    return Err(bad("--project"));
                }
                have_project = true;
            }
            "--slug" => c.slug = Some(v),
            "--program" => c.program = Some(v),
            "--children" => c.children = Some(v),
            "--priority" => c.priority = Some(v),
            "--ficheiros" => c.ficheiros = Some(v.parse().map_err(|_| bad(a))?),
            "--horas" => c.horas = Some(v.parse().map_err(|_| bad(a))?),
            "--passos" => c.passos = Some(v.parse().map_err(|_| bad(a))?),
            "--risco" => {
                if !["baixo", "medio", "alto"].contains(&v.as_str()) {
                    return Err(bad(a));
                }
                c.risco = v;
            }
            "--modo" => c.modo = v,
            "--michi" => c.michi = v,
            "--commit" => c.auth.commit = Some(v),
            "--push" => c.auth.push = Some(v),
            "--pr" => c.auth.pr = Some(v),
            "--merge" => c.auth.merge = Some(v),
            "--permissoes" => c.permissoes = Some(v),
            "--restricoes" => c.auth.restricoes = Some(v),
            "--gate" => c.gates.push(v),
            "--prova" => c.prova = Some(v),
            "--permitir" => c.permitir.push(v),
            "--decisao" => c.decisoes.push(v),
            "--origem" => c.origem = Some(v),
            "--perfil" => c.perfil.perfil = Some(v),
            "--max-tentativas" => c.perfil.max_tentativas = Some(v.parse().map_err(|_| bad(a))?),
            "--max-requests" => c.perfil.max_requests = Some(v.parse().map_err(|_| bad(a))?),
            "--escalar" => {
                if !["sim", "nao"].contains(&v.as_str()) {
                    return Err(bad(a));
                }
                c.perfil.escalar = Some(v);
            }
            "--parar-se" => c.perfil.parar_se = split(Some(&v)),
            "--escopo" => c.escopo = Some(v),
            "--fora-de-escopo" => c.fora = Some(v),
            "--parent" => c.parent = Some(v),
            "--root" => c.root = Some(v),
            "--date" => c.date = Some(v),
            "--substitui" => c.replaces = Some(v),
            "--forcar" => {
                if v.trim().is_empty() || multiline(&v) {
                    return Err((
                        "kf sp-new: --forcar exige um motivo numa só linha\n".into(),
                        1,
                    ));
                }
                c.force_reason = Some(v.trim().to_string());
            }
            other => return Err((format!("kf sp-new: argumento desconhecido {other}\n"), 2)),
        }
        i += 2;
    }
    if !have_project {
        return Err(("kf sp-new: falta --project\n".into(), 2));
    }
    Ok(c)
}

fn git_out(repo: &Path, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub(crate) fn check_master(project: &str, slug: &str, master_paths: &[String]) -> Res<()> {
    let pref = format!("/{project}/sp/");
    for p in master_paths {
        let name = p.rsplit('/').next().unwrap_or("");
        let hit = name == format!("{slug}.md")
            || name
                .strip_prefix(&format!("{slug}-"))
                .and_then(|r| r.strip_suffix(".md"))
                .is_some_and(date_tail_exact);
        if hit && format!("/{p}").contains(&pref) {
            return Err(format!(
                "SP '{slug}' já existe em master ({p}); git merge master"
            ));
        }
    }
    Ok(())
}

fn date_tail_exact(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn modelo_de(repo: &Path) -> Result<String, String> {
    let d = kf_modelos::load(&repo.join(".claude").join("modelos.json"))
        .map_err(|_| "desconhecido (FileNotFoundError)".to_string())?;
    let p = kf_modelos::papel(&d, "sp-autor").map_err(|_| "desconhecido (KeyError)".to_string())?;
    Ok(p["model"].as_str().unwrap_or("").to_string())
}

fn sp_author_model_with(repo: &Path, fallback: &Path) -> String {
    modelo_de(repo)
        .or_else(|e| {
            if repo == fallback {
                Err(e)
            } else {
                modelo_de(fallback)
            }
        })
        .unwrap_or_else(|e| e)
}

fn sp_author_model(repo: &Path) -> String {
    sp_author_model_with(repo, &crate::sp_resolve::code_root().join("kaizen-flow"))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let c = match parse_cli(args) {
        Ok(c) => c,
        Err((e, rc)) => return (String::new(), e, rc),
    };
    let mut err = String::new();
    let sizing = c.ficheiros.is_some() && c.horas.is_some();
    if c.priority.is_none() && !sizing {
        return (
            String::new(),
            "erro: falta --priority (ou --ficheiros e --horas, que propõem o escalão e a prioridade P2)\n".into(),
            1,
        );
    }
    let mut escalao = None;
    if let (Some(f), Some(h)) = (c.ficheiros, c.horas) {
        let limites = crate::sp_tier::Limites::carregar(
            &kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from(".")),
        );
        let e = crate::sp_tier::classificar_com(f, &c.risco, h, &limites);
        escalao = Some(e.to_string());
        err.push_str(&format!("escalão proposto: {e} (sp-escalao)\n"));
        if e != "pequena" && c.program.is_none() {
            err.push_str(&format!(
                "aviso: escalão {e}; considera --program com --children: {}\n",
                crate::sp_tier::comando(
                    e,
                    &c.project,
                    c.slug.as_deref().unwrap_or("slug"),
                    c.priority.as_deref().unwrap_or("P2")
                )
            ));
        }
        if !c.sem_aviso_janela && c.program.is_none() {
            if let Some(m) = crate::sp_tier::metrica_estourada(f, &c.risco, h, c.passos, &limites) {
                err.push_str(&format!(
                    "aviso: SP grande para uma janela ({m}); divide em filhos: {}\n",
                    crate::sp_tier::comando(
                        "grande",
                        &c.project,
                        c.slug.as_deref().unwrap_or("slug"),
                        c.priority.as_deref().unwrap_or("P2")
                    )
                ));
            }
        }
    }
    let priority = c.priority.clone().unwrap_or_else(|| "P2".into());
    let mut auth = c.auth.clone();
    if let Some(sel) = &c.permissoes {
        match permissions_for_auth(sel) {
            Ok(a) => {
                auth.commit = a.commit;
                auth.push = a.push;
                auth.pr = a.pr;
                auth.merge = a.merge;
            }
            Err(e) => return (String::new(), format!("erro: {e}\n"), 2),
        }
    }
    let repo = kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from("."));
    let root = c
        .root
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::sp_report::sp_root_of(&repo));
    let today = match c.date.as_deref() {
        Some(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Ok(t) => t,
            Err(_) => {
                return (
                    String::new(),
                    format!("kf sp-new: --date inválido '{d}' (AAAA-MM-DD)\n"),
                    1,
                )
            }
        },
        None => chrono::Local::now().date_naive(),
    };
    let fs = |n: &str| full_slug(&c.project, n, today);
    let auth = resolver_auth(&repo, &c.project, &auth);
    let fail = |mut err: String, e: String| {
        err.push_str(&format!("erro: {e}\n"));
        (String::new(), err, 1)
    };
    let full_replaces = c.replaces.as_deref().map(fs);
    let names: Option<Vec<&str>> = c
        .replaces
        .as_deref()
        .zip(full_replaces.as_deref())
        .map(|(raw, full)| vec![raw, full]);
    let parent = c.parent.as_deref().map(fs);
    let force_line = c
        .force_reason
        .as_deref()
        .map(|r| format!("limit_override: {}", crate::frontmatter::yaml_citar(r)));
    let replaced = match crate::todo_limit::admit(
        &c.project,
        parent.as_deref().filter(|_| c.program.is_none()),
        names.as_deref(),
        c.force_reason.is_some(),
    ) {
        Ok(r) => r,
        Err(e) => return fail(err, e),
    };
    let retire = |by: &str| match &replaced {
        Some(r) => crate::todo_limit::retire(r, by, &today.format("%Y-%m-%d").to_string()),
        None => Ok(()),
    };
    if let Some(prog) = &c.program {
        let Some(ch) = &c.children else {
            return fail(err, "--program exige --children".into());
        };
        let children: Children = parse_children(ch)
            .into_iter()
            .map(|(n, d)| (fs(&n), d.iter().map(|x| fs(x)).collect()))
            .collect();
        let niveis = match parse_niveis(ch) {
            Ok(n) => n.into_iter().map(|(k, v)| (fs(&k), v)).collect(),
            Err(e) => return fail(err, e),
        };
        let mut base = NewSp::new(&root, &c.project, &fs(prog), &priority, today);
        base.modo = c.modo.clone();
        base.central = Some(crate::sp_resolve::sp_root().join(&c.project).join("TODO"));
        base.auth = auth;
        base.gates = c.gates.clone();
        base.decisoes = c.decisoes.clone();
        base.michi = c.michi.clone();
        base.extra = force_line.into_iter().collect();
        return match create_program(&base, &children, &niveis) {
            Ok(paths) => {
                if let Err(e) = retire(&base.slug) {
                    return fail(err, e);
                }
                if c.modo != "auto" {
                    err.push_str("aviso: programa em modo: manual; o SP avança a cada pergunta/commit. Para uma fila sem paragens: --modo auto --commit auto\n");
                }
                let out: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                (format!("{}\n", out.join("\n")), err, 0)
            }
            Err(e) => fail(err, e),
        };
    }
    let Some(slug) = c.slug.as_deref().map(fs) else {
        return fail(err, "indicar --slug (ou --program com --children)".into());
    };
    let deps: Vec<String> = c.depends_on.iter().map(|d| fs(d)).collect();
    let atras = git_out(&repo, &["rev-list", "--count", "HEAD..master"])
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    if atras > 0 {
        err.push_str(&format!(
            "aviso: ramo {atras} commits atrás de master; git merge master\n"
        ));
    }
    let master_paths: Vec<String> = git_out(&repo, &["ls-tree", "-r", "--name-only", "master"])
        .map(|s| s.lines().map(String::from).collect())
        .unwrap_or_default();
    if let Err(e) = check_master(&c.project, &slug, &master_paths) {
        return fail(err, e);
    }
    if let Err(e) = check_links(&root, &c.project, parent.as_deref(), &deps) {
        return fail(err, e);
    }
    let mut n = NewSp::new(&root, &c.project, &slug, &priority, today);
    n.central = Some(crate::sp_resolve::sp_root().join(&c.project).join("TODO"));
    n.parent = parent.clone();
    n.depends_on = deps.clone();
    n.modo = c.modo.clone();
    n.auth = auth;
    n.gates = c.gates.clone();
    n.prova = c.prova.clone();
    n.perfil = Perfil {
        parar_se: c.perfil.parar_se.clone(),
        ..c.perfil.clone()
    };
    n.escopo = split(c.escopo.as_deref());
    n.fora_de_escopo = split(c.fora.as_deref());
    n.permitir = c.permitir.clone();
    n.decisoes = c.decisoes.clone();
    n.michi = c.michi.clone();
    n.escalao = escalao;
    n.ui = c.ui;
    n.origem = c.origem.clone();
    n.extra = force_line.into_iter().collect();
    n.docs = c.docs;
    n.docs_repo = c.docs_repo.clone().map(PathBuf::from);
    if n.docs {
        err.extend(n.apply_docs());
    }
    let path = match create(&n) {
        Ok(p) => p,
        Err(e) => return fail(err, e),
    };
    if let Err(e) = retire(&slug) {
        return fail(err, e);
    }
    if let Some(p) = &parent {
        if let Err(e) = link_parent(&root, &c.project, p, &slug, &deps) {
            return fail(err, e);
        }
    }
    if let Ok(texto) = std::fs::read_to_string(&path) {
        let fm = crate::frontmatter::parse(&texto)
            .unwrap_or_else(|_| crate::frontmatter::Frontmatter::default());
        for e in crate::schema::errors_new(&fm, &texto) {
            err.push_str(&format!("aviso: {e}\n"));
        }
    }
    err.push_str(&format!(
        "merge: {} (destino {})\n",
        n.auth.merge.as_deref().unwrap_or("nunca"),
        c.project
    ));
    err.push_str(&format!(
        "modelo sp-autor (painel kf sp-autor que preenche o SP): {}\n",
        sp_author_model(&repo)
    ));
    (format!("{}\n", path.display()), err, 0)
}

pub const PERMISSOES: [&str; 4] = ["commit", "push", "pr", "merge"];

pub fn merge_default(project: &str) -> Option<&'static str> {
    match project {
        "kaizen-flow" | "kaizenflow" => Some("auto"),
        "atlas" | "foodlister" => Some("nunca"),
        _ => None,
    }
}

pub fn permissions_for_auth(selecao: &str) -> Res<Auth> {
    let itens: std::collections::BTreeSet<String> = selecao
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if itens.is_empty() {
        return Err("--permissoes vazio (all|nenhuma|commit,push,pr,merge)".into());
    }
    let invalidos: Vec<&String> = itens
        .iter()
        .filter(|i| !PERMISSOES.contains(&i.as_str()) && *i != "all" && *i != "nenhuma")
        .collect();
    if !invalidos.is_empty() {
        let l: Vec<&str> = invalidos.iter().map(|s| s.as_str()).collect();
        return Err(format!(
            "--permissoes inválido: {} (all|nenhuma|{})",
            l.join(", "),
            PERMISSOES.join(",")
        ));
    }
    let marcada = |k: &str| itens.contains("all") || itens.contains(k);
    let v = |k: &str| Some(if marcada(k) { "auto" } else { "nunca" }.to_string());
    for w in PERMISSOES.windows(2) {
        if marcada(w[1]) && !marcada(w[0]) {
            return Err(format!(
                "--permissoes: {} exige {} (merge ⇒ pr ⇒ push ⇒ commit)",
                w[1], w[0]
            ));
        }
    }
    Ok(Auth {
        commit: v("commit"),
        push: v("push"),
        pr: v("pr"),
        merge: v("merge"),
        restricoes: None,
    })
}

pub fn resolver_auth(config_repo: &Path, project: &str, auth: &Auth) -> Auth {
    let cfg = kf_config::ler(config_repo);
    let mut out: std::collections::BTreeMap<&str, String> = std::collections::BTreeMap::new();
    for v in [
        kf_config::autorizacoes(&cfg, project),
        kf_config::method_authorizations(&cfg, "feature"),
    ] {
        if let serde_json::Value::Object(m) = v {
            for k in PERMISSOES {
                if let Some(s) = m.get(k).and_then(|x| x.as_str()) {
                    out.insert(k, s.to_string());
                }
            }
        }
    }
    let explicit = [
        ("commit", &auth.commit),
        ("push", &auth.push),
        ("pr", &auth.pr),
        ("merge", &auth.merge),
    ];
    for (k, v) in explicit {
        if let Some(v) = v {
            out.insert(k, v.clone());
        }
    }
    if auth.merge.is_none() {
        if let Some(d) = merge_default(project) {
            out.insert("merge", d.into());
        }
    }
    let has = |a: &Option<String>| a.is_some();
    let get = |o: &std::collections::BTreeMap<&str, String>, k: &str| {
        o.get(k).cloned().unwrap_or_default()
    };
    if !has(&auth.push) && get(&out, "commit") == "nunca" {
        out.insert("push", "nunca".into());
    }
    if !has(&auth.pr) && get(&out, "push") != "auto" {
        out.insert("pr", "nunca".into());
    }
    if !has(&auth.merge) && get(&out, "pr") != "auto" {
        out.insert("merge", "nunca".into());
    }
    Auth {
        commit: out.get("commit").cloned(),
        push: out.get("push").cloned(),
        pr: out.get("pr").cloned(),
        merge: out.get("merge").cloned(),
        restricoes: auth.restricoes.clone(),
    }
}

#[cfg(test)]
mod modelo_tests {
    use super::*;

    fn repo_com(dir: &Path, model: &str) {
        let d = dir.join(".claude");
        std::fs::create_dir_all(&d).unwrap();
        let j = format!(r#"{{"papeis":{{"sp-autor":{{"model":"{model}"}}}}}}"#);
        std::fs::write(d.join("modelos.json"), j).unwrap();
    }

    #[test]
    fn fallback_quando_projeto_sem_modelos() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        repo_com(&b, "m-kf");
        assert_eq!(sp_author_model_with(&a, &b), "m-kf");
    }

    #[test]
    fn aviso_quando_falta_nos_dois() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert_eq!(
            sp_author_model_with(&a, &b),
            "desconhecido (FileNotFoundError)"
        );
    }

    #[test]
    fn projeto_tem_prioridade() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        repo_com(&a, "m-proj");
        repo_com(&b, "m-kf");
        assert_eq!(sp_author_model_with(&a, &b), "m-proj");
    }

    #[test]
    fn gates_com_especiais_geram_yaml_valido_e_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        std::fs::create_dir_all(root.join("proj")).unwrap();
        let mut n = NewSp::new(
            root,
            "proj",
            "sp-x",
            "P3",
            chrono::NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(),
        );
        n.central = Some(root.join("central"));
        std::fs::create_dir_all(root.join("central")).unwrap();
        n.gates = vec![
            "cargo test: fast".into(),
            "echo 'x' y".into(),
            "npm test # nota".into(),
        ];
        let path = create(&n).unwrap();
        let texto = std::fs::read_to_string(&path).unwrap();
        let fm = crate::frontmatter::parse(&texto).unwrap();
        assert!(fm.tem("status"));
        let gates = crate::gates::parse_gates(&texto);
        let cmds: Vec<&str> = gates.iter().map(|g| g.cmd.as_str()).collect();
        assert_eq!(
            cmds,
            vec!["cargo test: fast", "echo 'x' y", "npm test # nota"]
        );
        assert!(texto.contains("  - cmd: 'cargo test: fast'\n"));
        assert!(texto.contains("  - cmd: 'echo ''x'' y'\n"));
        assert!(texto.contains("  - cmd: 'npm test # nota'\n"));
    }
}
