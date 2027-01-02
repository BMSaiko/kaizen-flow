//! `kf sp-list`: porte de `core/scripts/sp-list.py` (lista de SPs pendentes, vista agrupada, `--flat`, `--tree-closed`).
//!
//! Só `--tipo sp`. Sem `--root` usa a raiz do repositório. A data de hoje vem de `KF_HOJE` (AAAA-MM-DD) ou do relógio.

use crate::frontmatter::{parse, parse_list};
use crate::pyargs::{parse as parse_args, Args, Opt, AJUDA};
use crate::pytext::{is_space, splitlines, universal_newlines};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Data civil (ano, mês, dia); a ordem derivada é a cronológica.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Data(pub i32, pub u32, pub u32);

const DATA_MIN: Data = Data(1, 1, 1);

impl Data {
    fn valida(self) -> bool {
        let Data(y, m, d) = self;
        let bissexto = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let dm = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u32::from(bissexto),
            _ => return false,
        };
        (1..=9999).contains(&y) && (1..=dm).contains(&d)
    }

    /// Dias desde 1970-01-01.
    pub(crate) fn dias(self) -> i64 {
        let Data(y, m, d) = self;
        let y = i64::from(y) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (i64::from(m) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// `AAAA-MM-DD` dos segundos desde a época (UTC).
    pub fn de_epoca(segundos: u64) -> Data {
        let z = (segundos / 86_400) as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let y = (yoe + era * 400) as i32 + i32::from(m <= 2);
        Data(y, m, d)
    }

    /// `AAAA-MM-DD` estrito (como `date.fromisoformat`).
    pub fn iso(s: &str) -> Option<Data> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let n = |a: usize, z: usize| {
            s.get(a..z)
                .filter(|t| t.bytes().all(|c| c.is_ascii_digit()))
                .and_then(|t| t.parse::<u32>().ok())
        };
        let d = Data(n(0, 4)? as i32, n(5, 7)?, n(8, 10)?);
        d.valida().then_some(d)
    }
}

impl std::fmt::Display for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.0, self.1, self.2)
    }
}

/// Ambiente de uma corrida: hoje e se pinta (cor).
#[derive(Clone, Copy)]
pub struct Ctx {
    pub hoje: Data,
    pub cor: bool,
}

/// Um SP lido do vault.
#[derive(Clone, Debug, PartialEq)]
pub struct Sp {
    pub slug: String,
    pub status: String,
    pub priority: String,
    pub created: Option<Data>,
    pub project: String,
    pub warning: String,
    pub origin: String,
    pub parent: String,
    pub depends_on: Vec<String>,
    pub kind: String,
    pub path: PathBuf,
}

const FOLDERS: [&str; 3] = ["TODO", "Doing", "Done"];

fn state_order(s: &str) -> u8 {
    match s {
        "Doing" => 0,
        "TODO" => 1,
        _ => 2,
    }
}

/// Primeira data `AAAA-MM-DD` válida do texto (a primeira ocorrência, como `DATE_RE.search`).
pub(crate) fn parse_date(valor: &str) -> Option<Data> {
    let b = valor.as_bytes();
    let dig = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (0..b.len())
        .find(|&i| {
            (0..10).all(|k| {
                if k == 4 || k == 7 {
                    b.get(i + k) == Some(&b'-')
                } else {
                    dig(i + k)
                }
            })
        })
        .and_then(|i| {
            let t = |a: usize, z: usize| valor[i + a..i + z].parse::<u32>().ok();
            let d = Data(t(0, 4)? as i32, t(5, 7)?, t(8, 10)?);
            d.valida().then_some(d)
        })
}

fn holds_no_sps(name: &str, dir: &Path) -> bool {
    name == "node_modules" || name == ".git" || dir.join("CACHEDIR.TAG").is_file()
}

fn caminhos(dir: &Path, rel: &mut Vec<String>, out: &mut Vec<(Vec<String>, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        let (dir_ok, link) = (p.is_dir(), e.file_type().is_ok_and(|t| t.is_symlink()));
        if dir_ok {
            if !link && !holds_no_sps(&nome, &p) {
                rel.push(nome);
                caminhos(&p, rel, out);
                rel.pop();
            }
        } else if nome.ends_with(".md") {
            let mut r = rel.clone();
            r.push(nome);
            out.push((r, p));
        }
    }
}

/// SPs sob `root` (TODO/Doing, mais Done com `incluir_done`), pela ordem dos caminhos; avisos de leitura em `avisos`.
pub fn collect(root: &Path, incluir_done: bool, avisos: &mut String) -> Vec<Sp> {
    let pastas = if incluir_done {
        &FOLDERS[..]
    } else {
        &FOLDERS[..2]
    };
    let mut todos = Vec::new();
    caminhos(root, &mut Vec::new(), &mut todos);
    todos.sort_by(|a, b| a.0.cmp(&b.0));
    let mut sps = Vec::new();
    for (parts, path) in todos {
        let n = parts.len();
        if parts.iter().any(|p| p == "arquivo")
            || n < 3
            || parts[n - 3] != "sp"
            || !pastas.contains(&parts[n - 2].as_str())
            || parts[n - 1] == "MOC.md"
        {
            continue;
        }
        let nome = &parts[n - 1];
        let texto = match fs::read(&path) {
            Ok(b) => match String::from_utf8(b) {
                Ok(t) => universal_newlines(&t),
                Err(_) => {
                    avisos.push_str(&format!("aviso: {nome} ignorado (UnicodeDecodeError)\n"));
                    continue;
                }
            },
            Err(_) => {
                avisos.push_str(&format!("aviso: {nome} ignorado (OSError)\n"));
                continue;
            }
        };
        let fm = parse(&texto).unwrap_or_default();
        let folder = parts[n - 2].clone();
        let warning = if fm.tem("status") && fm.texto("status") != folder {
            "⚠ status≠pasta"
        } else {
            ""
        };
        let priority = fm.texto("priority").to_uppercase();
        let stem = match nome.strip_suffix(".md") {
            Some(s) if !s.is_empty() => s,
            _ => nome,
        };
        sps.push(Sp {
            slug: if fm.tem("slug") {
                fm.texto("slug").to_string()
            } else {
                stem.to_string()
            },
            status: folder,
            priority: if ["P1", "P2", "P3", "P4"].contains(&priority.as_str()) {
                priority
            } else {
                "P3".to_string()
            },
            created: parse_date(fm.texto("created")),
            project: if fm.tem("project") {
                fm.texto("project").to_string()
            } else {
                "-".to_string()
            },
            warning: warning.to_string(),
            origin: String::new(),
            parent: fm.texto("parent").to_string(),
            depends_on: parse_list(fm.get("depends_on")),
            kind: fm.texto("kind").to_string(),
            path,
        });
    }
    sps
}

