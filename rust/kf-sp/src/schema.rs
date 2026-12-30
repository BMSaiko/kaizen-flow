//! Esquema de um SP (porte de `sp-validate.py`): frontmatter obrigatório, política, gates, comandos e 8 secções.

use crate::frontmatter::{parse, parse_list, Frontmatter, SemFrontmatter};
use crate::gates::{forbidden, parse_gates, problems};
use crate::pytext::{repr, splitlines, strip};
use crate::Aviso;
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

const REQUIRED_FIELDS: [&str; 8] = [
    "status", "created", "updated", "phase", "slug", "date", "project", "priority",
];
const SECTION_NAMES: [&str; 8] = [
    "Role",
    "Context",
    "Objective",
    "Success criteria",
    "Constraints",
    "Seams",
    "Steps",
    "Done-when",
];
/// SPs de `date` ≥ isto exigem gates (modo auto) e o portão de criação (`sp_approval.DESDE`).
const GATES_OBRIGATORIOS_DESDE: &str = "2026-11-13";
const CUTS_REQUIRED_SINCE: &str = "2026-12-26";
pub const CUTS_STEPS_SINCE: &str = "2026-12-31";
pub const SHIP_OBRIGATORIO_DESDE: &str = "2026-12-18";
const CODE_PROJECTS: [&str; 3] = ["kaizen-flow", "atlas", "foodlister"];
const PARAR_SE: [&str; 4] = [
    "gate-falha",
    "ambiguidade",
    "ficheiro-fora-de-escopo",
    "custo",
];

/// Pastas de estado dos SPs.
pub const FOLDERS: [&str; 3] = ["TODO", "Doing", "Done"];

/// Um SP lido: texto (com newlines universais), frontmatter e pasta de estado (se estiver numa).
pub struct Sp<'a> {
    pub(crate) texto: &'a str,
    pub(crate) fm: Frontmatter,
    pub(crate) folder: Option<&'a str>,
}

impl<'a> Sp<'a> {
    /// `folder` = pasta (`TODO|Doing|Done`) ou `None`.
    pub fn new(texto: &'a str, folder: Option<&'a str>) -> Self {
        let fm = parse(texto).unwrap_or_else(|SemFrontmatter| Frontmatter::default());
        Sp { texto, fm, folder }
    }
}

fn heading() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^##[\s\x1c-\x1f]+([0-9]+)\.[\s\x1c-\x1f]*(.*?)[\s\x1c-\x1f]*$")
            .expect("regex fixa válida")
    })
}

/// Mapa número da secção → corpo (texto até ao próximo `## `).
pub(crate) fn sections(texto: &str) -> HashMap<usize, String> {
    let mut found: HashMap<usize, Vec<&str>> = HashMap::new();
    let mut current: Option<usize> = None;
    for line in splitlines(texto) {
        let hit = heading().captures(line).and_then(|c| {
            let n: usize = c[1].parse().ok()?;
            let nome = SECTION_NAMES.get(n.wrapping_sub(1))?;
            c[2].to_lowercase()
                .starts_with(&nome.to_lowercase())
                .then_some(n)
        });
        if let Some(n) = hit {
            current = Some(n);
            found.insert(n, Vec::new());
        } else if line.starts_with("## ") {
            current = None;
        } else if let Some(n) = current {
            found.entry(n).or_default().push(line);
        }
    }
    found
        .into_iter()
        .map(|(n, body)| (n, strip(&body.join("\n")).to_string()))
        .collect()
}

/// Corpo da secção `## <titulo>` (sem numeração).
pub(crate) fn extra(texto: &str, titulo: &str) -> String {
    let mut corpo = Vec::new();
    let mut dentro = false;
    for line in splitlines(texto) {
        if let Some(resto) = line.strip_prefix("## ") {
            dentro = strip(resto)
                .to_lowercase()
                .starts_with(&titulo.to_lowercase());
        } else if dentro {
            corpo.push(line);
        }
    }
    strip(&corpo.join("\n")).to_string()
}

