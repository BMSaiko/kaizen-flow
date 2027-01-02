use crate::pyjson::{self, J};
use fancy_regex::Regex as Fancy;
use regex::Regex;
use sha1::{Digest, Sha1};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

#[allow(
    clippy::unwrap_used,
    reason = "fancy_regex has no literal check; every caller passes a literal and the tests compile them all"
)]
fn fx(p: &str) -> Fancy {
    Fancy::new(p).unwrap()
}

static SECRET_FILES: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(r"(^|/)(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)$")
});
static WEB: LazyLock<&Regex> =
    LazyLock::new(|| kf_core::rx!(r"\.(js|jsx|ts|tsx|mjs|cjs|html|vue|svelte)$"));
static JSTS: LazyLock<&Regex> =
    LazyLock::new(|| kf_core::rx!(r"\.(js|jsx|ts|tsx|mjs|cjs|vue|svelte)$"));
static PY: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\.py$"));
static RUST: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\.rs$"));
static TAURI: LazyLock<&Regex> =
    LazyLock::new(|| kf_core::rx!(r"(capabilities/[^/]+\.(json|toml)|tauri\.conf\.json)$"));
static CODIGO: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(r"\.(py|js|jsx|ts|tsx|mjs|cjs|rs|go|java|c|cpp|h|sh|vue|svelte)$")
});
static UI: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(r"\.(tsx|jsx|vue|svelte|html|css)$|(^|/)(src-tauri|components)/")
});
static TEXTO_PROSA: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\.(md|txt|rst)$"));
static IMPORT: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(
        r#"(^|[^\w])(from|import|require)\s*\(?\s*["']\.\./|^\s*[\w-]+\s*=\s*\{[^}]*\bpath\s*=\s*"\.\./[\w-]+""#
    )
});
static TESTE: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(r"(^|/)(test_[^/]*|[^/]*(\.(test|spec)\.[a-z]+|_test\.(py|rs|go)))$")
});
static SUPRESSAO: LazyLock<&Regex> = LazyLock::new(|| {
    kf_core::rx!(r"(?:#|//|<!--|/\*)\s*auditar:\s*ok\s+(\S.*?)\s*(?:-->|\*/)?\s*$")
});
const COMPILE_TIME_PATHS: [&str; 3] = [
    "env!(\"CARGO_MANIFEST_DIR\")",
    "include_str!(",
    "include_bytes!(",
];
static SUSPEITA: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\b(TODO|FIXME|XXX|HACK)\b"));
static WIKILINK: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\[\[([^\]\n]+?)\]\]"));
static CONFLICT: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"^<{7}( |$)"));
static HUNK: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\+(\d+)"));
static FRONTMATTER: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"(?s)^---\n(.*?)\n---"));
static SECTION: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"(?m)^## "));
static LINHA: LazyLock<&Regex> =
    LazyLock::new(|| kf_core::rx!(r"^\[(bloqueante|menor)\]\s+(\S+)\s+(.*)$"));
static VERIFICAR: LazyLock<&Regex> = LazyLock::new(|| kf_core::rx!(r"\s*\|\s*verificar:\s*(.*)$"));

#[derive(Clone, Copy)]
enum Filter {
    Any,
    Jsts,
    Py,
    Web,
    Rust,
    Tauri,
}

impl Filter {
    fn ok(self, p: &str) -> bool {
        match self {
            Filter::Any => true,
            Filter::Jsts => JSTS.is_match(p),
            Filter::Py => PY.is_match(p),
            Filter::Web => WEB.is_match(p),
            Filter::Rust => RUST.is_match(p),
            Filter::Tauri => TAURI.is_match(p),
        }
    }
}

struct Check {
    tipo: &'static str,
    cat: &'static str,
    sev: &'static str,
    desc: &'static str,
    rx: Fancy,
    filtro: Filter,
}

fn check(
    tipo: &'static str,
    cat: &'static str,
    sev: &'static str,
    desc: &'static str,
    pat: &str,
    filtro: Filter,
) -> Check {
    Check {
        tipo,
        cat,
        sev,
        desc,
        rx: fx(pat),
        filtro,
    }
}