fn collect_all(_root: &Path, incluir_done: bool, _avisos: &mut String) -> Vec<Sp> {
    let cache = crate::sp_cache::cache_dir_efetivo();
    crate::sp_cache::prune_orphans_throttled(&cache);
    let mut sps = crate::sp_resolve::central_sps_cached(&cache);
    if !incluir_done {
        sps.retain(|s| s.status != "Done");
    }
    sps
}

fn created_key(sp: &Sp) -> (bool, Data) {
    (sp.created.is_none(), sp.created.unwrap_or(DATA_MIN))
}

/// Ordena `sps` (índices) por `chave` (`status`|`priority`|`created`); estável também com `reverse`.
pub fn sort_idx(sps: &[Sp], idx: &[usize], chave: &str, reverse: bool) -> Vec<usize> {
    let mut v = idx.to_vec();
    let cmp = |a: &usize, b: &usize| {
        let (x, y) = (&sps[*a], &sps[*b]);
        let (ex, ey) = (state_order(&x.status), state_order(&y.status));
        let o = match chave {
            "priority" => (&x.priority, ex, created_key(x)).cmp(&(&y.priority, ey, created_key(y))),
            "created" => (created_key(x), ex, &x.priority).cmp(&(created_key(y), ey, &y.priority)),
            _ => (ex, &x.priority, created_key(x)).cmp(&(ey, &y.priority, created_key(y))),
        };
        if reverse {
            o.reverse()
        } else {
            o
        }
    };
    v.sort_by(cmp);
    v
}

fn todos(sps: &[Sp]) -> Vec<usize> {
    (0..sps.len()).collect()
}

fn fmt_created(sp: &Sp, hoje: Data) -> String {
    match sp.created {
        Some(c) => format!("{c} ({}d)", hoje.dias() - c.dias()),
        None => "?".to_string(),
    }
}

fn ljust(s: &str, w: usize) -> String {
    let n = s.chars().count();
    format!("{s}{}", " ".repeat(w.saturating_sub(n)))
}

fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

