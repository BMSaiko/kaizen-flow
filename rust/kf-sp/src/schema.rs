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
/// SPs de `date` ≥ isto exigem gates (modo auto) e o portão de criação (`sp_aprovacao.DESDE`).
const GATES_OBRIGATORIOS_DESDE: &str = "2026-11-13";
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
    texto: &'a str,
    fm: Frontmatter,
    folder: Option<&'a str>,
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

fn erros_politica(fm: &Frontmatter) -> Vec<Aviso> {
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
    errors.extend(erros_escopo(fm));
    errors
}

fn erros_escopo(fm: &Frontmatter) -> Vec<Aviso> {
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

fn erros_gates(fm: &Frontmatter, texto: &str) -> Vec<Aviso> {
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
    let novo = fm.texto("date") >= GATES_OBRIGATORIOS_DESDE && !programa && !fm.tem("origem");
    if novo && gates.is_empty() {
        errors
            .push("SP novo exige 'gates:' executáveis (ponto 6 do grill: gate executável)".into());
    }
    if novo && extra(texto, "Decisões").is_empty() {
        errors.push("SP novo exige '## Decisões' não vazia (o grill-me fica registado)".into());
    }
    if fm.get("ui") == Some("sim") && extra(texto, "Esboço").is_empty() {
        errors.push("ui: sim exige a secção '## Esboço' (ASCII ou mermaid)".into());
    }
    errors
}

fn erros_comandos(fm: &Frontmatter, folder: Option<&str>) -> Vec<Aviso> {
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

fn erros_frontmatter(sp: &Sp) -> Vec<Aviso> {
    let mut errors: Vec<Aviso> = REQUIRED_FIELDS
        .iter()
        .filter(|f| !sp.fm.tem(f))
        .map(|f| format!("frontmatter sem '{f}'"))
        .collect();
    errors.extend(erros_politica(&sp.fm));
    errors.extend(erros_gates(&sp.fm, sp.texto));
    errors.extend(erros_comandos(&sp.fm, sp.folder));
    errors
}

/// Erros do SP (vazio = válido), pela mesma ordem do `.py`.
pub fn validate(sp: &Sp) -> Vec<Aviso> {
    let mut errors = if sp.fm.vazio() {
        vec!["frontmatter em falta".to_string()]
    } else {
        erros_frontmatter(sp)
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
    if sp.fm.get("modo") == Some("auto") && parse_gates(sp.texto).is_empty() {
        return vec!["modo auto sem 'gates:' (a verificação fica inferida)".to_string()];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let auto_novo = sp_base("modo: auto\n", "").replace("2026-10-18", "2026-11-13")
            + "\n## Decisões\n- x\n";
        let e = erros(&auto_novo, None);
        assert!(e.iter().any(|m| m.starts_with("modo auto exige 'gates:'")));
        assert_eq!(
            warnings(&Sp::new(&auto_novo, None)),
            vec!["modo auto sem 'gates:' (a verificação fica inferida)"]
        );
        let antigo = sp_base("modo: auto\n", "");
        assert!(erros(&antigo, None).is_empty());
    }
}
