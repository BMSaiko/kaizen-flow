//! `kf pr-corpo`: paridade com `core/scripts/pr_corpo.py` (corpo do PR a partir do SP, da auditoria e do veredicto; `--criar` abre o PR com `gh`).
use kf_sp::frontmatter;
use kf_sp::pyargs::{parse, Args as Parsed, Opt, AJUDA};
use kf_sp::pytext::{is_space, strip, universal_newlines};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const TEMPLATE: &str = include_str!("../PR_TEMPLATE.md");

pub const USO: &str = "usage: kf pr-corpo [-h] [--veredicto VEREDICTO] [--auditoria AUDITORIA]\n                   [--repo REPO]\n                   [--titulo TITULO] [--base BASE] [--pacote PACOTE]\n                   [--url-base URL_BASE] [--criar] [--dry-run]\n                   sp\n";

fn prefixo_ci(s: &str, p: &str) -> Option<usize> {
    let mut it = s.char_indices();
    let mut fim = 0;
    for pc in p.chars() {
        let (i, tc) = it.next()?;
        if pc != tc && pc.to_lowercase().ne(tc.to_lowercase()) {
            return None;
        }
        fim = i + tc.len_utf8();
    }
    Some(fim)
}

fn abre_seccao(t: &str) -> bool {
    t.strip_prefix("##")
        .and_then(|r| r.chars().next())
        .is_some_and(is_space)
}