fn render(sps: &[Sp], idx: &[usize], hoje: Data) -> String {
    let mut rows: Vec<[String; 6]> =
        vec![["#", "Estado", "Prio", "Criado", "Projeto", "Slug"].map(String::from)];
    for (i, &k) in idx.iter().enumerate() {
        let sp = &sps[k];
        let slug = format!("{} {} {}", sp.slug, sp.warning, sp.origin);
        rows.push([
            (i + 1).to_string(),
            sp.status.clone(),
            sp.priority.clone(),
            fmt_created(sp, hoje),
            sp.project.clone(),
            strip_py(&slug).to_string(),
        ]);
    }
    let w: Vec<usize> = (0..6)
        .map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0))
        .collect();
    rows.iter()
        .map(|r| {
            rstrip(
                &r.iter()
                    .enumerate()
                    .map(|(c, x)| ljust(x, w[c]))
                    .collect::<Vec<_>>()
                    .join(" "),
            )
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_py(s: &str) -> &str {
    crate::pytext::strip(s)
}

pub type Grupo = (usize, Vec<(usize, Vec<String>)>);

fn por_cumprir(feitos: &HashSet<(&str, &str)>, sp: &Sp) -> Vec<String> {
    sp.depends_on
        .iter()
        .filter(|d| !feitos.contains(&(sp.project.as_str(), d.as_str())))
        .cloned()
        .collect()
}

/// Agrupa por `parent`; `sps` inclui Done. Devolve (grupos mãe+filhos, soltos) como índices.
pub fn build_tree(sps: &[Sp]) -> (Vec<Grupo>, Vec<usize>) {
    let feitos: HashSet<(&str, &str)> = sps
        .iter()
        .filter(|s| s.status == "Done")
        .map(|s| (s.project.as_str(), s.slug.as_str()))
        .collect();
    let mut maes: BTreeMap<(&str, &str), Option<usize>> = BTreeMap::new();
    for (i, s) in sps.iter().enumerate().filter(|(_, s)| s.kind == "program") {
        maes.insert((&s.project, &s.slug), Some(i));
    }
    for s in sps.iter().filter(|s| !s.parent.is_empty()) {
        maes.insert(
            (&s.project, &s.parent),
            sps.iter()
                .position(|m| m.project == s.project && m.slug == s.parent),
        );
    }
    let mut por_slug: HashMap<(&str, &str), usize> = HashMap::new();
    for (i, s) in sps.iter().enumerate() {
        por_slug.insert((&s.project, &s.slug), i);
    }
    fn profundidade(
        sps: &[Sp],
        por_slug: &HashMap<(&str, &str), usize>,
        i: usize,
        visto: &mut Vec<String>,
    ) -> i64 {
        let sp = &sps[i];
        if visto.contains(&sp.slug) {
            return 0;
        }
        visto.push(sp.slug.clone());
        let m = sp
            .depends_on
            .iter()
            .filter_map(|d| por_slug.get(&(sp.project.as_str(), d.as_str())))
            .map(|&j| profundidade(sps, por_slug, j, visto))
            .max()
            .unwrap_or(-1);
        visto.pop();
        1 + m
    }
    let (mut grupos, mut usados) = (Vec::new(), HashSet::new());
    for mae in maes.values().flatten().copied() {
        let m = &sps[mae];
        let mut filhos: Vec<usize> = (0..sps.len())
            .filter(|&i| {
                sps[i].project == m.project && sps[i].parent == m.slug && sps[i].slug != m.slug
            })
            .collect();
        let chave: HashMap<usize, i64> = filhos
            .iter()
            .map(|&i| (i, profundidade(sps, &por_slug, i, &mut Vec::new())))
            .collect();
        filhos.sort_by(|&a, &b| {
            (chave[&a], created_key(&sps[a]), &sps[a].slug).cmp(&(
                chave[&b],
                created_key(&sps[b]),
                &sps[b].slug,
            ))
        });
        usados.insert(mae);
        usados.extend(filhos.iter().copied());
        grupos.push((
            mae,
            filhos
                .iter()
                .map(|&i| (i, por_cumprir(&feitos, &sps[i])))
                .collect(),
        ));
    }
    (
        grupos,
        (0..sps.len()).filter(|i| !usados.contains(i)).collect(),
    )
}

fn icone(status: &str) -> &'static str {
    match status {
        "Doing" => "▶",
        "TODO" => "○",
        _ => "✔",
    }
}

fn barra(feitos: usize, total: usize) -> String {
    let n = if total == 0 {
        0
    } else {
        (10.0 * feitos as f64 / total as f64).round_ties_even() as usize
    };
    format!("{}{}", "▰".repeat(n), "▱".repeat(10 - n))
}

fn curtas(unmet: &[String]) -> String {
    let mut s = unmet.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
    if unmet.len() > 2 {
        s.push_str(&format!(" +{}", unmet.len() - 2));
    }
    s
}

fn pinta(texto: &str, codigos: &[&str], cor: bool) -> String {
    if !codigos.is_empty() && cor {
        format!("\x1b[{}m{texto}\x1b[0m", codigos.join(";"))
    } else {
        texto.to_string()
    }
}

fn state_style(s: &str) -> Vec<&'static str> {
    match s {
        "Doing" => vec!["1", "32"],
        "TODO" => vec![],
        _ => vec!["2"],
    }
}

fn estilo_prio(p: &str) -> Vec<&'static str> {
    match p {
        "P1" => vec!["1", "31"],
        "P2" => vec!["33"],
        "P3" => vec!["2"],
        _ => vec![],
    }
}

struct Linha {
    icone: &'static str,
    status: String,
    prio: String,
    rotulo: String,
    criado: String,
    projeto: String,
    nota: String,
}

fn render_rows(rows: &[Option<Linha>], cor: bool) -> String {
    let reais: Vec<&Linha> = rows.iter().flatten().collect();
    if reais.is_empty() {
        return String::new();
    }
    let w = |f: fn(&Linha) -> &str| {
        reais
            .iter()
            .map(|r| f(r).chars().count())
            .max()
            .unwrap_or(0)
    };
    let (ws, wd, wp) = (w(|r| &r.rotulo), w(|r| &r.criado), w(|r| &r.projeto));
    let mut linhas = Vec::new();
    for r in rows {
        let Some(r) = r else {
            linhas.push(String::new());
            continue;
        };
        let mae = (!r.rotulo.starts_with("├─")
            && !r.rotulo.starts_with("└─")
            && !r.projeto.is_empty()
            && r.nota.ends_with("feitos"))
            || r.nota.contains("pronto para fechar");
        let nota = if r.nota.starts_with("aguarda") {
            pinta(&r.nota, &["2"], cor)
        } else {
            r.nota.clone()
        };
        let partes = [
            pinta(
                &format!("{} {}", r.icone, ljust(&r.status, 5)),
                &state_style(&r.status),
                cor,
            ),
            pinta(&r.prio, &estilo_prio(&r.prio), cor),
            pinta(&ljust(&r.rotulo, ws), if mae { &["1"] } else { &[] }, cor),
            pinta(&ljust(&r.criado, wd), &["2"], cor),
            pinta(&ljust(&r.projeto, wp), &["36"], cor),
            nota,
        ];
        linhas.push(rstrip(&partes.join("  ")).to_string());
    }
    linhas.join("\n")
}

