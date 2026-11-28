//! Texto do relatório final, do progresso da mãe e do gasto do `sp-fila` (porte de `sp_fila_relatorio.py`).
//!
//! Só devolve texto: commits, reflect e custos entram já lidos pelo Python, que também escreve o ficheiro.

use crate::pytext;
use serde_json::{json, Value};

const MAX_LINHAS: usize = 30;

fn lista(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn mostra(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => "None".into(),
        Some(o) => o.to_string(),
    }
}

fn custo(custos: &Value, slug: &str) -> f64 {
    let direto = custos.get(slug).and_then(Value::as_f64).unwrap_or(0.0);
    if direto != 0.0 {
        return direto;
    }
    custos.get(sem_data(slug)).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Remove o sufixo `-AAAA-MM-DD` (o claude-usage atribui o custo ao slug sem data).
fn sem_data(slug: &str) -> &str {
    let b = slug.as_bytes();
    if b.len() >= 11 {
        let t = &b[b.len() - 11..];
        let dig = |r: std::ops::Range<usize>| t[r].iter().all(u8::is_ascii_digit);
        if t[0] == b'-' && dig(1..5) && t[5] == b'-' && dig(6..8) && t[8] == b'-' && dig(9..11) {
            return &slug[..slug.len() - 11];
        }
    }
    slug
}

/// `[(slug, USD)]` das sessões da corrida (em curso, feitas e falhadas, sem repetidos) e o total.
pub fn gastos(estado: &Value, custos: &Value) -> (Vec<(String, f64)>, f64) {
    let mut slugs: Vec<String> = estado.get("sessoes").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    slugs.extend(lista(estado.get("feitos")));
    slugs.extend(lista(estado.get("falhados")));
    let mut vistos = std::collections::HashSet::new();
    slugs.retain(|s| vistos.insert(s.clone()));
    let linhas: Vec<(String, f64)> = slugs.into_iter().map(|s| (custo(custos, &s), s)).map(|(c, s)| (s, c)).collect();
    let total = linhas.iter().fold(0.0, |a, (_, c)| a + c);
    (linhas, total)
}

/// `[(slug, "de → para")]` das escaladas de modelo (o último registo de cada slug vence, na posição do primeiro).
pub fn escaladas(estado: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for e in estado.get("escaladas").and_then(Value::as_array).into_iter().flatten() {
        let Some(slug) = e.get("slug").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        let v = format!("{} → {}", mostra(e.get("de")), mostra(e.get("para")));
        match out.iter().position(|(s, _)| s == slug) {
            Some(p) => out[p].1 = v,
            None => out.push((slug.to_string(), v)),
        }
    }
    out
}

/// Texto de `render_gastos`.
pub fn render_gastos(estado: &Value, custos: &Value) -> String {
    let (linhas, total) = gastos(estado, custos);
    let esc = escaladas(estado);
    let mut corpo: Vec<String> = linhas
        .iter()
        .map(|(s, c)| {
            let nota = esc.iter().find(|(e, _)| e == s).map(|(_, x)| format!(" (2 painéis, escalado {x})")).unwrap_or_default();
            format!("  {s}: {c:.2}{nota}")
        })
        .collect();
    if corpo.is_empty() {
        corpo.push("  (nenhuma sessão)".into());
    }
    let mut out = vec!["Gasto por sessão (USD equivalente API, só medição):".to_string()];
    out.extend(corpo);
    out.push(format!("  total: {total:.2}"));
    out.join("\n")
}

/// Linhas `Reflect ...` com lacuna (as «sem patch» não contam), prefixadas pelo slug.
pub fn reflect_lacunas(slug: &str, txt: &str) -> Vec<String> {
    pytext::splitlines(txt)
        .into_iter()
        .filter(|l| l.starts_with("Reflect ") && !l.trim_end_matches(['.', ' ']).ends_with("sem patch"))
        .map(|l| format!("{slug}: {}", pytext::strip(l)))
        .collect()
}

fn modo(estado: &Value) -> String {
    match estado.get("modo") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => match estado.get("concorrencia") {
            Some(c) if c.as_f64().is_some_and(|f| f != 0.0) => format!("paralelo (--concorrencia {})", mostra(Some(c))),
            _ => "série".into(),
        },
    }
}