static CHECKS: LazyLock<Vec<Check>> = LazyLock::new(|| {
    use Filter::*;
    let sql = r#"(?i)(?=.*\b(select|insert|update|delete|drop)\b)\.(execute\w*|query|raw)\s*\(\s*(f["'][^"']*\{|`[^`]*\$\{|["'][^"']*["']\s*(\+|%|\.format))"#;
    vec![
        check(
            "seguranca",
            "injecao",
            "alta",
            "shell=True ou os.system",
            r"shell\s*=\s*True|os\.system\s*\(",
            Any,
        ),
        check(
            "seguranca",
            "injecao",
            "alta",
            "eval/exec dinâmico",
            r"(?<![\w.])(?<!fn )(eval|exec)\s*\(",
            Any,
        ),
        check(
            "seguranca",
            "injecao",
            "alta",
            "new Function com código dinâmico",
            r"\bnew\s+Function\s*\(",
            Jsts,
        ),
        check(
            "seguranca",
            "injecao",
            "alta",
            "child_process.exec com string",
            r#"child_process\.exec\s*\(|(?<![\w.])execSync\s*\(\s*[`"']"#,
            Any,
        ),
        check(
            "seguranca",
            "desserializacao",
            "alta",
            "desserialização insegura (pickle/marshal)",
            r"\b(pickle|marshal|cPickle)\.loads?\s*\(",
            Py,
        ),
        check(
            "seguranca",
            "desserializacao",
            "alta",
            "yaml.load sem Loader seguro",
            r"\byaml\.(unsafe_load\s*\(|load\s*\((?![^)]*Loader\s*=\s*(yaml\.)?(Safe|CSafe)Loader))",
            Py,
        ),
        check(
            "seguranca",
            "sql",
            "alta",
            "SQL montado por concatenação/interpolação",
            sql,
            Any,
        ),
        check(
            "seguranca",
            "xss",
            "media",
            "escrita de HTML não escapado (innerHTML/document.write)",
            r"\.(inner|outer)HTML\s*=|dangerouslySetInnerHTML|document\.write(ln)?\s*\(|insertAdjacentHTML\s*\(|\bv-html\b",
            Web,
        ),
        check(
            "seguranca",
            "paths",
            "media",
            "extração de arquivo sem validar caminhos",
            r"\.extractall\s*\(",
            Any,
        ),
        check(
            "seguranca",
            "paths",
            "media",
            "caminho com ../ literal",
            r#"["']\.\./"#,
            Any,
        ),
        check(
            "seguranca",
            "rust",
            "media",
            "bloco ou função unsafe",
            r"\bunsafe\s*(\{|fn\b|impl\b|trait\b)",
            Rust,
        ),
        check(
            "seguranca",
            "tauri",
            "media",
            "âmbito Tauri com glob total (**)",
            r#""(path|url)"\s*:\s*"([^"]*/)?\*\*""#,
            Tauri,
        ),
        check(
            "seguranca",
            "tauri",
            "alta",
            "permissão Tauri shell:allow-execute",
            r#""shell:allow-execute""#,
            Tauri,
        ),
        check(
            "seguranca",
            "tauri",
            "alta",
            "CSP Tauri desligada",
            r#""csp"\s*:\s*null|"dangerousDisableAssetCspModification"\s*:\s*true"#,
            Tauri,
        ),
        check(
            "seguranca",
            "segredos",
            "critica",
            "chave privada no código",
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
            Any,
        ),
        check(
            "seguranca",
            "segredos",
            "alta",
            "token/credencial literal",
            r#"(?i)(password|passwd|secret|token|api[_-]?key)\s*[:=]\s*["'][^"'\s]{8,}["']"#,
            Any,
        ),
        check(
            "seguranca",
            "segredos",
            "alta",
            "id de acesso AWS",
            r"AKIA[0-9A-Z]{16}",
            Any,
        ),
        check(
            "seguranca",
            "segredos",
            "alta",
            "leitura de ficheiro de segredos",
            r"(open|readFile\w*|read_text)\s*\([^)]*\.env\b",
            Any,
        ),
        check(
            "robustez",
            "robustez",
            "baixa",
            "except nu a engolir erros",
            r"^\s*except\s*:\s*(pass)?\s*$",
            Any,
        ),
    ]
});

fn sev_name(s: &str) -> &'static str {
    match s {
        "alta" => "alto",
        "media" => "medio",
        "baixa" => "baixo",
        _ => "critico",
    }
}

fn ordem(s: &str) -> u8 {
    match s {
        "critico" => 0,
        "alto" => 1,
        "medio" => 2,
        _ => 3,
    }
}

pub(crate) fn checklist_items(tipo: &str) -> Option<&'static [&'static str]> {
    match tipo {
        "codigo" => Some(&[
            "testes cobrem o comportamento novo e os casos limite",
            "erros e entradas inválidas tratados",
            "sem segredos, injeção ou caminhos não validados",
            "sem regressão nas interfaces públicas",
        ]),
        "ui" => Some(&[
            "estados vazio, erro e carregamento",
            "teclado e contraste (acessibilidade)",
            "responsivo em largura estreita",
            "prova visual anexada",
        ]),
        "docs" => Some(&[
            "links e wikilinks resolvem",
            "frontmatter e MOC/README atualizados",
            "sem duplicar regra existente",
            "orçamento de contexto respeitado",
        ]),
        _ => None,
    }
}