fn render_tree(
    sps: &[Sp],
    grupos: &[Grupo],
    soltos: &[usize],
    visivel: &dyn Fn(&Sp) -> bool,
    ctx: Ctx,
) -> String {
    let mut rows: Vec<Option<Linha>> = Vec::new();
    for (mae, filhos) in grupos {
        let m = &sps[*mae];
        let mostrados: Vec<&(usize, Vec<String>)> =
            filhos.iter().filter(|(i, _)| visivel(&sps[*i])).collect();
        if mostrados.is_empty() && !visivel(m) {
            continue;
        }
        let feitos = filhos
            .iter()
            .filter(|(i, _)| sps[*i].status == "Done")
            .count();
        let mut nota = format!(
            "{} {}/{} feitos",
            barra(feitos, filhos.len()),
            feitos,
            filhos.len()
        );
        if !filhos.is_empty() && feitos == filhos.len() && m.status != "Done" {
            nota.push_str(" · pronto para fechar");
        }
        if !rows.is_empty() {
            rows.push(None);
        }
        rows.push(Some(Linha {
            icone: icone(&m.status),
            status: m.status.clone(),
            prio: m.priority.clone(),
            rotulo: m.slug.clone(),
            criado: fmt_created(m, ctx.hoje),
            projeto: m.project.clone(),
            nota,
        }));
        for (k, (i, unmet)) in mostrados.iter().enumerate() {
            let sp = &sps[*i];
            let ramo = if k == mostrados.len() - 1 {
                "└─"
            } else {
                "├─"
            };
            let nota = if !unmet.is_empty() && sp.status != "Done" {
                format!("aguarda: {}", curtas(unmet))
            } else {
                String::new()
            };
            rows.push(Some(Linha {
                icone: icone(&sp.status),
                status: sp.status.clone(),
                prio: sp.priority.clone(),
                rotulo: format!("{ramo} {}", sp.slug),
                criado: fmt_created(sp, ctx.hoje),
                projeto: String::new(),
                nota,
            }));
        }
    }
    if !soltos.is_empty() && matches!(rows.last(), Some(Some(_))) {
        rows.push(None);
    }
    for &i in soltos.iter().filter(|&&i| visivel(&sps[i])) {
        let sp = &sps[i];
        rows.push(Some(Linha {
            icone: icone(&sp.status),
            status: sp.status.clone(),
            prio: sp.priority.clone(),
            rotulo: sp.slug.clone(),
            criado: fmt_created(sp, ctx.hoje),
            projeto: sp.project.clone(),
            nota: sp.warning.clone(),
        }));
    }
    if matches!(rows.last(), Some(None)) {
        rows.pop();
    }
    render_rows(&rows, ctx.cor)
}

/// (elegíveis, bloqueados com dependências por cumprir), por ordem de estado/prioridade/idade.
pub fn eligibility(sps: &[Sp]) -> (Vec<usize>, Vec<(usize, Vec<String>)>) {
    let feitos: HashSet<(&str, &str)> = sps
        .iter()
        .filter(|s| s.status == "Done")
        .map(|s| (s.project.as_str(), s.slug.as_str()))
        .collect();
    let (mut ok, mut bloq) = (Vec::new(), Vec::new());
    for i in sort_idx(sps, &todos(sps), "status", false) {
        let sp = &sps[i];
        if sp.status == "Done" || sp.kind == "program" {
            continue;
        }
        let u = por_cumprir(&feitos, sp);
        if u.is_empty() {
            ok.push(i)
        } else {
            bloq.push((i, u))
        }
    }
    (ok, bloq)
}

const MAX_LINES: i64 = 40;
const MAX_BLOCKED: usize = 5;

fn next_block(sps: &[Sp], tudo: bool) -> Vec<String> {
    let (ok, bloq) = eligibility(sps);
    if ok.is_empty() && bloq.is_empty() {
        return Vec::new();
    }
    let mut l = vec![match ok.first() {
        Some(&i) => format!(
            "Próximo: {} ({} {}, {}, {})",
            sps[i].slug,
            icone(&sps[i].status),
            sps[i].status,
            sps[i].priority,
            sps[i].project
        ),
        None => "Próximo: nenhum elegível".to_string(),
    }];
    if !bloq.is_empty() {
        l.push(format!("Bloqueados ({}):", bloq.len()));
        let n = if tudo {
            bloq.len()
        } else {
            bloq.len().min(MAX_BLOCKED)
        };
        l.extend(
            bloq[..n]
                .iter()
                .map(|(i, u)| format!("  {} ← {}", sps[*i].slug, u.join(", "))),
        );
        if n < bloq.len() {
            l.push(format!("  … +{} (--tudo)", bloq.len() - n));
        }
    }
    l
}

fn clip(linhas: Vec<String>, budget: i64, tudo: bool) -> Vec<String> {
    let n = linhas.len() as i64;
    if tudo || n <= budget {
        return linhas;
    }
    let mut v: Vec<String> = linhas
        .into_iter()
        .take((budget - 1).max(0) as usize)
        .collect();
    v.push(format!("… +{} linhas (--tudo)", n - budget + 1));
    v
}

fn summary(sps: &[Sp], idx: &[usize]) -> String {
    let c = |s: &str| idx.iter().filter(|&&i| sps[i].status == s).count();
    let avisos = idx.iter().filter(|&&i| !sps[i].warning.is_empty()).count();
    format!(
        "{} TODO, {} Doing, {} {}",
        c("TODO"),
        c("Doing"),
        avisos,
        if avisos == 1 { "aviso" } else { "avisos" }
    )
}

struct Opcoes {
    sort: String,
    reverse: bool,
    project: String,
    status: String,
    all: bool,
    tudo: bool,
}

fn main_tree(root: &Path, o: &Opcoes, ctx: Ctx, avisos: &mut String) -> String {
    let todo = collect_all(root, true, avisos);
    let sps: Vec<Sp> = if o.project.is_empty() {
        todo
    } else {
        todo.into_iter()
            .filter(|s| s.project == o.project)
            .collect()
    };
    let (grupos, soltos) = build_tree(&sps);
    let soltos = sort_idx(&sps, &soltos, &o.sort, o.reverse);
    let maes: Vec<usize> = grupos.iter().map(|g| g.0).collect();
    let ordem = sort_idx(&sps, &maes, &o.sort, o.reverse);
    let mut grupos = grupos;
    grupos.sort_by_key(|g| ordem.iter().position(|&m| m == g.0));
    let visivel = |s: &Sp| {
        (o.all || s.status != "Done")
            && (o.status.is_empty() || s.status.to_lowercase() == o.status)
    };
    let mut cab = next_block(&sps, o.tudo);
    let vis: Vec<usize> = (0..sps.len()).filter(|&i| visivel(&sps[i])).collect();
    let rodape = summary(&sps, &vis);
    let texto = render_tree(&sps, &grupos, &soltos, &visivel, ctx);
    let mut corpo: Vec<String> = splitlines(&texto).into_iter().map(String::from).collect();
    if corpo.is_empty() {
        corpo.push(String::new());
    }
    if !cab.is_empty() {
        cab.push(String::new());
    }
    let limits = crate::todo_limit::summary_line(&sps);
    let budget = MAX_LINES - cab.len() as i64 - 1 - i64::from(limits.is_some());
    let mut tudo = cab;
    tudo.extend(clip(corpo, budget, o.tudo));
    tudo.extend(limits);
    tudo.push(rodape);
    format!("{}\n", tudo.join("\n"))
}