fn enumerado(errors: &mut Vec<Aviso>, fm: &Frontmatter, key: &str, validos: &[&str]) {
    if fm.tem(key) && !validos.contains(&fm.texto(key)) {
        errors.push(format!(
            "{key} '{}' inválido ({})",
            fm.texto(key),
            validos.join("|")
        ));
    }
}

/// `str.isdigit() and int(v) >= 1` para o que o Python aceita (ASCII exato; outros dígitos Unicode contam como ≥ 1).
fn inteiro_positivo(v: &str) -> bool {
    !v.is_empty()
        && v.chars().all(|c| c.is_numeric())
        && (!v.is_ascii() || v.chars().any(|c| c != '0'))
}

fn errors_policy(fm: &Frontmatter) -> Vec<Aviso> {
    let mut errors = Vec::new();
    enumerado(&mut errors, fm, "modo", &["auto", "manual"]);
    enumerado(
        &mut errors,
        fm,
        "michi_modelo",
        &["simples", "default", "complexo", "critico"],
    );
    if fm.tem("execucao") {
        enumerado(&mut errors, fm, "execucao", &["sequencial", "paralelo"]);
        if fm.get("kind") != Some("program") {
            errors.push("execucao só se aplica a SP-mãe (kind: program)".into());
        }
    }
    for key in ["commit", "push", "pr"] {
        enumerado(&mut errors, fm, key, &["auto", "pergunta", "nunca"]);
    }
    if fm.get("push") == Some("auto") && fm.get("commit") == Some("nunca") {
        errors.push("push auto exige commit ≠ nunca".into());
    }
    if fm.get("pr") == Some("auto") && fm.get("push") != Some("auto") {
        errors.push("pr auto exige push auto".into());
    }
    enumerado(&mut errors, fm, "merge", &["auto", "nunca"]);
    if fm.get("merge") == Some("auto") && fm.get("pr") != Some("auto") {
        errors.push("merge auto exige pr auto".into());
    }
    enumerado(
        &mut errors,
        fm,
        "perfil",
        &["cauteloso", "normal", "autonomo"],
    );
    enumerado(&mut errors, fm, "escalar", &["sim", "nao"]);
    for key in ["max_tentativas", "max_requests"] {
        if fm.contem(key) && !inteiro_positivo(fm.texto(key)) {
            errors.push(format!(
                "{key} '{}' tem de ser um inteiro ≥ 1",
                fm.texto(key)
            ));
        }
    }
    let bad: Vec<String> = parse_list(fm.get("parar_se"))
        .into_iter()
        .filter(|x| !PARAR_SE.contains(&x.as_str()))
        .collect();
    if !bad.is_empty() {
        let itens: Vec<String> = bad.iter().map(|s| repr(s)).collect();
        errors.push(format!("parar_se inválido [{}]", itens.join(", ")));
    }
    errors.extend(errors_scope(fm));
    errors
}

fn errors_scope(fm: &Frontmatter) -> Vec<Aviso> {
    let mut errors = Vec::new();
    let globs: Vec<(&str, Vec<String>)> = ["escopo", "fora_de_escopo"]
        .iter()
        .map(|k| (*k, parse_list(fm.get(k))))
        .collect();
    for (key, vals) in &globs {
        if fm.contem(key) && vals.is_empty() {
            errors.push(format!("{key} vazio"));
        }
        for g in vals {
            if g.replace('\\', "/").split('/').any(|p| p == "..") {
                errors.push(format!("{key}: glob inválido '{g}'"));
            }
        }
    }
    if !globs[1].1.is_empty() && globs[0].1.is_empty() {
        errors.push("fora_de_escopo exige escopo".into());
    }
    errors
}

