//! `kf pr-corpo`: paridade com `core/scripts/pr_corpo.py` (corpo do PR a partir do SP, do review e da auditoria; `--criar` abre o PR com `gh`).
use kf_sp::frontmatter;
use kf_sp::pyargs::{parse, Opt, AJUDA};
use kf_sp::pytext::{is_space, strip, universal_newlines};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Template de `core/skills/pr-fase/PR_TEMPLATE.md` (o `.py` procura-o junto do script; aqui vai embutido).
const TEMPLATE: &str = include_str!("../../../core/skills/pr-fase/PR_TEMPLATE.md");

pub const USO: &str = "usage: kf pr-corpo [-h] [--review REVIEW] [--sem-review] [--auditoria AUDITORIA]\n                   [--repo REPO]\n                   [--titulo TITULO] [--base BASE] [--pacote PACOTE]\n                   [--url-base URL_BASE] [--criar] [--dry-run]\n                   sp\n";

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
    let rx = Regex::new(r"[\w./\\-]*proofs[/\\][\w./\-]+").unwrap();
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
    Command::new("git")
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
    if let Some(imgs) = d
        .get("imagens")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    {
        out.push("## Imagens".into());
        for im in imgs {
            let g = |k: &str| {
                im.get(k)
                    .map(pystr)
                    .ok_or_else(|| format!("KeyError: '{k}'"))
            };
            let (fich, leg, tipo) = (g("ficheiro")?, g("legenda")?, g("tipo")?);
            let alvo = if url_base.is_empty() {
                fich
            } else {
                format!("{}/{fich}?raw=true", url_base.trim_end_matches('/'))
            };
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
    review: &Value,
    auditoria: Option<&str>,
    pacote: &str,
    url_base: &str,
    docs: &str,
    sem_review: bool,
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
    if let Some(a) = auditoria {
        let a = strip(a);
        partes.push(format!(
            "Auditoria: {}",
            if a.is_empty() { "sem achados" } else { a }
        ));
    }
    if review.as_object().is_some_and(|o| !o.is_empty()) {
        let g = |k: &str| review.get(k).map_or("None".to_string(), pystr);
        partes.push(format!(
            "Review: {} ao fim de {} iteração(ões)",
            g("veredicto"),
            g("iteracao")
        ));
    }
    if sem_review {
        partes.push("Review real: não feito".to_string());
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
    let visuais = if pacote.is_empty() {
        String::new()
    } else {
        proofs_block(pacote, url_base)?
    };
    tpl = if tpl.contains("{provas_visuais}") {
        tpl.replace("{provas_visuais}", &visuais)
    } else {
        format!("{}\n\n{visuais}", tpl.trim_end_matches(is_space))
    };
    let atrib = Regex::new(r"(?im)^.*(co-authored-by|generated with).*\n?").unwrap();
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

/// `kf pr-corpo <SP.md> --review <estado.json> ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "review",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "sem-review",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "auditoria",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "repo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "titulo",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "base",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "pacote",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "url-base",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "criar",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "dry-run",
            valor: false,
            obrigatoria: false,
        },
    ];
    let a = match parse(args, &opts, &["sp"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USO.to_string(), String::new(), 0),
        Err(e) => return (String::new(), format!("{USO}kf pr-corpo: error: {e}\n"), 2),
    };
    let erro = |e: String| (String::new(), format!("ERRO: {e}\n"), 1);
    let sp = match ler(a.posicionais.first().map_or("", String::as_str)) {
        Ok(t) => t,
        Err(e) => return erro(e),
    };
    let sem_review = a.flag("sem-review");
    let review: Value = match a.get("review") {
        None if sem_review => serde_json::json!({}),
        None => return erro("review: --review ou --sem-review obrigatório".into()),
        Some(p) => match ler(p).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return erro(e),
        },
    };
    if !review.is_object() {
        return erro("review: esperado um objeto JSON".into());
    }
    let pent = match a.get("auditoria").map(ler).transpose() {
        Ok(p) => p,
        Err(e) => return erro(e),
    };
    let repo = a.get("repo").unwrap_or(".");
    let (base, cand) = match a.get("base") {
        Some(b) => (Some(b.to_string()), vec![b.to_string()]),
        None => base_de(&git_ramos(repo)),
    };
    let docs = match &base {
        Some(b) => docs_check_resumo(repo, b),
        None => "Docs-check: pending".into(),
    };
    let (texto, completo) = match corpo(
        &sp,
        &review,
        pent.as_deref(),
        a.get("pacote").unwrap_or(""),
        a.get("url-base").unwrap_or(""),
        &docs,
        sem_review,
    ) {
        Ok(x) => x,
        Err(e) => return erro(e),
    };
    let out = format!("{texto}\n");
    let mut err = format!(
        "Base: {}\n",
        base.clone()
            .unwrap_or_else(|| format!("ambígua {}", py_list(&cand)))
    );
    if a.flag("dry-run") || !a.flag("criar") {
        return (out, err, 0);
    }
    let mut sai = |msg: String, rc: i32| {
        err.push_str(&msg);
        (out.clone(), err.clone(), rc)
    };
    if (!sem_review || a.get("review").is_some())
        && review.get("veredicto").and_then(Value::as_str) != Some("APROVADO")
    {
        return sai("PR recusado: review não aprovado\n".into(), 2);
    }
    if !completo {
        return sai("PR recusado: corpo sem 'feito' ou sem 'prova'\n".into(), 5);
    }
    let pol = campo(&sp, "pr");
    if pol == "pergunta" {
        return sai(
            "PR: política `pergunta`, pedir confirmação ao utilizador\n".into(),
            3,
        );
    }
    if pol != "auto" {
        return sai(
            format!(
                "PR não criado: política `{}`\n",
                if pol.is_empty() { "em falta" } else { &pol }
            ),
            4,
        );
    }
    let Some(base) = base else {
        return sai(
            format!(
                "PR não criado: base ambígua ou desconhecida {}, pedir ao user ou usar --base\n",
                py_list(&cand)
            ),
            6,
        );
    };
    if let Some(h) = audit_kaizen(repo) {
        return sai(
            format!("PR recusado: privacy-audit com hits, corrigir antes de abrir\n{h}\n"),
            1,
        );
    }
    let titulo = a.get("titulo").map(str::to_string).unwrap_or_else(|| {
        Some(campo(&sp, "slug"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PR".into())
    });
    match Command::new("gh")
        .args([
            "pr", "create", "--base", &base, "--title", &titulo, "--body", &texto,
        ])
        .current_dir(repo)
        .status()
    {
        Ok(s) => sai(String::new(), s.code().unwrap_or(1)),
        Err(e) => sai(format!("ERRO: {e}\n"), 1),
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
        let r: Value = serde_json::json!({"veredicto": "APROVADO", "iteracao": 2});
        let (t, ok) = corpo(
            &format!("{SP}\nCo-Authored-By: bot\n"),
            &r,
            None,
            "",
            "",
            "",
            false,
        )
        .unwrap();
        assert!(
            ok && t.contains("Review: APROVADO ao fim de 2 iteração(ões)")
                && !t.contains("Co-Authored")
        );
        assert!(t.contains("## O que ficou por fazer\nNada em aberto."));
    }

    #[test]
    fn corpo_inclui_docs_check_na_prova() {
        let r: Value = serde_json::json!({});
        let (t, _) = corpo(SP, &r, None, "", "", "Docs-check: 1 erros, 0 avisos", false).unwrap();
        assert!(t.contains("Docs-check: 1 erros, 0 avisos"), "{t}");
    }

    #[test]
    fn corpo_sem_review_declara_na_prova() {
        let r: Value = serde_json::json!({});
        let (t, ok) = corpo(SP, &r, None, "", "", "", true).unwrap();
        assert!(ok && t.contains("Review real: não feito"), "{t}");
        let (t, _) = corpo(SP, &r, None, "", "", "", false).unwrap();
        assert!(!t.contains("Review real"));
    }

    #[test]
    fn run_sem_review_aceita_e_sem_flag_exige_review() {
        let d = std::env::temp_dir().join(format!("kf-pr-sr-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("sp.md");
        std::fs::write(&f, SP).unwrap();
        let p = f.to_str().unwrap().to_string();
        let args = |v: &[&str]| {
            v.iter()
                .map(|x| x.to_string())
                .chain([p.clone()])
                .collect::<Vec<_>>()
        };
        let (o, _, rc) = run(&args(&["--sem-review", "--base", "main", "--dry-run"]));
        assert!(rc == 0 && o.contains("Review real: não feito"), "{o}");
        let (_, e, rc) = run(&args(&["--base", "main", "--dry-run"]));
        assert!(rc == 1 && e.contains("--sem-review"), "{e}");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn no_review_flag_does_not_bypass_a_rejected_review() {
        let d = tempfile::tempdir().unwrap();
        let sp = d.path().join("sp.md");
        let review = d.path().join("review.json");
        std::fs::write(&sp, SP.replace("pr: auto", "pr: nunca")).unwrap();
        std::fs::write(&review, r#"{"veredicto":"REPROVADO","iteracao":1}"#).unwrap();
        let args = |v: &[&str]| {
            v.iter()
                .map(|x| x.to_string())
                .chain([sp.to_string_lossy().into_owned()])
                .collect::<Vec<_>>()
        };
        let r = review.to_str().unwrap();
        let (_, e, rc) = run(&args(&[
            "--sem-review",
            "--review",
            r,
            "--base",
            "main",
            "--criar",
        ]));
        assert_eq!(rc, 2, "{e}");
        let (_, e, rc) = run(&args(&["--sem-review", "--base", "main", "--criar"]));
        assert_eq!(rc, 4, "{e}");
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