fn tree_closed(
    root: &Path,
    slug: &str,
    repo: &Path,
    project: &str,
    avisos: &mut String,
) -> (i32, String) {
    let todo = collect_all(root, true, avisos);
    let sps: Vec<Sp> = if project.is_empty() {
        todo
    } else {
        todo.into_iter().filter(|s| s.project == project).collect()
    };
    let mut por_slug: HashMap<&str, usize> = HashMap::new();
    for (i, s) in sps.iter().enumerate() {
        por_slug.insert(&s.slug, i);
    }
    let Some(&no) = por_slug.get(slug) else {
        return (2, format!("slug desconhecido: {slug}\n"));
    };
    let (mut topo, mut vistos) = (no, HashSet::from([sps[no].slug.clone()]));
    while let Some(&p) = por_slug.get(sps[topo].parent.as_str()) {
        if vistos.contains(&sps[topo].parent) {
            break;
        }
        topo = p;
        vistos.insert(sps[topo].slug.clone());
    }
    let (mut arvore, mut fila) = (Vec::new(), vec![topo]);
    while !fila.is_empty() {
        let cur = fila.remove(0);
        arvore.push(cur);
        let novos: Vec<usize> = (0..sps.len())
            .filter(|i| sps[*i].parent == sps[cur].slug && !arvore.contains(i) && !fila.contains(i))
            .collect();
        fila.extend(novos);
    }
    let mut falhas: Vec<String> = arvore
        .iter()
        .filter(|&&i| sps[i].status != "Done")
        .map(|&i| format!("por fechar: {} ({})", sps[i].slug, sps[i].status))
        .collect();
    falhas.extend(
        arvore
            .iter()
            .filter(|&&i| !sps[i].warning.is_empty())
            .map(|&i| format!("{}: {}", sps[i].slug, sps[i].warning)),
    );
    let feitos: HashSet<&str> = arvore
        .iter()
        .filter(|&&i| sps[i].status == "Done")
        .map(|&i| sps[i].slug.as_str())
        .collect();
    for &i in &arvore {
        falhas.extend(
            sps[i]
                .depends_on
                .iter()
                .filter(|d| !feitos.contains(d.as_str()) && por_slug.contains_key(d.as_str()))
                .map(|d| format!("{}: dependência por cumprir ({d})", sps[i].slug)),
        );
    }
    let commit = fs::read_dir(repo).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("COMMIT_") && n.ends_with(".md")
        })
    });
    if !commit {
        falhas.push("sem COMMIT_*.md gerado".to_string());
    }
    for &i in &arvore {
        falhas.extend(
            sps[i]
                .depends_on
                .iter()
                .filter(|d| !por_slug.contains_key(d.as_str()))
                .map(|d| format!("{}: dependência inexistente ({d})", sps[i].slug)),
        );
    }
    let mut l = vec![format!(
        "árvore de {}: {}",
        sps[topo].slug,
        arvore
            .iter()
            .map(|&i| sps[i].slug.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )];
    l.extend(falhas.iter().map(|f| format!("✘ {f}")));
    l.push(
        if falhas.is_empty() {
            "ÁRVORE FECHADA"
        } else {
            "ÁRVORE NÃO FECHADA: não propor commit"
        }
        .to_string(),
    );
    (i32::from(!falhas.is_empty()), format!("{}\n", l.join("\n")))
}

fn erro(msg: &str) -> (String, String, i32) {
    (String::new(), format!("usage: kf sp-list [-h] [--tree-closed SLUG] [--sort {{priority,created,status}}] [--reverse] [--project PROJECT] [--status {{todo,doing}}] [--all] [--flat] [--tudo] [--tree] [--tipo {{sp,dr,dp}}] [--repo REPO] [--root ROOT] [--json]\nkf sp-list: error: {msg}\n"), 2)
}