pub fn checklist(tipo: &str) -> Option<String> {
    checklist_items(tipo).map(|i| {
        i.iter()
            .map(|x| format!("- [ ] {x}"))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Achado {
    pub sev: String,
    pub tipo: String,
    pub onde: String,
    pub problema: String,
    pub correcao: String,
    pub evidencia: String,
}

fn achado(
    sev: &str,
    tipo: &str,
    onde: String,
    problema: String,
    correcao: &str,
    ev: String,
) -> Achado {
    Achado {
        sev: sev.into(),
        tipo: tipo.into(),
        onde,
        problema,
        correcao: correcao.into(),
        evidencia: ev,
    }
}

fn universal_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

pub(crate) fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let is_break = matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if is_break {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(_, '\n')) = it.peek() {
                    it.next();
                    end += 1;
                }
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn norm(p: &str) -> String {
    p.replace('\\', "/")
}

fn e_comentario(text: &str) -> bool {
    let s = text.trim_start();
    (s.starts_with('#') && !s.starts_with("#[") && !s.starts_with("#!")) || s.starts_with("//")
}

fn e_teste(p: &str) -> bool {
    TESTE.is_match(p)
        || format!("/{p}").contains("/tests/")
        || format!("/{p}").contains("/__tests__/")
}

fn is_fixture(p: &str) -> bool {
    format!("/{p}").contains("/fixtures/")
}

fn audit_git(repo: &str, args: &[&str]) -> Result<String, String> {
    let out = kf_git::command_in(repo)
        .args(args)
        .output()
        .map_err(|e| format!("auditar: git {} falhou: {e}", args.join(" ")))?;
    if !out.status.success() {
        return Err(format!(
            "auditar: git {} falhou: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(universal_newlines(&String::from_utf8_lossy(&out.stdout)))
}

fn ler(repo: &str, f: &str) -> Option<String> {
    let bytes = std::fs::read(Path::new(repo).join(f)).ok()?;
    String::from_utf8(bytes)
        .ok()
        .map(|s| universal_newlines(&s))
}

fn is_file(repo: &str, f: &str) -> bool {
    Path::new(repo).join(f).is_file()
}

type Escopo = Vec<(String, Option<BTreeSet<usize>>)>;

#[derive(Clone, Copy, PartialEq)]
pub enum Modo {
    Rapido,
    Normal,
    Total,
}

fn diff_lines(repo: &str, base: &str) -> Result<Vec<(String, usize, String)>, String> {
    let diff = audit_git(
        repo,
        &[
            "diff",
            "-U0",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
        ],
    )?;
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut ln = 0usize;
    for raw in py_splitlines(&diff) {
        if raw.starts_with("+++ ") {
            cur = raw.strip_prefix("+++ b/").map(|s| s.to_string());
            if raw.starts_with("+++ b/") {
                out.push((cur.clone().unwrap_or_default(), 0, "\u{0}file".to_string()));
            }
        } else if raw.starts_with("@@") {
            ln = HUNK
                .captures(raw)
                .and_then(|c| c[1].parse().ok())
                .unwrap_or(0);
        } else if raw.starts_with('+') {
            if let Some(c) = &cur {
                out.push((
                    c.clone(),
                    ln,
                    raw.strip_prefix('+').unwrap_or_default().to_string(),
                ));
                ln += 1;
            }
        }
    }
    Ok(out)
}

struct Acc {
    out: Escopo,
    idx: HashMap<String, usize>,
}

impl Acc {
    fn put(&mut self, f: String, v: Option<BTreeSet<usize>>, replace: bool) {
        match self.idx.get(&f) {
            Some(&i) => {
                if replace {
                    self.out[i].1 = v;
                }
            }
            None => {
                self.idx.insert(f.clone(), self.out.len());
                self.out.push((f, v));
            }
        }
    }
}

pub(crate) fn ambito(repo: &str, modo: Modo, base: &str) -> Result<Escopo, String> {
    let mut acc = Acc {
        out: Vec::new(),
        idx: HashMap::new(),
    };
    if modo == Modo::Total {
        for f in py_splitlines(&audit_git(repo, &["ls-files"])?) {
            acc.put(f.to_string(), None, true);
        }
    } else {
        for (f, ln, text) in diff_lines(repo, base)? {
            if text == "\u{0}file" && ln == 0 {
                let init = if modo == Modo::Rapido {
                    Some(BTreeSet::new())
                } else {
                    None
                };
                acc.put(f, init, false);
            } else if modo == Modo::Rapido {
                if let Some(&i) = acc.idx.get(&f) {
                    if let Some(s) = acc.out[i].1.as_mut() {
                        s.insert(ln);
                    }
                }
            }
        }
    }
    for f in py_splitlines(&audit_git(
        repo,
        &["ls-files", "--others", "--exclude-standard"],
    )?) {
        acc.put(f.to_string(), None, true);
    }
    let mut out = acc.out;
    out.retain(|(f, _)| is_file(repo, f));
    Ok(out)
}

pub fn added_lines(repo: &str, base: &str) -> Result<Vec<(String, usize, String)>, String> {
    let mut out: Vec<(String, usize, String)> = diff_lines(repo, base)?
        .into_iter()
        .filter(|(_, ln, t)| !(*ln == 0 && t == "\u{0}file"))
        .collect();
    for f in py_splitlines(&audit_git(
        repo,
        &["ls-files", "--others", "--exclude-standard"],
    )?) {
        if SECRET_FILES.is_match(&norm(f)) {
            out.push((f.to_string(), 1, String::new()));
            continue;
        }
        let texto = ler(repo, f).unwrap_or_default();
        for (i, t) in py_splitlines(&texto).into_iter().enumerate() {
            out.push((f.to_string(), i + 1, t.to_string()));
        }
    }
    Ok(out)
}

pub(crate) fn contextos(repo: &str, ficheiros: &[String], sp: bool) -> Vec<&'static str> {
    let mut ctx = Vec::new();
    let fs: Vec<String> = ficheiros.iter().map(|f| norm(f)).collect();
    let r = Path::new(repo);
    if fs.iter().any(|f| CODIGO.is_match(f)) {
        ctx.push("codigo");
    }
    if r.join("knowledge").is_dir() || r.join(".claude").is_dir() {
        ctx.push("vault");
    }
    if fs.iter().any(|f| UI.is_match(f)) {
        ctx.push("ui");
    }
    if sp {
        ctx.push("sp");
    }
    if ctx.is_empty() {
        ctx.push("codigo");
    }
    ctx
}

fn linha(texto: &str, n: usize) -> String {
    let ls = py_splitlines(texto);
    if n > 0 && n <= ls.len() {
        ls[n - 1].trim().to_string()
    } else {
        String::new()
    }
}

fn line_of_offset(texto: &str, offset: usize) -> usize {
    let cut = offset.min(texto.len());
    let cut = (0..=cut)
        .rev()
        .find(|&i| texto.is_char_boundary(i))
        .unwrap_or(0);
    texto[..cut].bytes().filter(|&b| b == b'\n').count() + 1
}

pub fn python_syntax_error(texto: &str) -> Option<(usize, String, String)> {
    match ruff_python_parser::parse_module(texto) {
        Ok(_) => None,
        Err(e) => {
            let lineno = line_of_offset(texto, usize::from(e.location.start()));
            let msg = e.error.to_string();
            let text = py_splitlines(texto)
                .get(lineno - 1)
                .map(|s| s.to_string())
                .unwrap_or_default();
            Some((lineno, msg, text))
        }
    }
}

fn file_checks(f: &str, p: &str, texto: &str) -> Vec<Achado> {
    let mut out = Vec::new();
    if PY.is_match(p) {
        if let Some((lineno, msg, text)) = python_syntax_error(texto) {
            out.push(achado(
                "alto",
                "bug",
                format!("{f}:{}", lineno.max(1)),
                format!("erro de sintaxe Python: {msg}"),
                "corrigir a sintaxe",
                text.trim().to_string(),
            ));
        }
    } else if p.ends_with(".json") && !is_fixture(p) {
        if let Err(e) = pyjson::parse(texto) {
            out.push(achado(
                "alto",
                "bug",
                format!("{f}:{}", e.lineno),
                format!("JSON inválido: {}", e.msg),
                "corrigir o JSON",
                linha(texto, e.lineno),
            ));
        }
    }
    for (i, t) in py_splitlines(texto).into_iter().enumerate() {
        if CONFLICT.is_match(t) {
            out.push(achado(
                "alto",
                "bug",
                format!("{f}:{}", i + 1),
                "marcador de conflito de merge por resolver".into(),
                "resolver o conflito",
                t.trim().to_string(),
            ));
            break;
        }
    }
    out
}

fn stems(repo: &str) -> Result<HashSet<String>, String> {
    let mut s = HashSet::new();
    let mut all: Vec<String> = py_splitlines(&audit_git(repo, &["ls-files"])?)
        .iter()
        .map(|x| x.to_string())
        .collect();
    all.extend(
        py_splitlines(&audit_git(
            repo,
            &["ls-files", "--others", "--exclude-standard"],
        )?)
        .iter()
        .map(|x| x.to_string()),
    );
    for f in all {
        if f.ends_with(".md") {
            s.insert(py_stem(&f).to_lowercase());
            s.insert(norm(&f)[..norm(&f).len() - 3].to_lowercase());
        }
    }
    Ok(s)
}

fn py_name(p: &str) -> String {
    p.split('/')
        .rfind(|c| !c.is_empty() && *c != ".")
        .unwrap_or("")
        .to_string()
}

fn py_stem(p: &str) -> String {
    let name = py_name(p);
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[..i].to_string(),
        _ => name,
    }
}

fn checks_links(
    f: &str,
    texto: &str,
    linhas: Option<&BTreeSet<usize>>,
    existentes: &HashSet<String>,
) -> Vec<Achado> {
    let mut out = Vec::new();
    let mut fence = false;
    for (i, t) in py_splitlines(texto).into_iter().enumerate() {
        let i = i + 1;
        if t.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence || linhas.is_some_and(|l| !l.contains(&i)) || SUPRESSAO.is_match(t) {
            continue;
        }
        for m in WIKILINK.captures_iter(t) {
            let alvo = m[1]
                .split(['|', '#'])
                .next()
                .unwrap_or("")
                .trim()
                .to_lowercase();
            if !alvo.is_empty()
                && !existentes.contains(&alvo)
                && !existentes.contains(&py_name(&alvo))
                && !alvo.ends_with(".md")
            {
                out.push(achado(
                    "medio",
                    "docs",
                    format!("{f}:{i}"),
                    format!("wikilink partido: {}", &m[0]),
                    "corrigir o alvo ou criar a nota",
                    t.trim().to_string(),
                ));
            }
        }
    }
    out
}

fn checks_linhas(
    f: &str,
    p: &str,
    texto: &str,
    linhas: Option<&BTreeSet<usize>>,
) -> (Vec<Achado>, Vec<Achado>) {
    let (mut conf, mut sus) = (Vec::new(), Vec::new());
    let prosa = TEXTO_PROSA.is_match(p);
    let lines = py_splitlines(texto);
    let test_module_at = RUST
        .is_match(p)
        .then(|| {
            lines.windows(2).position(|pair| {
                pair[0].trim() == "#[cfg(test)]"
                    && pair[1].trim_start().starts_with("mod ")
                    && pair[1].trim_end().ends_with('{')
            })
        })
        .flatten();
    for (i, t) in lines.iter().copied().enumerate() {
        let i = i + 1;
        if linhas.is_some_and(|l| !l.contains(&i)) {
            continue;
        }
        let motivo = SUPRESSAO.is_match(t);
        let comentario = e_comentario(t);
        if SUSPEITA.is_match(t) {
            sus.push(achado(
                "baixo",
                "bug",
                format!("{f}:{i}"),
                "marca de trabalho pendente".into(),
                "resolver ou registar",
                t.trim().to_string(),
            ));
        }
        if motivo {
            continue;
        }
        for c in CHECKS.iter() {
            if !c.filtro.ok(p)
                || (comentario && c.cat != "segredos")
                || (prosa && c.cat != "segredos")
            {
                continue;
            }
            if c.desc.starts_with("caminho com ../")
                && (test_module_at.is_some_and(|at| i > at)
                    || is_fixture(p)
                    || IMPORT.is_match(t)
                    || COMPILE_TIME_PATHS.iter().any(|m| t.contains(m)))
            {
                continue;
            }
            if matches_code(c, p, t) {
                let ev = if c.cat == "segredos" {
                    "[redigido]".to_string()
                } else {
                    t.trim().to_string()
                };
                conf.push(achado(
                    sev_name(c.sev),
                    c.tipo,
                    format!("{f}:{i}"),
                    c.desc.to_string(),
                    "remover ou validar a entrada",
                    ev,
                ));
            }
        }
    }
    (conf, sus)
}

fn in_rust_string(line: &str, pos: usize) -> bool {
    let mut open = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if i >= pos {
            break;
        }
        if escaped {
            escaped = false;
        } else if open && ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            open = !open;
        }
    }
    open
}

fn matches_code(c: &Check, path: &str, line: &str) -> bool {
    let skip_strings = c.cat == "injecao" && RUST.is_match(path);
    for m in c.rx.find_iter(line).flatten() {
        if !skip_strings || !in_rust_string(line, m.start()) {
            return true;
        }
    }
    false
}

fn checks_vault(repo: &str, ficheiros: &[String]) -> Vec<Achado> {
    let mut out = Vec::new();
    for f in ficheiros {
        if norm(f) == ".claude/settings.json" {
            let texto = ler(repo, f).unwrap_or_default();
            let Ok(d) = pyjson::parse(&texto) else {
                continue;
            };
            let deny = match &d {
                J::Obj(_) => match d.get("permissions") {
                    Some(perm) if perm.truthy() => perm.get("deny"),
                    _ => None,
                },
                _ => None,
            };
            if !deny.is_some_and(|v| v.truthy()) {
                let ev = if texto.chars().count() < 40 {
                    "{}".to_string()
                } else {
                    texto.chars().take(40).collect()
                };
                out.push(achado(
                    "alto",
                    "regra",
                    format!("{f}:1"),
                    "settings sem permissions.deny para segredos (.env, chaves)".into(),
                    "negar a leitura de .env, *.key, *.pem",
                    ev,
                ));
            }
        }
    }
    out
}

fn py_path_str(p: &str) -> String {
    let abs = p.starts_with('/');
    let parts: Vec<&str> = p
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect();
    let joined = parts.join("/");
    match (abs, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_string(),
        _ => joined,
    }
}

fn checks_sp(sp: &str) -> Result<Vec<Achado>, String> {
    let bytes = std::fs::read(sp).map_err(|e| format!("auditar: {sp}: {e}"))?;
    let texto =
        universal_newlines(&String::from_utf8(bytes).map_err(|e| format!("auditar: {sp}: {e}"))?);
    let mut out = Vec::new();
    let fm = FRONTMATTER.captures(&texto);
    if fm
        .as_ref()
        .map(|c| !c[1].contains("gates:"))
        .unwrap_or(true)
    {
        out.push(achado(
            "alto",
            "regra",
            format!("{sp}:1"),
            "SP sem gates no frontmatter".into(),
            "definir os gates executáveis",
            String::new(),
        ));
    }
    for p in SECTION.split(&texto).skip(1) {
        let (titulo, corpo) = p.split_once('\n').unwrap_or((p, ""));
        if corpo.trim().is_empty() {
            out.push(achado(
                "medio",
                "regra",
                format!("{sp}:1"),
                format!("SP com secção vazia: {}", titulo.trim()),
                "preencher a secção",
                titulo.trim().to_string(),
            ));
        }
    }
    Ok(out)
}

pub(crate) type Auditoria = (Vec<&'static str>, Vec<Achado>, Vec<Achado>);

pub(crate) fn auditar(
    repo: &str,
    modo: Modo,
    base: &str,
    sp: Option<&str>,
    baseline: &HashSet<String>,
) -> Result<Auditoria, String> {
    let esc = ambito(repo, modo, base)?;
    let (mut conf, mut sus) = (Vec::new(), Vec::new());
    let mut existentes: Option<HashSet<String>> = None;
    let mut sorted: Vec<&(String, Option<BTreeSet<usize>>)> = esc.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (f, linhas) in sorted {
        let p = norm(f);
        if SECRET_FILES.is_match(&p) {
            conf.push(achado(
                "alto",
                "seguranca",
                format!("{f}:1"),
                "ficheiro de segredos no âmbito (conteúdo não lido)".into(),
                "remover do repo e rodar o segredo",
                "[não lido]".into(),
            ));
            continue;
        }
        let Some(texto) = ler(repo, f) else { continue };
        conf.extend(file_checks(f, &p, &texto));
        if p.ends_with(".md") {
            let conhecidos = match existentes.take() {
                Some(conhecidos) => conhecidos,
                None => stems(repo)?,
            };
            conf.extend(checks_links(f, &texto, linhas.as_ref(), &conhecidos));
            existentes = Some(conhecidos);
        }
        if e_teste(&p) {
            continue;
        }
        let (c, s) = checks_linhas(f, &p, &texto, linhas.as_ref());
        conf.extend(c);
        sus.extend(s);
    }
    let nomes: Vec<String> = esc.iter().map(|(f, _)| f.clone()).collect();
    let ctx = contextos(repo, &nomes, sp.is_some());
    if ctx.contains(&"vault") {
        conf.extend(checks_vault(repo, &nomes));
    }
    if let Some(sp) = sp {
        conf.extend(checks_sp(&py_path_str(sp))?);
    }
    let chave = |a: &Achado| {
        let file = a.onde.split(':').next().unwrap_or(&a.onde);
        format!("{}|{}|{}", a.tipo, file, a.problema)
    };
    conf.retain(|a| !baseline.contains(&chave(a)));
    conf.sort_by(|a, b| (ordem(&a.sev), &a.onde).cmp(&(ordem(&b.sev), &b.onde)));
    sus.retain(|a| !baseline.contains(&chave(a)));
    Ok((ctx, conf, sus))
}

pub(crate) fn relatorio(ctx: &[&str], conf: &[Achado], sus: &[Achado]) -> String {
    let mut l = vec![format!("contexto: {}", ctx.join(", "))];
    if !conf.is_empty() {
        l.push(String::new());
        l.push("| sev | tipo | onde | problema | correção | evidência |".into());
        l.push("|---|---|---|---|---|---|".into());
        for a in conf {
            l.push(format!(
                "| {} | {} | {} | {} | {} | `{}` |",
                a.sev, a.tipo, a.onde, a.problema, a.correcao, a.evidencia
            ));
        }
    } else {
        l.push("sem achados".into());
    }
    if !sus.is_empty() {
        l.push(String::new());
        l.push("suspeitas (não contam para o rc):".into());
        for a in sus {
            l.push(format!("- {} {}: `{}`", a.onde, a.problema, a.evidencia));
        }
    }
    l.join("\n")
}

fn criar_sps(achados: &[(String, String)], project: &str, prefixo: &str) -> Vec<(String, bool)> {
    achados
        .iter()
        .enumerate()
        .map(|(i, (tipo, onde))| {
            let slug = format!("{prefixo}-{}-{tipo}", i + 1);
            let escopo = onde.split(':').next().unwrap_or("").to_string();
            let ok = Command::new("kf")
                .args([
                    "sp-new",
                    "--project",
                    project,
                    "--slug",
                    &slug,
                    "--priority",
                    "P1",
                    "--escopo",
                    &escopo,
                ])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            (slug, ok)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pendente {
    pub sev: String,
    pub onde: String,
    pub desc: String,
    pub verificar: String,
}

pub(crate) fn ler_achados(path: &str) -> Result<Vec<Pendente>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("auditar: {path}: {e}"))?;
    let texto =
        universal_newlines(&String::from_utf8(bytes).map_err(|e| format!("auditar: {path}: {e}"))?);
    let mut out = Vec::new();
    for raw in py_splitlines(&texto) {
        if let Some(m) = LINHA.captures(raw.trim()) {
            let desc = m[3].to_string();
            let verificar = VERIFICAR
                .captures(&desc)
                .map(|v| v[1].to_string())
                .unwrap_or_default();
            out.push(Pendente {
                sev: m[1].to_string(),
                onde: m[2].to_string(),
                desc: VERIFICAR.replace_all(&desc, "").to_string(),
                verificar,
            });
        }
    }
    Ok(out)
}

pub fn hashes(raiz: &str, ficheiros: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for f in ficheiros {
        let p = Path::new(raiz).join(f);
        let h = if p.is_file() {
            std::fs::read(&p)
                .map(|b| {
                    Sha1::digest(&b)
                        .iter()
                        .map(|x| format!("{x:02x}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        match out.iter_mut().find(|(k, _)| k == f) {
            Some(slot) => slot.1 = h,
            None => out.push((f.clone(), h)),
        }
    }
    out
}

pub fn decidir(estado: &mut J, achados: &[Pendente], maximo: i64) -> (&'static str, Vec<Pendente>) {
    let bloq: Vec<Pendente> = achados
        .iter()
        .filter(|a| a.sev == "bloqueante")
        .cloned()
        .collect();
    let anterior = match estado.get("iteracao") {
        Some(J::Num(n)) => n.parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    let iteracao = anterior + 1;
    estado.set("iteracao", J::Num(iteracao.to_string()));
    let lista: Vec<J> = achados
        .iter()
        .map(|a| {
            J::Obj(vec![
                ("sev".into(), J::Str(a.sev.clone())),
                ("onde".into(), J::Str(a.onde.clone())),
                ("desc".into(), J::Str(a.desc.clone())),
                ("verificar".into(), J::Str(a.verificar.clone())),
            ])
        })
        .collect();
    let entrada = J::Obj(vec![
        ("iteracao".into(), J::Num(iteracao.to_string())),
        ("bloqueantes".into(), J::Num(bloq.len().to_string())),
        (
            "menores".into(),
            J::Num((achados.len() - bloq.len()).to_string()),
        ),
        ("achados".into(), J::Arr(lista)),
    ]);
    let mut hist = match estado.get("historico") {
        Some(J::Arr(a)) => a.clone(),
        _ => Vec::new(),
    };
    hist.push(entrada);
    estado.set("historico", J::Arr(hist));
    let ver = if bloq.is_empty() {
        "APROVADO"
    } else if iteracao >= maximo {
        "ESCALAR"
    } else {
        "CORRIGIR"
    };
    estado.set("veredicto", J::Str(ver.into()));
    (ver, bloq)
}

struct Args {
    vals: HashMap<String, Vec<String>>,
    flags: HashSet<String>,
    positional: Vec<String>,
}

fn parse_args(
    argv: &[String],
    with_value: &[&str],
    multi: &[&str],
    booleans: &[&str],
) -> Result<Args, String> {
    let names: Vec<&str> = with_value
        .iter()
        .chain(multi)
        .chain(booleans)
        .copied()
        .collect();
    let resolve = |opt: &str| -> Result<String, String> {
        let full = format!("--{opt}");
        if names.contains(&opt) {
            return Ok(opt.to_string());
        }
        let hits: Vec<&&str> = names.iter().filter(|n| n.starts_with(opt)).collect();
        match hits.as_slice() {
            [one] => Ok((**one).to_string()),
            [] => Err(format!("unrecognized arguments: {full}")),
            _ => Err(format!("ambiguous option: {full}")),
        }
    };
    let mut a = Args {
        vals: HashMap::new(),
        flags: HashSet::new(),
        positional: Vec::new(),
    };
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if let Some(rest) = arg.strip_prefix("--").filter(|r| !r.is_empty()) {
            let (opt, inline) = match rest.split_once('=') {
                Some((o, v)) => (o, Some(v.to_string())),
                None => (rest, None),
            };
            let name = resolve(opt)?;
            if booleans.contains(&name.as_str()) {
                a.flags.insert(name);
                i += 1;
            } else if multi.contains(&name.as_str()) {
                let mut vs = inline.into_iter().collect::<Vec<_>>();
                i += 1;
                while i < argv.len() && !(argv[i].starts_with('-') && argv[i].len() > 1) {
                    vs.push(argv[i].clone());
                    i += 1;
                }
                if vs.is_empty() {
                    return Err(format!("argument --{name}: expected at least one argument"));
                }
                a.vals.entry(name).or_default().extend(vs);
            } else {
                let v = match inline {
                    Some(v) => {
                        i += 1;
                        v
                    }
                    None => {
                        let v = argv.get(i + 1).filter(|v| !v.starts_with("--")).cloned();
                        i += 2;
                        v.ok_or_else(|| format!("argument --{name}: expected one argument"))?
                    }
                };
                a.vals.insert(name, vec![v]);
            }
        } else {
            a.positional.push(arg.clone());
            i += 1;
        }
    }
    Ok(a)
}

impl Args {
    fn one(&self, k: &str) -> Option<&String> {
        self.vals.get(k).and_then(|v| v.last())
    }
}

pub const USAGE: &str = "uso: kf auditar [--repo R] [--modo rapido|normal|total] [--base REF] [--sp SP.md] [--no-baseline | --baseline F] [--criar-sps --project P [--prefixo S]] [--relatorio F]\n     kf auditar ciclo <estado.json> --achados F [--max 3] [--criar-sps --project P] [--prefixo S] [--ficheiros F... [--raiz D]]\n     kf auditar checklist <codigo|ui|docs>\nModos: rapido = linhas adicionadas; normal = ficheiros alterados por inteiro; total = todo o repo.\nrc: 0 sem achados confirmados (suspeitas não contam), 1 com achados.\n";

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf auditar: error: {msg}\n"),
        2,
    )
}

fn parse_scan(args: &[String]) -> Result<Args, String> {
    parse_args(
        args,
        &[
            "repo",
            "modo",
            "base",
            "sp",
            "baseline",
            "project",
            "prefixo",
            "relatorio",
        ],
        &[],
        &["no-baseline", "criar-sps"],
    )
}

pub struct ProofScope {
    pub repo: String,
    pub sp: Option<String>,
    pub base: Option<String>,
    pub files: usize,
}

pub fn proof_scope(args: &[String]) -> Option<ProofScope> {
    if args.first().is_some_and(|a| {
        matches!(
            a.as_str(),
            "ciclo" | "checklist" | "added-lines" | "-h" | "--help"
        )
    }) {
        return None;
    }
    let a = parse_scan(args).ok()?;
    let repo = a.one("repo").cloned().unwrap_or_else(|| ".".into());
    let base = a.one("base").cloned().unwrap_or_else(|| "HEAD".into());
    let mode = match a.one("modo").map(String::as_str) {
        Some("rapido") => Modo::Rapido,
        Some("total") => Modo::Total,
        _ => Modo::Normal,
    };
    let files = ambito(&repo, mode, &base).ok()?.len();
    Some(ProofScope {
        repo,
        sp: a.one("sp").filter(|s| !s.is_empty()).cloned(),
        base: (mode != Modo::Total).then_some(base),
        files,
    })
}

pub fn run(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("ciclo") => return run_ciclo(&args[1..]),
        Some("checklist") => return run_checklist(&args[1..]),
        Some("added-lines") => return run_added_lines(&args[1..]),
        Some("--help") | Some("-h") => return (USAGE.to_string(), String::new(), 0),
        _ => {}
    }
    let a = match parse_scan(args) {
        Ok(a) => a,
        Err(e) => return usage_error(&e),
    };
    if !a.positional.is_empty() {
        return usage_error(&format!(
            "unrecognized arguments: {}",
            a.positional.join(" ")
        ));
    }
    let modo = match a.one("modo").map(String::as_str).unwrap_or("normal") {
        "rapido" => Modo::Rapido,
        "normal" => Modo::Normal,
        "total" => Modo::Total,
        o => {
            return usage_error(&format!(
                "argument --modo: invalid choice: '{o}' (choose from 'rapido', 'normal', 'total')"
            ))
        }
    };
    let criar = a.flags.contains("criar-sps");
    let project = a.one("project").cloned();
    if criar && project.is_none() {
        return usage_error("--criar-sps exige --project");
    }
    let repo = a.one("repo").cloned().unwrap_or_else(|| ".".into());
    let base = a.one("base").cloned().unwrap_or_else(|| "HEAD".into());
    let sp = a.one("sp").filter(|s| !s.is_empty()).cloned();
    let bp: PathBuf = match a.one("baseline").filter(|s| !s.is_empty()) {
        Some(b) => PathBuf::from(b),
        None => Path::new(&repo).join(".auditar-baseline.json"),
    };
    let mut baseline = HashSet::new();
    if !a.flags.contains("no-baseline") && bp.is_file() {
        let texto = match std::fs::read(&bp)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            Some(t) => t,
            None => {
                return (
                    String::new(),
                    format!("auditar: {}: ilegível\n", bp.display()),
                    1,
                )
            }
        };
        match pyjson::parse(&universal_newlines(&texto)) {
            Ok(J::Arr(items)) => {
                for it in items {
                    if let J::Str(s) = it {
                        baseline.insert(s);
                    }
                }
            }
            Ok(J::Obj(items)) => baseline.extend(items.into_iter().map(|(k, _)| k)),
            Ok(_) => {}
            Err(e) => {
                return (
                    String::new(),
                    format!("auditar: {}: JSON inválido: {}\n", bp.display(), e.msg),
                    1,
                )
            }
        }
    }
    let (ctx, conf, sus) = match auditar(&repo, modo, &base, sp.as_deref(), &baseline) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{e}\n"), 1),
    };
    let rep = relatorio(&ctx, &conf, &sus);
    let mut out = format!("{rep}\n");
    if let Some(r) = a.one("relatorio").filter(|s| !s.is_empty()) {
        if let Err(e) = std::fs::write(r, format!("{rep}\n")) {
            return (out, format!("auditar: {r}: {e}\n"), 1);
        }
    }
    if !conf.is_empty() && criar {
        let prefixo = a
            .one("prefixo")
            .cloned()
            .unwrap_or_else(|| "auditar".into());
        let itens: Vec<(String, String)> = conf
            .iter()
            .map(|c| (c.tipo.clone(), c.onde.clone()))
            .collect();
        for (slug, ok) in criar_sps(&itens, project.as_deref().unwrap_or(""), &prefixo) {
            out += &format!("SP {slug}: {}\n", if ok { "criado" } else { "falhou" });
        }
    }
    (out, String::new(), if conf.is_empty() { 0 } else { 1 })
}

fn run_added_lines(args: &[String]) -> (String, String, i32) {
    let a = match parse_args(args, &["repo", "base"], &[], &[]) {
        Ok(a) => a,
        Err(e) => return usage_error(&e),
    };
    let repo = a.one("repo").cloned().unwrap_or_else(|| ".".to_string());
    let base = a.one("base").cloned().unwrap_or_else(|| "HEAD".to_string());
    match added_lines(&repo, &base) {
        Ok(v) => {
            let rows: Vec<serde_json::Value> = v
                .into_iter()
                .map(|(f, n, t)| serde_json::json!([f, n, t]))
                .collect();
            (
                format!("{}\n", serde_json::Value::Array(rows)),
                String::new(),
                0,
            )
        }
        Err(e) => (String::new(), format!("{e}\n"), 2),
    }
}

fn run_checklist(args: &[String]) -> (String, String, i32) {
    match args.first().and_then(|t| checklist(t)) {
        Some(c) if args.len() == 1 => (format!("{c}\n"), String::new(), 0),
        _ => usage_error("checklist exige um de: codigo, ui, docs"),
    }
}

struct Cycle {
    state_path: String,
    findings_path: String,
    max: i64,
    create_sps: bool,
    project: Option<String>,
    prefix: String,
    root: String,
    files: Option<Vec<String>>,
}

fn parse_cycle(args: &[String]) -> Result<Cycle, String> {
    let a = parse_args(
        args,
        &["achados", "max", "project", "prefixo", "raiz"],
        &["ficheiros"],
        &["criar-sps"],
    )?;
    let Some(state_path) = a.positional.first().cloned() else {
        return Err("the following arguments are required: estado".into());
    };
    if a.positional.len() > 1 {
        return Err(format!(
            "unrecognized arguments: {}",
            a.positional[1..].join(" ")
        ));
    }
    let Some(findings_path) = a.one("achados").cloned() else {
        return Err("the following arguments are required: --achados".into());
    };
    let max: i64 = match a.one("max") {
        None => 3,
        Some(raw) => raw
            .parse()
            .map_err(|_| format!("argument --max: invalid int value: '{raw}'"))?,
    };
    let create_sps = a.flags.contains("criar-sps");
    let project = a.one("project").cloned();
    if create_sps && project.is_none() {
        return Err("--criar-sps exige --project".into());
    }
    Ok(Cycle {
        state_path,
        findings_path,
        max,
        create_sps,
        project,
        prefix: a
            .one("prefixo")
            .cloned()
            .unwrap_or_else(|| "auditar".into()),
        root: a.one("raiz").cloned().unwrap_or_else(|| ".".into()),
        files: a.vals.get("ficheiros").cloned(),
    })
}

fn load_state(path: &str) -> Result<J, String> {
    let ep = Path::new(path);
    if !ep.exists() {
        return Ok(J::Obj(Vec::new()));
    }
    let Some(text) = std::fs::read(ep)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
    else {
        return Err(format!("auditar: {path}: ilegível\n"));
    };
    match pyjson::parse(&universal_newlines(&text)) {
        Ok(j @ J::Obj(_)) => Ok(j),
        Ok(_) => Ok(J::Obj(Vec::new())),
        Err(e) => Err(format!("auditar: {path}: JSON inválido: {}\n", e.msg)),
    }
}

fn finished_cycle(state: &J, path: &str) -> Option<(String, String, i32)> {
    let Some(J::Str(v)) = state.get("veredicto") else {
        return None;
    };
    if v != "APROVADO" && v != "ESCALAR" {
        return None;
    }
    let name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let rc = if v == "APROVADO" { 0 } else { 2 };
    Some((
        format!("{v} (ciclo já terminado; apagar {name} para recomeçar)\n"),
        String::new(),
        rc,
    ))
}

fn files_to_review(estado: &mut J, raiz: &str, fs: &[String]) -> Vec<String> {
    let novos = hashes(raiz, fs);
    let antes = estado.get("hashes").cloned();
    let mut lista: Vec<String> = match &antes {
        None => novos.iter().map(|(f, _)| f.clone()).collect(),
        Some(old) => novos
            .iter()
            .filter(|(f, h)| old.get(f) != Some(&J::Str(h.clone())))
            .map(|(f, _)| f.clone())
            .collect(),
    };
    lista.sort();
    estado.set(
        "hashes",
        J::Obj(novos.into_iter().map(|(f, h)| (f, J::Str(h))).collect()),
    );
    lista
}

fn record_review(state: &mut J, review: &[String]) {
    let Some(J::Arr(mut history)) = state.get("historico").cloned() else {
        return;
    };
    if let Some(J::Obj(last)) = history.last_mut() {
        last.push((
            "rever".into(),
            J::Arr(review.iter().map(|x| J::Str(x.clone())).collect()),
        ));
    }
    state.set("historico", J::Arr(history));
}

fn run_ciclo(args: &[String]) -> (String, String, i32) {
    let cycle = match parse_cycle(args) {
        Ok(c) => c,
        Err(e) => return usage_error(&e),
    };
    let mut estado = match load_state(&cycle.state_path) {
        Ok(s) => s,
        Err(e) => return (String::new(), e, 1),
    };
    if let Some(done) = finished_cycle(&estado, &cycle.state_path) {
        return done;
    }
    let review = cycle
        .files
        .as_ref()
        .map(|fs| files_to_review(&mut estado, &cycle.root, fs));
    let pend = match ler_achados(&cycle.findings_path) {
        Ok(p) => p,
        Err(e) => return (String::new(), format!("{e}\n"), 1),
    };
    let (ver, bloq) = decidir(&mut estado, &pend, cycle.max);
    if let Some(r) = &review {
        record_review(&mut estado, r);
    }
    if let Err(e) = std::fs::write(&cycle.state_path, pyjson::dump(&estado)) {
        return (
            String::new(),
            format!("auditar: {}: {e}\n", cycle.state_path),
            1,
        );
    }
    let iteracao = match estado.get("iteracao") {
        Some(J::Num(n)) => n.clone(),
        _ => "0".into(),
    };
    let mut out = format!(
        "{ver} (iteração {iteracao}/{}, {} bloqueantes)\n",
        cycle.max,
        bloq.len()
    );
    for b in &bloq {
        out += &format!("[bloqueante] {} {}", b.onde, b.desc);
        if !b.verificar.is_empty() {
            out += &format!(" | verificar: {}", b.verificar);
        }
        out.push('\n');
    }
    if let Some(r) = &review {
        let txt = if r.is_empty() {
            "(nada alterado)".to_string()
        } else {
            r.join(", ")
        };
        out += &format!("Rever só: {txt}\n");
    }
    if ver == "CORRIGIR" && cycle.create_sps {
        let itens: Vec<(String, String)> = bloq
            .iter()
            .map(|b| ("ciclo".to_string(), b.onde.clone()))
            .collect();
        for (slug, ok) in criar_sps(
            &itens,
            cycle.project.as_deref().unwrap_or(""),
            &format!("{}-{iteracao}", cycle.prefix),
        ) {
            out += &format!("SP {slug}: {}\n", if ok { "criado" } else { "falhou" });
        }
    }
    let rc = match ver {
        "APROVADO" => 0,
        "CORRIGIR" => 1,
        _ => 2,
    };
    (out, String::new(), rc)
}