fn errors_gates(fm: &Frontmatter, texto: &str) -> Vec<Aviso> {
    let mut errors = Vec::new();
    let gates = parse_gates(texto);
    let programa = fm.get("kind") == Some("program");
    if fm.get("perfil") == Some("autonomo") && gates.is_empty() {
        errors.push("perfil autonomo exige gates".into());
    }
    if fm.get("modo") == Some("auto")
        && !programa
        && fm.texto("date") >= GATES_OBRIGATORIOS_DESDE
        && gates.is_empty()
    {
        errors.push(format!(
            "modo auto exige 'gates:' executáveis (SP de {GATES_OBRIGATORIOS_DESDE} em diante)"
        ));
    }
    errors.extend(problems(&gates));
    errors.extend(errors_new(fm, texto));
    if fm.get("ui") == Some("sim") && extra(texto, "Esboço").is_empty() {
        errors.push("ui: sim exige a secção '## Esboço' (ASCII ou mermaid)".into());
    }
    errors
}

fn cuts_exempt(fm: &Frontmatter) -> bool {
    fm.get("kind") == Some("program") || fm.tem("origem")
}

pub fn cuts_required(text: &str) -> bool {
    crate::frontmatter::parse(text)
        .is_ok_and(|fm| fm.texto("date") >= CUTS_REQUIRED_SINCE && !cuts_exempt(&fm))
}

pub fn cuts_steps_required(text: &str) -> bool {
    crate::frontmatter::parse(text).is_ok_and(|fm| {
        let date = fm.texto("date");
        date.parse::<jiff::civil::Date>().is_ok() && date >= CUTS_STEPS_SINCE && !cuts_exempt(&fm)
    })
}

fn cuts_message(fm: &Frontmatter, texto: &str) -> Option<String> {
    let slug = fm.texto("slug");
    if slug.is_empty() {
        return None;
    }
    let dirs = crate::plan_cuts::plan_dirs_for(std::path::Path::new("."), slug);
    crate::plan_cuts::cuts_gap(texto, &dirs, slug).map(|gap| gap.message)
}

/// Regras de SP novo (date ≥ GATES_OBRIGATORIOS_DESDE, não programa, sem origem):
/// gates executáveis, secção Decisões não vazia e, desde CUTS_REQUIRED_SINCE, '## Cortes'.
/// Partilhado com `sp-new` (aviso na criação).
pub fn errors_new(fm: &Frontmatter, texto: &str) -> Vec<Aviso> {
    let programa = fm.get("kind") == Some("program");
    let novo = fm.texto("date") >= GATES_OBRIGATORIOS_DESDE && !programa && !fm.tem("origem");
    if !novo {
        return Vec::new();
    }
    let mut errors = Vec::new();
    if parse_gates(texto).is_empty() {
        errors
            .push("SP novo exige 'gates:' executáveis (ponto 6 do grill: gate executável)".into());
    }
    if extra(texto, "Decisões").is_empty() {
        errors.push("SP novo exige '## Decisões' não vazia (o grill-me fica registado)".into());
    }
    if cuts_required(texto) {
        errors.extend(cuts_message(fm, texto));
    }
    errors
}

fn errors_commands(fm: &Frontmatter, folder: Option<&str>) -> Vec<Aviso> {
    let mut errors = Vec::new();
    if fm.contem("permitir") {
        let cmds: Vec<&str> = fm
            .texto("permitir")
            .split(';')
            .map(strip)
            .filter(|c| !c.is_empty())
            .collect();
        if cmds.is_empty() {
            errors.push("permitir vazio".into());
        }
        for c in cmds {
            if let Some(mau) = forbidden(c) {
                errors.push(format!("permitir proibido ({mau}): {c}"));
            }
        }
    }
    if fm.contem("prova") {
        let prova = fm.texto("prova");
        if prova.is_empty() {
            errors.push("prova vazia".into());
        } else if let Some(mau) = forbidden(prova) {
            errors.push(format!("prova proibida ({mau}): {prova}"));
        }
    }
    if let Some(pasta) = folder {
        if fm.tem("status") && fm.texto("status") != pasta {
            errors.push(format!("status '{}' ≠ pasta '{pasta}'", fm.texto("status")));
        }
    }
    errors
}