fn escolha(v: Option<&str>, nome: &str, validos: &[&str]) -> Result<(), String> {
    match v {
        Some(x) if !validos.contains(&x) => Err(format!(
            "argument --{nome}: invalid choice: '{x}' (choose from {})",
            validos
                .iter()
                .map(|y| format!("'{y}'"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        _ => Ok(()),
    }
}

type Exit = (String, String, i32);

fn options() -> [Opt; 13] {
    [
        Opt::value("tree-closed"),
        Opt::value("repo"),
        Opt::value("sort"),
        Opt::switch("reverse"),
        Opt::value("project"),
        Opt::value("status"),
        Opt::switch("all"),
        Opt::switch("flat"),
        Opt::switch("tudo"),
        Opt::switch("tree"),
        Opt::value("tipo"),
        Opt::switch("json"),
        Opt::value("root"),
    ]
}

fn parse_list_args(args: &[String]) -> Result<Args, Exit> {
    let a = match parse_args(args, &options(), &[], 0, 0) {
        Ok(a) => a,
        Err(e) if e == AJUDA => {
            return Err(("usage: kf sp-list [-h] ...\n".to_string(), String::new(), 0))
        }
        Err(e) => return Err(erro(&e)),
    };
    escolha(a.get("sort"), "sort", &["priority", "created", "status"])
        .and_then(|()| escolha(a.get("status"), "status", &["todo", "doing"]))
        .and_then(|()| escolha(a.get("tipo"), "tipo", &["sp", "dr", "dp"]))
        .map_err(|e| erro(&e))?;
    if a.get("tipo").is_some_and(|t| t != "sp") {
        return Err(usage_failure(
            "kf sp-list: só --tipo sp (dr|dp ficam no Python)\n",
        ));
    }
    Ok(a)
}

fn usage_failure(message: &str) -> Exit {
    (String::new(), message.to_string(), 2)
}

struct Roots {
    root: PathBuf,
    default_repo: Option<PathBuf>,
}

fn resolve_roots(a: &Args) -> Result<Roots, Exit> {
    let explicit_root = a.get("root").is_some();
    let default_repo = if explicit_root && a.get("tree-closed").is_none_or(str::is_empty) {
        None
    } else {
        crate::sp_report::repo_root()
    };
    let root = match (a.get("root"), &default_repo) {
        (Some(r), _) => PathBuf::from(r),
        (None, Some(r)) => crate::sp_report::sp_root_of(r),
        (None, None) => {
            return Err(usage_failure(
                "kf sp-list: sem --root e fora de um repositório\n",
            ))
        }
    };
    Ok(Roots { root, default_repo })
}

fn closed_tree(a: &Args, roots: &Roots, slug: &str) -> Exit {
    let repo = match (a.get("repo"), &roots.default_repo) {
        (Some(r), _) => PathBuf::from(r),
        (None, Some(r)) => r.clone(),
        (None, None) => {
            return usage_failure("kf sp-list: --tree-closed sem --repo e fora de um repositório\n")
        }
    };
    let mut avisos = String::new();
    let project = a.get("project").unwrap_or("");
    let (rc, out) = tree_closed(&roots.root, slug, &repo, project, &mut avisos);
    (out, avisos, rc)
}

fn retain_project(sps: &mut Vec<Sp>, o: &Opcoes) {
    if !o.project.is_empty() {
        sps.retain(|s| s.project == o.project);
    }
}

fn retain_status(sps: &mut Vec<Sp>, o: &Opcoes) {
    if !o.status.is_empty() {
        sps.retain(|s| s.status.to_lowercase() == o.status);
    }
}

fn json_listing(root: &Path, o: &Opcoes) -> Exit {
    let mut avisos = String::new();
    let mut sps = collect_all(root, o.all, &mut avisos);
    retain_project(&mut sps, o);
    retain_status(&mut sps, o);
    (sps_json(&sps), avisos, 0)
}

fn flat_listing(root: &Path, o: &Opcoes, ctx: Ctx) -> Exit {
    let mut avisos = String::new();
    let mut sps = collect_all(root, o.all, &mut avisos);
    retain_project(&mut sps, o);
    let limits = crate::todo_limit::summary_line(&sps);
    retain_status(&mut sps, o);
    let idx = sort_idx(&sps, &todos(&sps), &o.sort, o.reverse);
    let ordenados: Vec<Sp> = idx.iter().map(|&i| sps[i].clone()).collect();
    let out = format!(
        "{}\n{}\n",
        render(&ordenados, &todos(&ordenados), ctx.hoje),
        summary(&ordenados, &todos(&ordenados))
    );
    let out = match limits {
        Some(l) => format!("{out}{l}\n"),
        None => out,
    };
    (out, avisos, 0)
}

fn listing(a: &Args, ctx: Ctx) -> Result<Exit, Exit> {
    let roots = resolve_roots(a)?;
    if let Some(slug) = a.get("tree-closed").filter(|s| !s.is_empty()) {
        return Ok(closed_tree(a, &roots, slug));
    }
    let o = Opcoes {
        sort: a.get("sort").unwrap_or("status").to_string(),
        reverse: a.flag("reverse"),
        project: a.get("project").unwrap_or("").to_string(),
        status: a.get("status").unwrap_or("").to_string(),
        all: a.flag("all"),
        tudo: a.flag("tudo"),
    };
    let root = roots.root.as_path();
    if a.flag("json") {
        return Ok(json_listing(root, &o));
    }
    if !a.flag("flat") {
        let mut avisos = String::new();
        let out = main_tree(root, &o, ctx, &mut avisos);
        return Ok((out, avisos, 0));
    }
    Ok(flat_listing(root, &o, ctx))
}

/// `kf sp-list ...` → `(stdout, stderr, rc)` com `ctx` explícito.
pub(crate) fn run_com(args: &[String], ctx: Ctx) -> (String, String, i32) {
    parse_list_args(args)
        .and_then(|a| listing(&a, ctx))
        .unwrap_or_else(|exit| exit)
}

fn sps_json(sps: &[Sp]) -> String {
    let itens: Vec<serde_json::Value> = sps
        .iter()
        .map(|s| {
            serde_json::json!({
                "slug": s.slug,
                "status": s.status,
                "priority": s.priority,
                "created": s.created.map(|d| format!("{:04}-{:02}-{:02}", d.0, d.1, d.2)),
                "project": s.project,
                "warning": s.warning,
                "origin": s.origin,
                "parent": s.parent,
                "depends_on": s.depends_on,
                "kind": s.kind,
                "path": s.path.to_string_lossy(),
            })
        })
        .collect();
    format!("{}\n", serde_json::Value::Array(itens))
}

/// Hoje: `KF_HOJE`, senão a data local.
fn hoje(env: &dyn Fn(&str) -> Option<String>) -> Data {
    if let Some(d) = env("KF_HOJE").as_deref().and_then(Data::iso) {
        return d;
    }
    let n = jiff::Zoned::now();
    Data(n.year().into(), n.month() as u32, n.day() as u32)
}

/// `kf sp-list ...` com o ambiente real (`KF_HOJE`, `NO_COLOR`, `FORCE_COLOR`, tty).
pub fn run(args: &[String]) -> (String, String, i32) {
    use std::io::IsTerminal;
    let env = |k: &str| std::env::var(k).ok();
    let cor = (std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none())
        || std::env::var_os("FORCE_COLOR").is_some();
    run_com(
        args,
        Ctx {
            hoje: hoje(&env),
            cor,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOJE: Data = Data(2026, 11, 28);

    fn sp(slug: &str, status: &str, prio: &str, criado: Option<Data>) -> Sp {
        Sp {
            slug: slug.into(),
            status: status.into(),
            priority: prio.into(),
            created: criado,
            project: "p".into(),
            warning: String::new(),
            origin: String::new(),
            parent: String::new(),
            depends_on: vec![],
            kind: String::new(),
            path: PathBuf::new(),
        }
    }

    fn escreve(raiz: &Path, rel: &str, texto: &str) {
        let p = raiz.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, texto).unwrap();
    }

    fn tmp(nome: &str) -> kf_test::env_guard::CentralRoot {
        kf_test::env_guard::CentralRoot::new(&format!("list-{nome}"))
    }

    fn corre(raiz: &Path, extra: &[&str]) -> (String, i32) {
        let mut a: Vec<String> = vec!["--root".into(), raiz.to_string_lossy().into()];
        a.extend(extra.iter().map(|s| (*s).to_string()));
        let (o, _, rc) = run_com(
            &a,
            Ctx {
                hoje: HOJE,
                cor: false,
            },
        );
        (o, rc)
    }

    fn fm(extra: &str) -> String {
        format!("---\n{extra}---\n# corpo\n")
    }

    fn ctx_fixo() -> Ctx {
        Ctx {
            hoje: HOJE,
            cor: false,
        }
    }

    #[test]
    fn sem_root_le_a_pasta_central() {
        let raiz = tmp("central");
        escreve(
            &raiz,
            "kaizen/TODO/a.md",
            &fm("slug: a\nstatus: TODO\npriority: P1\ncreated: 2026-11-27\n"),
        );
        let sem = run_com(&[], ctx_fixo());
        assert_eq!(sem.2, 0, "stderr: {}", sem.1);
        assert!(
            sem.0.contains("○ TODO   P1  a  2026-11-27 (1d)  kaizen"),
            "linha do SP ausente em: {}",
            sem.0
        );
    }

    #[test]
    fn json_lista_sps_com_done_so_com_all() {
        let raiz = tmp("json");
        escreve(&raiz, "p/Doing/a.md", &fm("slug: a\nstatus: Doing\npriority: p1\ncreated: 2026-11-27\nproject: p\nparent: m\ndepends_on: [x, y]\n"));
        escreve(&raiz, "p/Done/b.md", &fm("slug: b\nstatus: Done\n"));
        let (o, rc) = corre(&raiz, &["--json"]);
        assert_eq!(rc, 0);
        let v: serde_json::Value = serde_json::from_str(&o).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["slug"], "a");
        assert_eq!(v[0]["priority"], "P1");
        assert_eq!(v[0]["created"], "2026-11-27");
        assert_eq!(v[0]["parent"], "m");
        assert_eq!(v[0]["depends_on"], serde_json::json!(["x", "y"]));
        let (o, _) = corre(&raiz, &["--json", "--all"]);
        let v: serde_json::Value = serde_json::from_str(&o).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 2);
    }

    #[test]
    fn datas_idade_e_validade() {
        assert_eq!(parse_date("x 2026-02-30 y 2026-03-01"), None);
        assert_eq!(parse_date("2026-11-27T09:00:00Z"), Some(Data(2026, 11, 27)));
        assert_eq!(parse_date("0000-01-01"), None);
        assert_eq!(HOJE.dias() - Data(2026, 11, 27).dias(), 1);
        assert_eq!(Data::de_epoca(0), Data(1970, 1, 1));
        assert_eq!(Data::de_epoca(1_764_288_000), Data(2025, 11, 28));
        assert_eq!(Data::iso("2024-02-29"), Some(Data(2024, 2, 29)));
        assert_eq!(Data::iso("2026-02-29"), None);
    }

    #[test]
    fn ordenacao_por_estado_prioridade_e_idade() {
        let sps = vec![
            sp("a", "TODO", "P1", Some(Data(2026, 1, 2))),
            sp("b", "Doing", "P3", None),
            sp("c", "TODO", "P1", Some(Data(2026, 1, 1))),
            sp("d", "TODO", "P2", None),
            sp("e", "TODO", "P4", None),
        ];
        let nomes = |i: Vec<usize>| {
            i.iter()
                .map(|&k| sps[k].slug.clone())
                .collect::<Vec<_>>()
                .join("")
        };
        assert_eq!(
            nomes(sort_idx(&sps, &todos(&sps), "status", false)),
            "bcade"
        );
        assert_eq!(
            nomes(sort_idx(&sps, &todos(&sps), "priority", false)),
            "cadbe"
        );
        assert_eq!(nomes(sort_idx(&sps, &todos(&sps), "status", true)), "edacb");
    }

    #[test]
    fn bloqueios_e_elegibilidade() {
        let mut a = sp("a", "TODO", "P1", None);
        a.depends_on = vec!["b".into(), "z".into()];
        let b = sp("b", "Done", "P1", None);
        let mut m = sp("m", "TODO", "P1", None);
        m.kind = "program".into();
        let (ok, bloq) = eligibility(&[a, b, m]);
        assert!(ok.is_empty());
        assert_eq!(bloq, vec![(0, vec!["z".to_string()])]);
    }

    #[test]
    fn tudo_levanta_o_limite_de_40_linhas() {
        let raiz = tmp("tudo");
        for i in 0..50 {
            escreve(&raiz, &format!("p/TODO/s{i:02}.md"), &fm("status: TODO\n"));
        }
        let (curto, _) = corre(&raiz, &[]);
        assert_eq!(curto.lines().count(), 40);
        assert!(curto.contains("… +") && curto.contains("linhas (--tudo)"));
        let (longo, _) = corre(&raiz, &["--tudo"]);
        assert_eq!(longo.lines().count(), 54);
    }

    #[test]
    fn arvore_com_mae_filhos_e_dependencias() {
        let raiz = tmp("arvore");
        escreve(
            &raiz,
            "p/Doing/mae.md",
            &fm("status: Doing\nkind: program\npriority: P1\ncreated: 2026-11-20\nproject: p\n"),
        );
        escreve(
            &raiz,
            "p/Done/a.md",
            &fm("status: Done\nparent: mae\ncreated: 2026-11-21\nproject: p\n"),
        );
        escreve(&raiz, "p/TODO/b.md", &fm("status: TODO\nparent: mae\ndepends_on: [a, x, y, z]\ncreated: 2026-11-22\nproject: p\n"));
        let (o, rc) = corre(&raiz, &[]);
        assert_eq!(rc, 0);
        assert!(o.contains("▰▰▰▰▰▱▱▱▱▱ 1/2 feitos"), "{o}");
        assert!(o.contains("└─ b") && o.contains("aguarda: x, y +1"), "{o}");
        assert!(
            o.starts_with("Próximo: nenhum elegível\nBloqueados (1):\n  b ← x, y, z"),
            "{o}"
        );
        assert!(o.ends_with("1 TODO, 1 Doing, 0 avisos\n"), "{o}");
    }

    #[test]
    fn flat_pasta_manda_e_avisa() {
        let raiz = tmp("flat");
        escreve(
            &raiz,
            "p/Doing/x.md",
            &fm("status: Done\ncreated: 2026-11-18\n"),
        );
        escreve(&raiz, "p/arquivo/TODO/y.md", &fm("status: TODO\n"));
        escreve(&raiz, "p/TODO/MOC.md", &fm("status: TODO\n"));
        let (o, rc) = corre(&raiz, &["--flat"]);
        assert_eq!(rc, 0);
        assert_eq!(o, "# Estado Prio Criado           Projeto Slug\n1 Doing  P3   2026-11-18 (10d) p       x ⚠ status≠pasta\n0 TODO, 1 Doing, 1 aviso\n");
    }

    #[test]
    fn cache_de_listagem_hit_e_invalidacao_por_mtime() {
        use std::time::{Duration, SystemTime};
        let raiz = tmp("cache-mtime");
        let cache_dir = tempfile::tempdir().unwrap();
        crate::sp_cache::set_cache_dir_override(Some(cache_dir.path().to_path_buf()));
        escreve(
            &raiz,
            "p/TODO/a.md",
            &fm("slug: a\nstatus: TODO\npriority: P1\ncreated: 2026-11-27\n"),
        );
        let (o1, rc1) = corre(&raiz, &["--json"]);
        assert_eq!(rc1, 0);
        assert_eq!(o1.matches("\"slug\"").count(), 1);
        let file = crate::sp_cache::cache_file(cache_dir.path(), &crate::sp_resolve::sp_root());
        assert!(file.exists(), "cache de listagem não escrito no override");
        let (o2, _) = corre(&raiz, &["--json"]);
        assert_eq!(o1, o2, "hit de cache mudou o resultado");
        let p = raiz.join("p/TODO/a.md");
        fs::write(
            &p,
            fm("slug: b\nstatus: TODO\npriority: P1\ncreated: 2026-11-27\n"),
        )
        .unwrap();
        let futuro = SystemTime::now() + Duration::from_secs(5);
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_times(fs::FileTimes::new().set_modified(futuro))
            .unwrap();
        let (o3, rc3) = corre(&raiz, &["--json"]);
        crate::sp_cache::set_cache_dir_override(None);
        assert_eq!(rc3, 0);
        assert!(
            o3.contains("\"slug\":\"b\""),
            "mtime alterado não invalidou o cache: {o3}"
        );
        assert!(!o3.contains("\"slug\":\"a\""));
    }

    #[test]
    fn sem_root_e_flags_invalidas() {
        let raiz = tmp("sort");
        assert_eq!(
            run_com(
                &["--sort".into(), "x".into()],
                Ctx {
                    hoje: HOJE,
                    cor: false
                }
            )
            .2,
            2
        );
        assert_eq!(
            corre(
                &raiz,
                &["--tree-closed", "nada", "--repo", raiz.to_str().unwrap()]
            )
            .1,
            2
        );
    }
}

#[cfg(test)]
mod walk_tests {
    use super::*;

    #[test]
    fn build_and_package_folders_are_not_walked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "p/sp/TODO/kept.md",
            "target/sp/TODO/kept-too.md",
            "rust/target/sp/TODO/built.md",
            "node_modules/x/sp/TODO/package.md",
            ".git/sp/TODO/internal.md",
        ] {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::write(root.join("rust/target/CACHEDIR.TAG"), "x").unwrap();
        let mut found = Vec::new();
        caminhos(root, &mut Vec::new(), &mut found);
        let mut names: Vec<String> = found.iter().map(|(r, _)| r.join("/")).collect();
        names.sort();
        assert_eq!(names, ["p/sp/TODO/kept.md", "target/sp/TODO/kept-too.md"]);
    }
}