fn excluidos(v: &Value) -> Vec<(String, String)> {
    v.get("excluidos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get(0)?.as_str()?.to_string(), p.get(1)?.as_str()?.to_string())))
        .collect()
}

/// Corpo do relatório final: cabeçalho e secções em ≤ `MAX_LINHAS` linhas (listas longas cortam em «+N mais»).
pub fn relatorio(v: &Value) -> Result<String, String> {
    let estado = v.get("estado").ok_or("falta estado")?;
    let agora = v.get("agora").and_then(Value::as_str).ok_or("falta agora")?;
    let (dia, hm) = (agora.get(..10).ok_or("agora inválido")?, agora.get(11..16).ok_or("agora inválido")?);
    let motivo = v.get("motivo").and_then(Value::as_str).unwrap_or("");
    let custos = v.get("custos").cloned().unwrap_or(json!({}));
    let (feitos, falhados) = (lista(estado.get("feitos")), lista(estado.get("falhados")));
    let fila = lista(v.get("fila"));
    let excl = excluidos(v);
    let commits = lista(v.get("commits"));
    let sps = v.get("sps").and_then(Value::as_object);

    let mut passos: Vec<String> = falhados.iter().map(|s| format!("inspecionar o SP falhado `{s}` (continua em Doing) e correr `/michi` à mão")).collect();
    passos.extend(fila.iter().filter(|s| !falhados.contains(s)).map(|s| format!("por correr: `{s}`")));
    if !excl.is_empty() {
        passos.push("rever os saltados e, se fizer sentido, dar-lhes `modo: auto` e `gates:`".into());
    }
    let reflect: Vec<String> = sps
        .into_iter()
        .flatten()
        .flat_map(|(s, par)| reflect_lacunas(s, par.get(1).and_then(Value::as_str).unwrap_or("")))
        .collect();
    let falhas_sec: Vec<String> = falhados
        .iter()
        .map(|s| match sps.and_then(|m| m.get(s)) {
            Some(par) => format!("{s}: não chegou a Done (fase {})", mostra(par.get(0))),
            None => format!("{s}: não chegou a Done"),
        })
        .collect();
    let mut secoes: Vec<(&str, Vec<String>)> = vec![
        ("Feitos", feitos.clone()),
        ("Falhados", falhados.clone()),
        ("Saltados", excl.iter().map(|(s, w)| format!("{s}: {w}")).collect()),
        ("Gasto", gastos(estado, &custos).0.iter().map(|(s, c)| format!("{s}: {c:.2} USD")).collect()),
        ("Commits", commits.clone()),
        ("Reflect (lacunas)", reflect),
        ("Falhas", falhas_sec),
        ("Próximos passos", passos.clone()),
    ];
    let esc = escaladas(estado);
    if !esc.is_empty() {
        secoes.insert(2, ("Escaladas", esc.iter().map(|(s, x)| format!("{s}: {x}")).collect()));
    }
    let cabeca = vec![
        "---".to_string(),
        "type: report".into(),
        "tags: [sp-fila]".into(),
        format!("date: {dia}"),
        "---".into(),
        format!("# Fila de SPs ({dia} {hm})"),
        format!("Fim: {motivo}."),
        format!("Modo: {}.", modo(estado)),
    ];
    let mut corpo: Vec<String> = Vec::new();
    for cap in (1..=passos.len() + excl.len() + commits.len() + 99).rev() {
        corpo = Vec::new();
        for (nome, xs) in &secoes {
            corpo.push(format!("## {nome}"));
            let mut linhas: Vec<String> = xs.iter().take(cap).map(|x| format!("- {x}")).collect();
            if xs.len() > cap {
                linhas.push(format!("- … +{} mais", xs.len() - cap));
            }
            if linhas.is_empty() {
                linhas.push("- nenhum".into());
            }
            corpo.extend(linhas);
        }
        if cabeca.len() + corpo.len() <= MAX_LINHAS {
            break;
        }
    }
    let mut todo = cabeca;
    todo.extend(corpo);
    Ok(todo.join("\n") + "\n")
}

/// Bloco `## Progresso (sessão <data>)` a acrescentar à mãe: feitos, falhados, por correr.
pub fn progresso(v: &Value) -> Result<String, String> {
    let estado = v.get("estado").ok_or("falta estado")?;
    let agora = v.get("agora").and_then(Value::as_str).ok_or("falta agora")?;
    let (dia, hm) = (agora.get(..10).ok_or("agora inválido")?, agora.get(11..16).ok_or("agora inválido")?);
    let motivo = v.get("motivo").and_then(Value::as_str).unwrap_or("");
    let listar = |xs: Vec<String>| -> Vec<String> {
        if xs.is_empty() {
            vec!["- nenhum".into()]
        } else {
            xs.into_iter().map(|x| format!("- {x}")).collect()
        }
    };
    let falhados = lista(estado.get("falhados"));
    let por_correr: Vec<String> = lista(v.get("fila")).into_iter().filter(|s| !falhados.contains(s)).collect();
    let mut l = vec![
        String::new(),
        format!("## Progresso (sessão {dia} {hm})"),
        String::new(),
        format!("Paragem: {motivo}."),
        format!("Modo: {}.", modo(estado)),
        String::new(),
        "Feitos:".into(),
    ];
    l.extend(listar(lista(estado.get("feitos"))));
    l.extend(["".into(), "Falhados:".into()]);
    l.extend(listar(falhados));
    l.extend(["".into(), "Por correr:".into()]);
    l.extend(listar(por_correr));
    l.push(String::new());
    Ok(l.join("\n"))
}

/// `kf sp-fila relatorio`: `tipo` = `relatorio` (defeito), `progresso` ou `gastos`.
pub fn cmd(v: &Value) -> Result<Value, String> {
    let texto = match v.get("tipo").and_then(Value::as_str).unwrap_or("relatorio") {
        "relatorio" => relatorio(v)?,
        "progresso" => progresso(v)?,
        "gastos" => render_gastos(v.get("estado").ok_or("falta estado")?, &v.get("custos").cloned().unwrap_or(json!({}))),
        outro => return Err(format!("tipo desconhecido: {outro}")),
    };
    Ok(json!({"v": crate::fila::VERSAO, "texto": texto}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gastos_usa_slug_sem_data_e_nao_repete() {
        let e = json!({"sessoes": {"a-2026-10-01": {}}, "feitos": ["a-2026-10-01", "b"], "falhados": []});
        let (l, t) = gastos(&e, &json!({"a": 1.5, "b": 0.25}));
        assert_eq!(l, [("a-2026-10-01".to_string(), 1.5), ("b".to_string(), 0.25)]);
        assert!((t - 1.75).abs() < 1e-9);
    }

    #[test]
    fn render_gastos_vazio_e_com_escalada() {
        assert_eq!(render_gastos(&json!({}), &json!({})), "Gasto por sessão (USD equivalente API, só medição):\n  (nenhuma sessão)\n  total: 0.00");
        let e = json!({"feitos": ["x"], "escaladas": [{"slug": "x", "de": "sonnet", "para": "opus"}]});
        assert!(render_gastos(&e, &json!({"x": 2})).contains("  x: 2.00 (2 painéis, escalado sonnet → opus)"));
    }

    #[test]
    fn reflect_lacunas_ignora_sem_patch() {
        let t = "Reflect fase 1: ok, sem patch.\nReflect fase 2: falta prova\nnada";
        assert_eq!(reflect_lacunas("s", t), ["s: Reflect fase 2: falta prova"]);
    }

    #[test]
    fn progresso_lista_por_correr_sem_falhados() {
        let v = json!({"estado": {"feitos": ["a"], "falhados": ["b"]}, "fila": ["b", "c"], "motivo": "fim", "agora": "2026-11-28T10:05:00"});
        let t = progresso(&v).unwrap();
        assert!(t.starts_with("\n## Progresso (sessão 2026-11-28 10:05)\n\nParagem: fim.\nModo: série.\n"));
        assert!(t.ends_with("Por correr:\n- c\n"));
    }

    #[test]
    fn relatorio_corta_listas_longas_em_30_linhas() {
        let feitos: Vec<String> = (0..60).map(|i| format!("s{i}")).collect();
        let v = json!({"estado": {"feitos": feitos, "falhados": []}, "fila": [], "excluidos": [], "motivo": "fim", "agora": "2026-11-28T10:05:00", "commits": []});
        let t = relatorio(&v).unwrap();
        assert!(t.lines().count() <= MAX_LINHAS);
        assert!(t.contains("… +"));
        assert!(t.starts_with("---\ntype: report\n"));
    }
}