fn errors_frontmatter(sp: &Sp) -> Vec<Aviso> {
    let mut errors: Vec<Aviso> = REQUIRED_FIELDS
        .iter()
        .filter(|f| !sp.fm.tem(f))
        .map(|f| format!("frontmatter sem '{f}'"))
        .collect();
    errors.extend(errors_policy(&sp.fm));
    errors.extend(errors_gates(&sp.fm, sp.texto));
    errors.extend(errors_commands(&sp.fm, sp.folder));
    errors.extend(errors_ship(&sp.fm, sp.texto, sp.folder));
    errors
}

pub fn is_code_project(project: &str) -> bool {
    CODE_PROJECTS.contains(&project)
}

fn errors_ship(fm: &Frontmatter, texto: &str, folder: Option<&str>) -> Vec<Aviso> {
    if folder == Some("Done")
        || fm.get("kind") == Some("program")
        || fm.texto("date") < SHIP_OBRIGATORIO_DESDE
        || !is_code_project(fm.texto("project"))
    {
        return Vec::new();
    }
    let mut errors = Vec::new();
    if fm.get("pr") != Some("auto") {
        errors.push("SP de repo de código exige 'pr: auto'".into());
    }
    if fm.get("merge").is_none() {
        errors.push("SP de repo de código exige 'merge' explícito (auto|pergunta|nunca)".into());
    }
    let ship = Regex::new(r"(?i)\bship\b").expect("regex fixa válida");
    let steps = sections(texto).get(&7).cloned().unwrap_or_default();
    if !ship.is_match(&steps) {
        errors.push("SP de repo de código exige a fase Ship em '7. Steps'".into());
    }
    errors
}

/// Erros do SP (vazio = válido), pela mesma ordem do `.py`.
pub fn validate(sp: &Sp) -> Vec<Aviso> {
    let mut errors = if sp.fm.vazio() {
        vec!["frontmatter em falta".to_string()]
    } else {
        errors_frontmatter(sp)
    };
    let secoes = sections(sp.texto);
    for (i, nome) in SECTION_NAMES.iter().enumerate() {
        match secoes.get(&(i + 1)) {
            None => errors.push(format!("secção em falta: {}. {nome}", i + 1)),
            Some(corpo) if corpo.is_empty() => {
                errors.push(format!("secção vazia: {}. {nome}", i + 1))
            }
            Some(_) => {}
        }
    }
    errors
}