/// Corpo (sem `strip`) da primeira secção `## <titulo>...` até ao próximo `## `; prefixo sem distinguir maiúsculas.
pub(crate) fn seccao_bruta(texto: &str, titulo: &str) -> String {
    let inicios: Vec<usize> = std::iter::once(0)
        .chain(texto.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    for &p in &inicios {
        let Some(r) = texto[p..].strip_prefix("##") else {
            continue;
        };
        let r = r.trim_start_matches(is_space);
        let Some(n) = prefixo_ci(r, titulo) else {
            continue;
        };
        let Some(nl) = r[n..].find('\n') else {
            continue;
        };
        let ini = texto.len() - r.len() + n + nl + 1;
        let fim = inicios
            .iter()
            .copied()
            .filter(|&s| s >= ini)
            .find(|&s| abre_seccao(&texto[s..]))
            .unwrap_or(texto.len());
        return texto[ini..fim].to_string();
    }
    String::new()
}

fn seccao(texto: &str, titulos: &[&str]) -> String {
    for t in titulos {
        let c = strip(&seccao_bruta(texto, t)).to_string();
        if !c.is_empty() {
            return c;
        }
    }
    String::new()
}

fn campo(texto: &str, chave: &str) -> String {
    frontmatter::parse(texto)
        .ok()
        .and_then(|f| f.get(chave).map(str::to_string))
        .and_then(|v| v.split_whitespace().next().map(str::to_string))
        .unwrap_or_default()
}

/// Texto entre as cercas `---` do frontmatter ("" se não há ou não fecha).
fn bloco(texto: &str) -> &str {
    let Some(resto) = texto.strip_prefix("---\n") else {
        return "";
    };
    resto.find("\n---").map_or("", |i| &resto[..i])
}

fn proofs_and_gates(sp: &str) -> Vec<String> {
    let mut linhas = Vec::new();
    let rx = kf_core::rx!(r"[\w./\\-]*proofs[/\\][\w./\-]+");
    let caminhos: BTreeSet<&str> = rx.find_iter(sp).map(|m| m.as_str()).collect();
    if !caminhos.is_empty() {
        linhas.push(format!(
            "Provas: {}",
            caminhos
                .iter()
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut cmds = Vec::new();
    let mut resto = bloco(sp);
    while let Some(i) = resto.find("cmd:") {
        let r = resto[i + 4..].trim_start_matches(is_space);
        let linha = r.split('\n').next().unwrap_or("");
        if linha.is_empty() {
            resto = &resto[i + 4..];
            continue;
        }
        cmds.push(format!("`{}`", strip(linha)));
        resto = &r[linha.len()..];
    }
    if !cmds.is_empty() {
        linhas.push(format!("Gates: {}", cmds.join("; ")));
    }
    linhas
}

fn git_ramos(repo: &str) -> String {
    kf_git::command()
        .args(["-C", repo, "branch", "-r"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn kf_bin() -> String {
    std::env::var("KF_BIN")
        .ok()
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "kf".into())
}

/// Linha curta do `kf docs-check --changed <base> --json` para a secção Prova;
/// spawn error, rc fora de 0/1 ou json inválido dão «Docs-check: pending» sem falhar.
pub fn docs_check_resumo(repo: &str, base: &str) -> String {
    let out = match Command::new(kf_bin())
        .args(["docs-check", "--changed", base, "--json"])
        .current_dir(repo)
        .output()
    {
        Ok(o) => o,
        Err(_) => return "Docs-check: pending".into(),
    };
    match out.status.code() {
        Some(0) | Some(1) => {}
        _ => return "Docs-check: pending".into(),
    }
    let v: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(_) => return "Docs-check: pending".into(),
    };
    let Some(e) = v.get("errors").and_then(Value::as_u64) else {
        return "Docs-check: pending".into();
    };
    let Some(w) = v.get("warnings").and_then(Value::as_u64) else {
        return "Docs-check: pending".into();
    };
    if e == 0 && w == 0 {
        "Docs-check: limpo".into()
    } else {
        format!("Docs-check: {e} erros, {w} avisos")
    }
}

/// `(base, candidatos)`: ramos remotos main/master/dev; base só se houver exatamente um.
pub(crate) fn base_de(saida: &str) -> (Option<String>, Vec<String>) {
    let nomes: BTreeSet<&str> = saida
        .lines()
        .filter(|l| l.contains('/') && !l.contains("->"))
        .filter_map(|l| strip(l).split_once('/').map(|x| x.1))
        .collect();
    let cand: Vec<String> = ["main", "master", "dev"]
        .iter()
        .filter(|b| nomes.contains(*b))
        .map(|b| b.to_string())
        .collect();
    (
        if cand.len() == 1 {
            Some(cand[0].clone())
        } else {
            None
        },
        cand,
    )
}

fn audit_kaizen(repo: &str) -> Option<String> {
    match Command::new("kf")
        .args(["privacy-audit", "."])
        .current_dir(repo)
        .output()
    {
        Ok(o) if o.status.success() => None,
        Ok(o) => {
            let t = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            let t = strip(&t);
            Some(if t.is_empty() {
                format!("rc {}", o.status.code().unwrap_or(-1))
            } else {
                t.to_string()
            })
        }
        Err(e) => Some(e.to_string()),
    }
}

fn lista(d: &Value, chave: &str) -> Vec<String> {
    d.get(chave)
        .and_then(Value::as_array)
        .map(|a| a.iter().map(pystr).collect())
        .unwrap_or_default()
}

/// «Como validar», «Como reverter» e as imagens do pacote `provas.json` (vazio sem pacote).
pub fn proofs_block(pasta: &str, url_base: &str) -> Result<String, String> {
    let f = Path::new(pasta).join("provas.json");
    if !f.is_file() {
        return Ok(String::new());
    }
    let d: Value = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut out: Vec<String> = vec!["## Como validar".into()];
    out.extend(lista(&d, "experimentar").iter().map(|c| format!("- `{c}`")));
    out.extend(["".into(), "## Como reverter".into()]);
    out.extend(lista(&d, "reverter").iter().map(|c| format!("- `{c}`")));
    out.push("".into());
    if let Some(m) = d
        .get("mermaid")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
    {
        out.extend([
            "## Diagrama".into(),
            format!("```mermaid\n{m}\n```"),
            "".into(),
        ]);
    }
    if let Some(imgs) = d
        .get("imagens")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty() && !url_base.is_empty())
    {
        out.push("## Imagens".into());
        for im in imgs {
            let g = |k: &str| {
                im.get(k)
                    .map(pystr)
                    .ok_or_else(|| format!("KeyError: '{k}'"))
            };
            let (fich, leg, tipo) = (g("ficheiro")?, g("legenda")?, g("tipo")?);
            let alvo = format!("{}/{fich}?raw=true", url_base.trim_end_matches('/'));
            out.push(format!("**{leg}** ({tipo})\n\n![{leg}]({alvo})\n"));
        }
    }
    Ok(out.join("\n"))
}

/// `str()` do Python para o valor JSON (inteiros, textos, None, True/False; floats com `.0`).
fn pystr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::String(s) => s.clone(),
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.fract() == 0.0 && f.abs() < 1e16 {
                format!("{f:.1}")
            } else {
                f.to_string()
            }
        }
        o => o.to_string(),
    }
}

/// `(corpo, completo)`.
pub fn corpo(
    sp: &str,
    auditoria: Option<&str>,
    pacote: &str,
    url_base: &str,
    docs: &str,
) -> Result<(String, bool), String> {
    let mut feito = {
        let o = seccao(sp, &["3. Objective", "Objective"]);
        if o.is_empty() {
            seccao(sp, &["Progresso"])
        } else {
            o
        }
    };
    let progresso = seccao(sp, &["Progresso"]);
    if !progresso.is_empty() && !feito.contains(&progresso) {
        feito = strip(&format!("{feito}\n\n{progresso}")).to_string();
    }
    let decisoes = seccao(sp, &["Decisões", "Decisoes"]);
    let por_fazer = Some(seccao(sp, &["Por fazer"]))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Nada em aberto.".into());
    let mut partes = vec![seccao(sp, &["Prova de done", "Prova"])];
    partes.extend(proofs_and_gates(sp));
    partes.push(docs.to_string());
    let visuais = if pacote.is_empty() {
        String::new()
    } else {
        proofs_block(pacote, url_base)?
    };
    if visuais.contains("```mermaid") {
        let drawn = kf_core::rx!(r"(?ms)^```mermaid[ \t]*\n.*?^```[ \t]*\n?");
        partes[0] = strip(&drawn.replace_all(&partes[0], "")).to_string();
    }
    if let Some(a) = auditoria {
        let a = strip(a);
        partes.push(format!(
            "Auditoria: {}",
            if a.is_empty() { "sem achados" } else { a }
        ));
    }
    let prova = partes
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut tpl = TEMPLATE.replace("\r\n", "\n");
    for (k, v) in [
        ("feito", feito.as_str()),
        (
            "decisoes",
            if decisoes.is_empty() {
                "Sem decisões registadas."
            } else {
                &decisoes
            },
        ),
        ("por_fazer", &por_fazer),
        ("prova", &prova),
    ] {
        tpl = tpl.replace(&format!("{{{k}}}"), v);
    }
    tpl = if tpl.contains("{provas_visuais}") {
        tpl.replace("{provas_visuais}", &visuais)
    } else {
        format!("{}\n\n{visuais}", tpl.trim_end_matches(is_space))
    };
    let atrib = kf_core::rx!(r"(?im)^.*(co-authored-by|claude-session|generated with).*\n?");
    let t = atrib.replace_all(&tpl, "");
    Ok((
        format!("{}\n", t.trim_end_matches(is_space)),
        !feito.is_empty() && !prova.is_empty(),
    ))
}

fn py_list(v: &[String]) -> String {
    format!(
        "[{}]",
        v.iter()
            .map(|s| kf_sp::pytext::repr(s))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn ler(p: &str) -> Result<String, String> {
    std::fs::read(p)
        .map_err(|e| format!("{p}: {e}"))
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
        .map(|t| universal_newlines(&t))
}

fn value_opt(nome: &'static str) -> Opt {
    Opt {
        nome,
        valor: true,
        obrigatoria: false,
    }
}

fn flag_opt(nome: &'static str) -> Opt {
    Opt {
        nome,
        valor: false,
        obrigatoria: false,
    }
}

struct Draft {
    sp: String,
    verdict: Option<Value>,
    repo: String,
    base: Option<String>,
    candidates: Vec<String>,
    body: String,
    complete: bool,
}

/// `kf pr-corpo <SP.md> --veredicto <estado.json> ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        value_opt("veredicto"),
        value_opt("auditoria"),
        value_opt("repo"),
        value_opt("titulo"),
        value_opt("base"),
        value_opt("pacote"),
        value_opt("url-base"),
        flag_opt("criar"),
        flag_opt("dry-run"),
    ];
    let a = match parse(args, &opts, &["sp"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USO.to_string(), String::new(), 0),
        Err(e) => return (String::new(), format!("{USO}kf pr-corpo: error: {e}\n"), 2),
    };
    let draft = match draft_body(&a) {
        Ok(d) => d,
        Err(e) => return (String::new(), format!("ERRO: {e}\n"), 1),
    };
    let out = format!("{}\n", draft.body);
    let mut err = format!(
        "Base: {}\n",
        draft
            .base
            .clone()
            .unwrap_or_else(|| format!("ambígua {}", py_list(&draft.candidates)))
    );
    if a.flag("dry-run") || !a.flag("criar") {
        return (out, err, 0);
    }
    let (message, rc) = open_pr(&draft, a.get("titulo"));
    err.push_str(&message);
    (out, err, rc)
}

fn draft_body(a: &Parsed) -> Result<Draft, String> {
    let sp = ler(a.posicionais.first().map_or("", String::as_str))?;
    let verdict: Option<Value> = match a.get("veredicto") {
        None => None,
        Some(p) => Some(ler(p).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?),
    };
    let pent = a.get("auditoria").map(ler).transpose()?;
    let repo = a.get("repo").unwrap_or(".");
    let (base, candidates) = match a.get("base") {
        Some(b) => (Some(b.to_string()), vec![b.to_string()]),
        None => base_de(&git_ramos(repo)),
    };
    let docs = match &base {
        Some(b) => docs_check_resumo(repo, b),
        None => "Docs-check: pending".into(),
    };
    let (body, complete) = corpo(
        &sp,
        pent.as_deref(),
        a.get("pacote").unwrap_or(""),
        a.get("url-base").unwrap_or(""),
        &docs,
    )?;
    Ok(Draft {
        repo: repo.to_string(),
        sp,
        verdict,
        base,
        candidates,
        body,
        complete,
    })
}

fn refusal(draft: &Draft) -> Result<&str, (String, i32)> {
    let refuse = |msg: &str, rc: i32| Err((msg.to_string(), rc));
    if draft
        .verdict
        .as_ref()
        .is_some_and(|v| v.get("veredicto").and_then(Value::as_str) != Some("APROVADO"))
    {
        return refuse("PR recusado: veredicto não APROVADO\n", 2);
    }
    if !draft.complete {
        return refuse("PR recusado: corpo sem 'feito' ou sem 'prova'\n", 5);
    }
    let pol = campo(&draft.sp, "pr");
    if pol == "pergunta" {
        return refuse(
            "PR: política `pergunta`, pedir confirmação ao utilizador\n",
            3,
        );
    }
    if pol != "auto" {
        let pol = if pol.is_empty() { "em falta" } else { &pol };
        return Err((format!("PR não criado: política `{pol}`\n"), 4));
    }
    match &draft.base {
        Some(base) => Ok(base),
        None => Err((
            format!(
                "PR não criado: base ambígua ou desconhecida {}, pedir ao user ou usar --base\n",
                py_list(&draft.candidates)
            ),
            6,
        )),
    }
}

fn open_pr(draft: &Draft, title: Option<&str>) -> (String, i32) {
    let base = match refusal(draft) {
        Ok(base) => base,
        Err(refused) => return refused,
    };
    if let Some(h) = audit_kaizen(&draft.repo) {
        return (
            format!("PR recusado: privacy-audit com hits, corrigir antes de abrir\n{h}\n"),
            1,
        );
    }
    let titulo = title.map(str::to_string).unwrap_or_else(|| {
        Some(campo(&draft.sp, "slug"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PR".into())
    });
    match Command::new("gh")
        .args([
            "pr",
            "create",
            "--base",
            base,
            "--title",
            &titulo,
            "--body",
            &draft.body,
        ])
        .current_dir(&draft.repo)
        .status()
    {
        Ok(s) => (String::new(), s.code().unwrap_or(1)),
        Err(e) => (format!("ERRO: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = "---\nslug: demo\npr: auto\n---\n# SP\n\n## 3. Objective (single sentence)\n\nFazer a coisa.\n\n## Decisões\n\n- Usar X.\n\n## Progresso\n\n- feito Y.\n\n## Prova de done\n\n- teste 4/4.\n";

    #[test]
    fn seccao_por_prefixo_sem_caixa() {
        assert_eq!(strip(&seccao_bruta(SP, "decisões")), "- Usar X.");
        assert_eq!(seccao_bruta(SP, "Inexistente"), "");
        assert_eq!(
            strip(&seccao_bruta("## A\n### sub\nx\n## B\ny", "A")),
            "### sub\nx"
        );
    }

    #[test]
    fn base_unica_e_ambigua() {
        assert_eq!(
            base_de("  origin/HEAD -> origin/main\n  origin/main\n  origin/feat\n")
                .0
                .as_deref(),
            Some("main")
        );
        let (b, c) = base_de("  origin/main\n  origin/master\n  origin/dev\n");
        assert!(b.is_none());
        assert_eq!(c, ["main", "master", "dev"]);
    }

    #[test]
    fn corpo_completo_sem_atribuicao() {
        let (t, ok) = corpo(&format!("{SP}\nCo-Authored-By: bot\n"), None, "", "", "").unwrap();
        assert!(
            ok && !t.contains("Co-Authored") && !t.contains("Review"),
            "{t}"
        );
        assert!(t.contains("## O que ficou por fazer\nNada em aberto."));
    }

    #[test]
    fn corpo_inclui_docs_check_na_prova() {
        let (t, _) = corpo(SP, None, "", "", "Docs-check: 1 erros, 0 avisos").unwrap();
        assert!(t.contains("Docs-check: 1 erros, 0 avisos"), "{t}");
    }

    #[test]
    fn a_rejected_verdict_blocks_and_a_dry_run_needs_none() {
        let d = tempfile::tempdir().unwrap();
        let sp = d.path().join("sp.md");
        let verdict = d.path().join("verdict.json");
        std::fs::write(&sp, SP.replace("pr: auto", "pr: nunca")).unwrap();
        std::fs::write(&verdict, r#"{"veredicto":"REPROVADO"}"#).unwrap();
        let args = |v: &[&str]| {
            v.iter()
                .map(|x| x.to_string())
                .chain([sp.to_string_lossy().into_owned()])
                .collect::<Vec<_>>()
        };
        let v = verdict.to_str().unwrap();
        let (_, e, rc) = run(&args(&["--veredicto", v, "--base", "main", "--criar"]));
        assert_eq!(rc, 2, "{e}");
        let (_, e, rc) = run(&args(&["--base", "main", "--criar"]));
        assert_eq!(rc, 4, "{e}");
        let (_, _, rc) = run(&args(&["--base", "main", "--dry-run"]));
        assert_eq!(rc, 0);
    }

    #[test]
    fn gates_e_provas() {
        let sp = format!(
            "{}\n",
            SP.replace("slug: demo", "slug: demo\ngates:\n  - cmd: python -I x.py")
        ) + "Ver proofs/a.txt\n";
        let l = proofs_and_gates(&sp);
        assert_eq!(l, ["Provas: `proofs/a.txt`", "Gates: `python -I x.py`"]);
    }
}