/// Avisos (não bloqueiam): SP `modo: auto` sem gates executáveis.
pub fn warnings(sp: &Sp) -> Vec<Aviso> {
    let mut out = Vec::new();
    if sp.fm.get("modo") == Some("auto") && parse_gates(sp.texto).is_empty() {
        out.push("modo auto sem 'gates:' (a verificação fica inferida)".to_string());
    }
    if !cuts_required(sp.texto) && !cuts_exempt(&sp.fm) && sp.folder != Some("Done") {
        out.extend(cuts_message(&sp.fm, sp.texto));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUTS: &str = "## Cortes\n- nenhum: x\n";

    fn sp_base(extra_fm: &str, corpo_extra: &str) -> String {
        let mut t = format!("---\nstatus: TODO\ncreated: c\nupdated: u\nphase: SP\nslug: s\ndate: 2026-10-18\nproject: p\npriority: P2\n{extra_fm}---\n");
        for (i, n) in [
            "Role",
            "Context",
            "Objective",
            "Success criteria",
            "Constraints",
            "Seams",
            "Steps",
            "Done-when",
        ]
        .iter()
        .enumerate()
        {
            t.push_str(&format!("## {}. {n}\ncorpo\n\n", i + 1));
        }
        t + corpo_extra
    }

    fn erros(texto: &str, folder: Option<&str>) -> Vec<Aviso> {
        validate(&Sp::new(texto, folder))
    }

    #[test]
    fn valido_nao_tem_erros() {
        assert!(erros(&sp_base("", ""), Some("TODO")).is_empty());
    }

    #[test]
    fn campos_em_falta_tipos_errados_e_pasta() {
        let t = sp_base("", "").replace("priority: P2\n", "");
        assert_eq!(erros(&t, Some("TODO")), vec!["frontmatter sem 'priority'"]);
        assert_eq!(
            erros(&sp_base("modo: semi\n", ""), Some("TODO")),
            vec!["modo 'semi' inválido (auto|manual)"]
        );
        assert_eq!(
            erros(&sp_base("max_tentativas: 0\n", ""), None),
            vec!["max_tentativas '0' tem de ser um inteiro ≥ 1"]
        );
        assert_eq!(
            erros(&sp_base("", "").replace("TODO", "Doing"), Some("TODO")),
            vec!["status 'Doing' ≠ pasta 'TODO'"]
        );
    }

    #[test]
    fn seccoes_em_falta_e_vazias() {
        let t = sp_base("", "").replace("## 5. Constraints\ncorpo\n", "");
        assert_eq!(erros(&t, None), vec!["secção em falta: 5. Constraints"]);
        let t = sp_base("", "").replace("## 8. Done-when\ncorpo\n", "## 8. Done-when\n");
        assert_eq!(erros(&t, None), vec!["secção vazia: 8. Done-when"]);
        assert_eq!(erros("# só corpo\n", None)[0], "frontmatter em falta");
    }

    #[test]
    fn listas_depends_on_e_parar_se() {
        assert_eq!(
            erros(&sp_base("parar_se: [gate-falha, sempre]\n", ""), None),
            vec!["parar_se inválido ['sempre']"]
        );
        assert!(erros(&sp_base("parar_se: [gate-falha, custo]\n", ""), None).is_empty());
    }

    #[test]
    fn escopo_e_politica() {
        assert_eq!(erros(&sp_base("escopo:\n", ""), None), vec!["escopo vazio"]);
        assert_eq!(
            erros(&sp_base("fora_de_escopo: [x]\n", ""), None),
            vec!["fora_de_escopo exige escopo"]
        );
        assert_eq!(
            erros(&sp_base("escopo: [../x]\n", ""), None),
            vec!["escopo: glob inválido '../x'"]
        );
        assert_eq!(
            erros(&sp_base("push: auto\ncommit: nunca\n", ""), None),
            vec!["push auto exige commit ≠ nunca"]
        );
    }

    #[test]
    fn gates_por_data_e_aviso() {
        let auto_novo = sp_base("modo: auto\n", CUTS).replace("2026-10-18", "2026-11-13")
            + "\n## Decisões\n- x\n";
        let e = erros(&auto_novo, None);
        assert!(e.iter().any(|m| m.starts_with("modo auto exige 'gates:'")));
        assert_eq!(
            warnings(&Sp::new(&auto_novo, None)),
            vec!["modo auto sem 'gates:' (a verificação fica inferida)"]
        );
        let antigo = sp_base("modo: auto\n", CUTS);
        assert!(erros(&antigo, None).is_empty());
    }

    fn has(e: &[Aviso], frag: &str) -> bool {
        e.iter().any(|m| m.contains(frag))
    }

    const GATES: &str =
        "gates:\n  - cmd: python -I scripts/test_sp_list.py\n    timeout: 60\n  - cmd: npm test\n";

    fn novo(modo: &str, extra: &str, data: &str, decisoes: bool) -> String {
        let t = sp_base(&format!("modo: {modo}\n{extra}"), "").replace("2026-10-18", data);
        if decisoes && data >= "2026-11-13" {
            t + "\n## Decisões\n- decisão do grill\n"
        } else {
            t
        }
    }

    #[test]
    fn modo_valido_e_folder_none() {
        assert!(erros(&sp_base("modo: auto\n", ""), Some("TODO")).is_empty());
        assert!(erros(&sp_base("modo: manual\n", ""), Some("TODO")).is_empty());
        assert!(erros(&sp_base("", "").replace("TODO", "Doing"), None).is_empty());
    }

    #[test]
    fn autorizacoes() {
        for extra in [
            "commit: auto\npush: nunca\npr: nunca\n",
            "commit: pergunta\npush: auto\npr: auto\n",
            "restricoes: pasta X intocável\n",
        ] {
            assert!(
                erros(&sp_base(extra, ""), Some("TODO")).is_empty(),
                "{extra}"
            );
        }
        for (extra, frag) in [
            ("push: sim\n", "push"),
            ("commit: nunca\npush: auto\n", "commit"),
            ("commit: auto\npush: pergunta\npr: auto\n", "push"),
        ] {
            let e = erros(&sp_base(extra, ""), Some("TODO"));
            assert!(e.len() == 1 && e[0].contains(frag), "{extra}: {e:?}");
        }
    }

    #[test]
    fn gates_validos_e_invalidos() {
        assert!(erros(
            &sp_base(&format!("{GATES}prova: python -I scripts/x.py\n"), ""),
            Some("TODO")
        )
        .is_empty());
        for (gates, msg) in [
            ("gates:\n  - cmd:\n", "vazio"),
            (
                "gates:\n  - cmd: npm test\n  - cmd: npm test\n",
                "duplicado",
            ),
            ("gates:\n  - cmd: git reset --hard\n", "proibido"),
            ("gates:\n  - cmd: cat .env.local\n", "proibido"),
        ] {
            assert!(
                has(&erros(&sp_base(gates, ""), Some("TODO")), msg),
                "{gates}"
            );
        }
    }

    #[test]
    fn prova_vazia_e_proibida() {
        assert!(has(&erros(&sp_base("prova:\n", ""), Some("TODO")), "prova"));
        assert!(has(
            &erros(&sp_base("prova: type .env\n", ""), Some("TODO")),
            "prova proibida"
        ));
    }

    #[test]
    fn aviso_modo_auto_sem_gates() {
        assert!(!warnings(&Sp::new(&sp_base("modo: auto\n", CUTS), None)).is_empty());
        assert!(warnings(&Sp::new(
            &sp_base(&format!("modo: auto\n{GATES}"), CUTS),
            None
        ))
        .is_empty());
        assert!(warnings(&Sp::new(&sp_base("modo: manual\n", CUTS), None)).is_empty());
        assert!(erros(&sp_base("modo: auto\n", ""), Some("TODO")).is_empty());
    }

    #[test]
    fn perfil() {
        for extra in [
            "perfil: cauteloso\n".to_string(),
            "perfil: normal\nmax_tentativas: 3\nmax_requests: 40\nparar_se: [gate-falha, custo]\n"
                .to_string(),
            format!("perfil: autonomo\n{GATES}"),
        ] {
            assert!(
                erros(&sp_base(&extra, ""), Some("TODO")).is_empty(),
                "{extra}"
            );
        }
        for (extra, frag) in [
            ("perfil: ousado\n", "perfil"),
            ("max_tentativas: 0\n", "max_tentativas"),
            ("max_requests: muitos\n", "max_requests"),
            ("parar_se: [gate-falha, sempre]\n", "parar_se"),
            ("perfil: autonomo\n", "gates"),
        ] {
            let e = erros(&sp_base(extra, ""), Some("TODO"));
            assert!(e.len() == 1 && e[0].contains(frag), "{extra}: {e:?}");
        }
    }

    #[test]
    fn permitir_proibido_ou_vazio() {
        let e = erros(&sp_base("permitir: git reset --hard\n", ""), None);
        assert!(e
            .iter()
            .any(|m| m.contains("permitir") && m.contains("git reset --hard")));
        assert!(has(
            &erros(&sp_base("permitir:\n", ""), None),
            "permitir vazio"
        ));
        assert!(!has(
            &erros(&sp_base("permitir: npm test\n", ""), None),
            "permitir"
        ));
    }

    #[test]
    fn michi_modelo_e_execucao() {
        for (extra, frag) in [
            ("michi_modelo: xl\n", "michi_modelo"),
            ("kind: program\nexecucao: aos-saltos\n", "execucao"),
            ("execucao: paralelo\n", "só se aplica a SP-mãe"),
        ] {
            assert!(
                has(&erros(&sp_base(extra, ""), Some("TODO")), frag),
                "{extra}"
            );
        }
        for extra in [
            "",
            "michi_modelo: simples\n",
            "michi_modelo: complexo\n",
            "michi_modelo: critico\n",
            "kind: program\nexecucao:\n",
            "kind: program\nexecucao: sequencial\n",
        ] {
            assert!(
                erros(&sp_base(extra, ""), Some("TODO")).is_empty(),
                "{extra}"
            );
        }
    }

    #[test]
    fn merge_valores_e_exige_pr_auto() {
        let ok = "commit: auto\npush: auto\npr: auto\nmerge: auto\n";
        assert!(erros(&sp_base(ok, ""), Some("TODO")).is_empty());
        assert!(erros(&sp_base("merge: nunca\n", ""), Some("TODO")).is_empty());
        assert!(has(
            &erros(&sp_base("merge: talvez\n", ""), Some("TODO")),
            "merge"
        ));
        let e = erros(
            &sp_base("commit: auto\npush: auto\npr: nunca\nmerge: auto\n", ""),
            Some("TODO"),
        );
        assert!(has(&e, "merge auto exige pr auto"));
    }

    #[test]
    fn gates_obrigatorios_por_data() {
        assert!(has(
            &erros(&novo("auto", "", "2026-11-13", true), Some("TODO")),
            "gates"
        ));
        assert!(erros(&novo("auto", GATES, "2026-11-13", true), Some("TODO")).is_empty());
        let antigo = novo("auto", "", "2026-11-12", true);
        assert!(erros(&antigo, Some("TODO")).is_empty());
        assert!(!warnings(&Sp::new(&antigo, None)).is_empty());
        assert!(has(
            &erros(&novo("manual", "", "2026-11-13", true), Some("TODO")),
            "gates"
        ));
        assert!(erros(&novo("manual", "", "2026-11-12", true), Some("TODO")).is_empty());
        let prog = novo(
            "auto",
            "kind: program\nchildren:\n  - slug: a\n    depends_on: []\n    state: TODO\n",
            "2026-11-13",
            true,
        );
        assert!(!has(&erros(&prog, Some("TODO")), "gates"));
    }

    #[test]
    fn decisoes_e_esboco() {
        let base = novo("auto", GATES, "2026-11-13", false);
        assert!(has(&erros(&base, None), "Decisões"));
        assert!(!has(
            &erros(&(base + "## Decisões\n- uma decisão\n"), None),
            "Decisões"
        ));
        let origem = novo(
            "auto",
            &format!("{GATES}origem: auditar:x\n"),
            "2026-11-13",
            false,
        );
        assert!(!has(&erros(&origem, None), "Decisões"));
        let antigo = novo("auto", GATES, "2026-11-12", false);
        assert!(!has(&erros(&antigo, None), "Decisões"));
        let ui = novo("auto", &format!("{GATES}ui: sim\n"), "2026-11-13", true);
        assert!(has(&erros(&ui, None), "Esboço"));
        assert!(!has(&erros(&(ui + "## Esboço\n+--+\n"), None), "Esboço"));
    }

    #[test]
    fn erros_novo_partilhado_com_sp_new() {
        let e = |extra: &str, data: &str, decisoes: bool| -> Vec<Aviso> {
            let t = novo("auto", extra, data, decisoes);
            let sp = Sp::new(&t, None);
            errors_new(&sp.fm, sp.texto)
        };
        assert_eq!(e("", "2026-11-13", false).len(), 2);
        assert!(e(GATES, "2026-11-13", true).is_empty());
        assert!(e("", "2026-11-12", false).is_empty());
        let prog = novo(
            "auto",
            "kind: program\nchildren:\n  - slug: a\n    depends_on: []\n    state: TODO\n",
            "2026-11-13",
            false,
        );
        let sp = Sp::new(&prog, None);
        assert!(errors_new(&sp.fm, sp.texto).is_empty());
        let origem = novo(
            "auto",
            &format!("{GATES}origem: auditar:x\n"),
            "2026-11-13",
            false,
        );
        let sp = Sp::new(&origem, None);
        assert!(errors_new(&sp.fm, sp.texto).is_empty());
    }

    #[test]
    fn escalar() {
        assert!(erros(&sp_base("escalar: sim\n", ""), Some("TODO")).is_empty());
        let e = erros(&sp_base("escalar: talvez\n", ""), Some("TODO"));
        assert!(e.len() == 1 && e[0].contains("escalar"), "{e:?}");
    }

    fn code_sp(fm_extra: &str, steps: &str) -> String {
        sp_base(&format!("project: kaizen-flow\n{fm_extra}"), "")
            .replace("project: p\n", "")
            .replace("2026-10-18", "2026-12-18")
            .replace("## 7. Steps\ncorpo", &format!("## 7. Steps\n{steps}"))
    }

    fn ship_errors(t: &str) -> Vec<Aviso> {
        erros(t, Some("TODO"))
            .into_iter()
            .filter(|m| m.contains("repo de código"))
            .collect()
    }

    #[test]
    fn code_repo_requires_pr_auto_merge_and_ship_step() {
        let ok = code_sp("pr: auto\nmerge: auto\n", "1. x\n2. Ship (obrigatorio)");
        assert!(ship_errors(&ok).is_empty(), "{:?}", ship_errors(&ok));
        let bad_pr = code_sp("pr: nunca\nmerge: auto\n", "1. Ship");
        assert_eq!(
            ship_errors(&bad_pr),
            vec!["SP de repo de código exige 'pr: auto'"]
        );
        let no_merge = code_sp("pr: auto\n", "1. Ship");
        assert!(has(&ship_errors(&no_merge), "'merge' explícito"));
        let no_ship = code_sp("pr: auto\nmerge: nunca\n", "1. x");
        assert!(has(&ship_errors(&no_ship), "fase Ship"));
    }

    #[test]
    fn ship_rules_skip_vault_old_done_and_programs() {
        let vault = code_sp("", "1. x").replace("kaizen-flow", "vault-notes");
        assert!(ship_errors(&vault).is_empty());
        let old = code_sp("", "1. x").replace("2026-12-18", "2026-12-17");
        assert!(ship_errors(&old).is_empty());
        let done = code_sp("", "1. x");
        assert!(erros(&done, Some("Done"))
            .iter()
            .all(|m| !m.contains("repo de código")));
        let program = code_sp("kind: program\n", "1. x");
        assert!(ship_errors(&program).is_empty());
    }

    #[test]
    fn new_sp_needs_cuts_in_sp_or_plan() {
        let root = kf_test::env_guard::CentralRoot::new("schema-cuts");
        let new = |body: &str| {
            sp_base("", body)
                .replace("slug: s\n", "slug: schema-cuts-probe\n")
                .replace("date: 2026-10-18", "date: 2026-12-28")
        };
        let cuts = |text: &str| {
            erros(text, Some("TODO"))
                .iter()
                .any(|e| e.contains("lists no cuts"))
        };
        assert!(cuts(&new("")));
        assert!(cuts(&new("## Cortes\n")));
        assert!(!cuts(&new("## Cortes\n- nenhum: x\n")));
        let plans = root.join("p").join("plans").join("_approved");
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::write(
            plans.join("_PLAN_1.md"),
            "schema-cuts-probe\n## Cortes\n- nenhum: x\n",
        )
        .unwrap();
        assert!(!cuts(&new("")));
    }
}
