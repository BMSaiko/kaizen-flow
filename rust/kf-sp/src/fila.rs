//! Núcleo puro do `sp-fila` (porte de `core/scripts/sp_fila_plano.py` e `sp_fila_estado.migrar`).
//!
//! Contrato JSON v1 (`docs/sp-fila-contrato.md`): entra um objeto com `"v": 1`, sai um objeto com `"v": 1`.
//! O Rust só calcula: nunca lê o disco nem escreve ficheiros; `por_aprovar` e as datas vêm pré-calculados.

use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// Versão do contrato JSON da fronteira.
pub const VERSAO: i64 = 1;

/// Um SP tal como o `plan` o vê (já reduzido pelo lado Python).
#[derive(Debug, Clone)]
pub struct Item {
    pub slug: String,
    pub project: String,
    pub priority: String,
    pub created: Option<String>,
    pub status: String,
    pub kind: String,
    pub parent: String,
    pub depends_on: Vec<String>,
    pub arquivo: String,
    pub por_aprovar: bool,
    pub modo: String,
    pub tem_gates: bool,
    pub commit: String,
    pub push: String,
    pub pr: String,
}

fn texto(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

impl Item {
    /// Lê um item do JSON de entrada; `Err` descreve o campo em falta.
    pub fn de_json(v: &Value) -> Result<Item, String> {
        let slug = texto(v, "slug");
        if slug.is_empty() {
            return Err("item sem slug".into());
        }
        let fm = v.get("fm").cloned().unwrap_or(Value::Null);
        Ok(Item {
            project: texto(v, "project"),
            priority: texto(v, "priority"),
            created: v.get("created").and_then(Value::as_str).map(String::from),
            status: texto(v, "status"),
            kind: texto(v, "kind"),
            parent: texto(v, "parent"),
            depends_on: v
                .get("depends_on")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            arquivo: texto(v, "arquivo"),
            por_aprovar: v.get("por_aprovar").and_then(Value::as_bool).unwrap_or(false),
            modo: texto(&fm, "modo"),
            tem_gates: fm.get("gates").and_then(Value::as_bool).unwrap_or(false),
            commit: texto(&fm, "commit"),
            push: texto(&fm, "push"),
            pr: texto(&fm, "pr"),
            slug,
        })
    }
}

/// Motivo de exclusão por autorizações insuficientes, ou `""`.
pub fn autorizacao(it: &Item, user: &str) -> String {
    if it.push == "pergunta" || it.pr == "pergunta" {
        return format!("autorização insuficiente (push/pr «pergunta» precisa do {user})");
    }
    if it.push == "auto" && it.commit == "nunca" {
        return "autorização insuficiente (push auto com commit nunca)".into();
    }
    if it.pr == "auto" && it.push != "auto" {
        return "autorização insuficiente (pr auto sem push auto)".into();
    }
    String::new()
}

/// Motivo estático de exclusão (estado, tipo, modo, gates, aprovação, autorizações), ou `""`.
pub fn estatico(it: &Item, user: &str) -> String {
    if it.status == "Doing" {
        return "já em Doing".into();
    }
    if it.kind == "program" {
        return "programa (SP-mãe, só agrupador)".into();
    }
    if it.modo != "auto" {
        let m = if it.modo.is_empty() { "em falta" } else { &it.modo };
        return format!("modo {m} (só `modo: auto`)");
    }
    if !it.tem_gates {
        return "sem gates no frontmatter".into();
    }
    if it.por_aprovar {
        return format!("por aprovar (sp-resumo.py {0}, e com o «sim» do {user}: sp-aprovar.py {0})", it.slug);
    }
    autorizacao(it, user)
}

/// Slugs na árvore de `mae` (netos incluídos, sem a própria mãe), por ordem de nome.
pub fn descendentes(items: &[Item], mae: &str) -> Vec<String> {
    let mut arvore: HashSet<String> = HashSet::new();
    let mut novos: HashSet<String> = HashSet::from([mae.to_string()]);
    while !novos.is_empty() {
        novos = items
            .iter()
            .filter(|i| novos.contains(&i.parent) && !arvore.contains(&i.slug) && i.slug != mae)
            .map(|i| i.slug.clone())
            .collect();
        arvore.extend(novos.iter().cloned());
    }
    let mut v: Vec<String> = arvore.into_iter().collect();
    v.sort();
    v
}

/// Resultado de [`plan`]: fila ordenada (índices em `items`) e excluídos `(slug, motivo)` ordenados.
pub struct Plano {
    pub fila: Vec<usize>,
    pub excluidos: Vec<(String, String)>,
}

/// Fila ordenada e excluídos. `so`: só estes slugs são candidatos; `por_commitar`: slugs fora do HEAD.
pub fn plan(items: &[Item], maximo: Option<usize>, so: Option<&HashSet<String>>, por_commitar: &HashSet<String>, user: &str) -> Plano {
    let done: HashSet<&str> = items.iter().filter(|i| i.status == "Done").map(|i| i.slug.as_str()).collect();
    let mut excluidos: Vec<(String, String)> = Vec::new();
    // candidatos por ordem de inserção; slug repetido substitui o valor e mantém a posição (dict do Python)
    let mut cand: Vec<usize> = Vec::new();
    for (idx, it) in items.iter().enumerate() {
        if it.status == "Done" || so.is_some_and(|s| !s.contains(&it.slug)) {
            continue;
        }
        let mut why = estatico(it, user);
        if why.is_empty() && por_commitar.contains(&it.slug) {
            why = format!(
                "por commitar (SP fora do HEAD; a worktree nasceria sem ele): git add {} && git commit, em master, e repetir",
                it.arquivo
            );
        }
        if !why.is_empty() {
            excluidos.push((it.slug.clone(), why));
        } else if let Some(pos) = cand.iter().position(|&c| items[c].slug == it.slug) {
            cand[pos] = idx;
        } else {
            cand.push(idx);
        }
    }

    let mut fila: Vec<usize> = Vec::new();
    let mut feitos: HashSet<String> = done.iter().map(|s| s.to_string()).collect();
    loop {
        let melhor = cand
            .iter()
            .copied()
            .filter(|&c| !feitos.contains(&items[c].slug) && items[c].depends_on.iter().all(|d| feitos.contains(d)))
            .min_by(|&a, &b| {
                let (x, y) = (&items[a], &items[b]);
                let kx = (&x.priority, x.created.is_none(), x.created.as_deref().unwrap_or(""), &x.slug);
                let ky = (&y.priority, y.created.is_none(), y.created.as_deref().unwrap_or(""), &y.slug);
                kx.cmp(&ky)
            });
        let Some(c) = melhor else { break };
        fila.push(c);
        feitos.insert(items[c].slug.clone());
    }

    let resto: Vec<usize> = cand.iter().copied().filter(|&c| !feitos.contains(&items[c].slug)).collect();
    excluidos.extend(motivos_resto(items, &resto, &feitos));
    if let Some(m) = maximo.filter(|&m| m > 0) {
        fila.truncate(m);
    }
    excluidos.sort();
    Plano { fila, excluidos }
}

/// `(slug, motivo)` dos candidatos que não entraram na fila: dependência em falta (direta ou herdada) ou ciclo.
fn motivos_resto(items: &[Item], resto: &[usize], feitos: &HashSet<String>) -> Vec<(String, String)> {
    let nomes: HashSet<&str> = resto.iter().map(|&c| items[c].slug.as_str()).collect();
    let mut bloqueados: HashMap<String, Vec<String>> = HashMap::new();
    for &c in resto {
        let ds: Vec<String> = items[c].depends_on.iter().filter(|d| !feitos.contains(*d) && !nomes.contains(d.as_str())).cloned().collect();
        if !ds.is_empty() {
            bloqueados.insert(items[c].slug.clone(), ds);
        }
    }
    let mut mudou = true;
    while mudou {
        mudou = false;
        for &c in resto {
            let s = &items[c].slug;
            if !bloqueados.contains_key(s) {
                let ds: Vec<String> = items[c].depends_on.iter().filter(|d| bloqueados.contains_key(*d)).cloned().collect();
                if !ds.is_empty() {
                    bloqueados.insert(s.clone(), ds);
                    mudou = true;
                }
            }
        }
    }
    let mut ordem: Vec<&String> = resto.iter().map(|&c| &items[c].slug).collect();
    ordem.sort();
    ordem
        .into_iter()
        .map(|s| match bloqueados.get(s) {
            Some(ds) => (s.clone(), format!("dependência em falta ({})", ds.join(", "))),
            None => (s.clone(), "ciclo de dependências".to_string()),
        })
        .collect()
}

/// Texto de `render_plan`: ordem de execução e excluídos.
pub fn render_plan(items: &[Item], fila: &[usize], excluidos: &[(String, String)]) -> String {
    let mut l = vec!["Ordem de execução:".to_string()];
    if fila.is_empty() {
        l.push("  (vazia)".into());
    }
    for (i, &c) in fila.iter().enumerate() {
        let it = &items[c];
        l.push(format!("  {}. {} ({}, {}, {})", i + 1, it.slug, it.project, it.priority, it.created.as_deref().unwrap_or("?")));
    }
    l.push("Excluídos:".into());
    if excluidos.is_empty() {
        l.push("  (nenhum)".into());
    }
    for (s, w) in excluidos {
        l.push(format!("  - {s}: {w}"));
    }
    l.join("\n")
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

fn mostra(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        outro => outro.to_string(),
    }
}

fn comprimento(v: Option<&Value>) -> usize {
    match v {
        Some(Value::Array(a)) => a.len(),
        Some(Value::Object(o)) => o.len(),
        _ => 0,
    }
}

/// Motivo para parar por falhas seguidas, ou `None`.
pub fn falhas(estado: &Value) -> Option<String> {
    let teto = estado.get("max_falhas");
    if !truthy(teto) {
        return None;
    }
    let seguidas = estado.get("seguidas").cloned().unwrap_or(json!(0));
    if seguidas.as_f64()? >= teto?.as_f64()? {
        return Some(format!("{} falhas seguidas (máximo {})", mostra(&seguidas), mostra(teto?)));
    }
    None
}

/// Motivo para parar no modo paralelo: falhas, `max` (só se explícito) e hora limite. `hora`/`minuto` = relógio injetado.
pub fn limite_paralelo(estado: &Value, hora: i64, minuto: i64) -> Result<Option<String>, String> {
    if let Some(m) = falhas(estado) {
        return Ok(Some(m));
    }
    if let Some(max) = estado.get("max").filter(|v| !v.is_null()) {
        let total = comprimento(estado.get("feitos")) + comprimento(estado.get("falhados")) + comprimento(estado.get("sessoes"));
        let max_f = max.as_f64().ok_or("max não numérico")?;
        if total as f64 >= max_f {
            return Ok(Some(format!("atingido o máximo de {} SPs", mostra(max))));
        }
    }
    if truthy(estado.get("ate")) {
        let ate = estado["ate"].as_str().ok_or("ate não é texto")?;
        let (h, m) = ate.split_once(':').ok_or("ate sem «:»")?;
        let (h, m): (i64, i64) = (h.trim().parse().map_err(|_| "ate inválido")?, m.trim().parse().map_err(|_| "ate inválido")?);
        if (hora, minuto) >= (h, m) {
            return Ok(Some(format!("atingida a hora limite {ate}")));
        }
    }
    Ok(None)
}

/// Formato antigo (`lancado`: um slug) → `sessoes`: `{slug: {...}}`; mantém a ordem das chaves.
pub fn migrar(estado: &mut Map<String, Value>) {
    let antigo = estado.shift_remove("lancado");
    estado.entry("sessoes").or_insert_with(|| json!({}));
    estado.entry("feitos").or_insert_with(|| json!([]));
    estado.entry("falhados").or_insert_with(|| json!([]));
    if let Some(Value::String(s)) = antigo.filter(|v| truthy(Some(v))) {
        if let Some(Value::Object(m)) = estado.get_mut("sessoes") {
            m.entry(s).or_insert_with(|| json!({}));
        }
    }
}

fn entrada(args: &[String], stdin: &[u8]) -> Result<Value, String> {
    if args.len() > 1 {
        return Err(format!("argumentos a mais: {}", args[1..].join(" ")));
    }
    let v: Value = serde_json::from_slice(stdin).map_err(|e| format!("JSON inválido: {e}"))?;
    if v.get("v").and_then(Value::as_i64) != Some(VERSAO) {
        return Err(format!("versão do contrato não suportada (esperado v={VERSAO})"));
    }
    Ok(v)
}

fn lista_texto(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn cmd_plano(v: &Value) -> Result<Value, String> {
    let items: Vec<Item> = v
        .get("items")
        .and_then(Value::as_array)
        .ok_or("falta items")?
        .iter()
        .map(Item::de_json)
        .collect::<Result<_, _>>()?;
    let maximo = v.get("maximo").and_then(Value::as_u64).map(|m| m as usize);
    let so: Option<HashSet<String>> = v.get("so").filter(|x| !x.is_null()).map(|x| lista_texto(Some(x)).into_iter().collect());
    let por_commitar: HashSet<String> = lista_texto(v.get("por_commitar")).into_iter().collect();
    let user = v.get("user").and_then(Value::as_str).unwrap_or("");
    let p = plan(&items, maximo, so.as_ref(), &por_commitar, user);
    Ok(json!({
        "v": VERSAO,
        "fila": p.fila.iter().map(|&c| items[c].slug.clone()).collect::<Vec<_>>(),
        "excluidos": p.excluidos.iter().map(|(s, w)| json!([s, w])).collect::<Vec<_>>(),
        "texto": render_plan(&items, &p.fila, &p.excluidos),
    }))
}

fn cmd_limite(v: &Value) -> Result<Value, String> {
    let estado = v.get("estado").ok_or("falta estado")?;
    let motivo = if v.get("modo").and_then(Value::as_str) == Some("falhas") {
        falhas(estado)
    } else {
        let agora = v.get("agora").and_then(Value::as_str).ok_or("falta agora")?;
        let hm = agora.get(11..16).ok_or("agora sem hora")?;
        let (h, m) = hm.split_once(':').ok_or("agora sem hora")?;
        limite_paralelo(estado, h.parse().map_err(|_| "agora inválido")?, m.parse().map_err(|_| "agora inválido")?)?
    };
    Ok(json!({"v": VERSAO, "motivo": motivo}))
}

fn cmd_estado_migrar(v: &Value) -> Result<Value, String> {
    let mut estado = v.get("estado").and_then(Value::as_object).cloned().ok_or("falta estado")?;
    migrar(&mut estado);
    Ok(json!({"v": VERSAO, "estado": Value::Object(estado)}))
}

/// `kf sp-fila <plano|limite|estado-migrar|relatorio>`: JSON v1 em stdin, JSON em stdout. `(stdout, stderr, rc)`.
pub fn run(args: &[String], stdin: &[u8]) -> (String, String, i32) {
    let Some(sub) = args.first() else {
        return (String::new(), "uso: kf sp-fila <plano|limite|estado-migrar|relatorio> (JSON v1 em stdin)\n".into(), 2);
    };
    let r = entrada(args, stdin).and_then(|v| match sub.as_str() {
        "plano" => cmd_plano(&v),
        "limite" => cmd_limite(&v),
        "estado-migrar" => cmd_estado_migrar(&v),
        "relatorio" => crate::fila_relatorio::cmd(&v),
        outro => Err(format!("subcomando desconhecido: {outro}")),
    });
    match r {
        Ok(out) => (format!("{out}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("kf sp-fila: {e}\n"), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(slug: &str, pri: &str, created: Option<&str>, deps: &[&str]) -> Item {
        Item {
            slug: slug.into(),
            project: "p".into(),
            priority: pri.into(),
            created: created.map(String::from),
            status: "TODO".into(),
            kind: String::new(),
            parent: String::new(),
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
            arquivo: format!("{slug}.md"),
            por_aprovar: false,
            modo: "auto".into(),
            tem_gates: true,
            commit: String::new(),
            push: String::new(),
            pr: String::new(),
        }
    }

    fn slugs(items: &[Item], p: &Plano) -> Vec<String> {
        p.fila.iter().map(|&c| items[c].slug.clone()).collect()
    }

    fn vazio() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn ordena_por_prioridade_data_e_slug() {
        let v = vec![it("b", "P2", Some("2026-10-02"), &[]), it("a", "P2", Some("2026-10-02"), &[]), it("c", "P1", Some("2026-11-01"), &[]), it("d", "P2", None, &[])];
        let p = plan(&v, None, None, &vazio(), "BMS");
        assert_eq!(slugs(&v, &p), ["c", "a", "b", "d"]);
    }

    #[test]
    fn maximo_corta_a_fila() {
        let v = vec![it("a", "P1", None, &[]), it("b", "P2", None, &[])];
        assert_eq!(slugs(&v, &plan(&v, Some(1), None, &vazio(), "BMS")), ["a"]);
        assert_eq!(slugs(&v, &plan(&v, Some(0), None, &vazio(), "BMS")), ["a", "b"]);
    }

    #[test]
    fn so_restringe_os_candidatos() {
        let v = vec![it("a", "P1", None, &[]), it("b", "P2", None, &[])];
        let so = HashSet::from(["b".to_string()]);
        let p = plan(&v, None, Some(&so), &vazio(), "BMS");
        assert_eq!(slugs(&v, &p), ["b"]);
        assert!(p.excluidos.is_empty());
    }

    #[test]
    fn dependencia_cumprida_por_done_e_ordem_topologica() {
        let mut d = it("d", "P3", None, &[]);
        d.status = "Done".into();
        let v = vec![it("a", "P3", None, &["b"]), it("b", "P1", None, &["d"]), d];
        assert_eq!(slugs(&v, &plan(&v, None, None, &vazio(), "BMS")), ["b", "a"]);
    }

    #[test]
    fn dependencia_em_falta_ciclo_e_herdada() {
        let v = vec![it("a", "P2", None, &["x"]), it("b", "P2", None, &["a"]), it("c", "P2", None, &["d"]), it("d", "P2", None, &["c"])];
        let p = plan(&v, None, None, &vazio(), "BMS");
        assert!(p.fila.is_empty());
        assert_eq!(
            p.excluidos,
            [
                ("a".to_string(), "dependência em falta (x)".to_string()),
                ("b".to_string(), "dependência em falta (a)".to_string()),
                ("c".to_string(), "ciclo de dependências".to_string()),
                ("d".to_string(), "ciclo de dependências".to_string()),
            ]
        );
    }

    #[test]
    fn por_commitar_exclui_com_motivo() {
        let v = vec![it("a", "P2", None, &[])];
        let p = plan(&v, None, None, &HashSet::from(["a".to_string()]), "BMS");
        assert!(p.fila.is_empty());
        assert!(p.excluidos[0].1.starts_with("por commitar (SP fora do HEAD"));
        assert!(p.excluidos[0].1.contains("git add a.md && git commit"));
    }

    #[test]
    fn estatico_cobre_cada_motivo() {
        let mut x = it("a", "P2", None, &[]);
        x.status = "Doing".into();
        assert_eq!(estatico(&x, "BMS"), "já em Doing");
        x.status = "TODO".into();
        x.kind = "program".into();
        assert_eq!(estatico(&x, "BMS"), "programa (SP-mãe, só agrupador)");
        x.kind.clear();
        x.modo = "manual".into();
        assert_eq!(estatico(&x, "BMS"), "modo manual (só `modo: auto`)");
        x.modo.clear();
        assert_eq!(estatico(&x, "BMS"), "modo em falta (só `modo: auto`)");
        x.modo = "auto".into();
        x.tem_gates = false;
        assert_eq!(estatico(&x, "BMS"), "sem gates no frontmatter");
        x.tem_gates = true;
        x.por_aprovar = true;
        assert_eq!(estatico(&x, "BMS"), "por aprovar (sp-resumo.py a, e com o «sim» do BMS: sp-aprovar.py a)");
    }

    #[test]
    fn autorizacao_cobre_cada_motivo() {
        let mut x = it("a", "P2", None, &[]);
        x.push = "pergunta".into();
        assert_eq!(autorizacao(&x, "BMS"), "autorização insuficiente (push/pr «pergunta» precisa do BMS)");
        x.push = "auto".into();
        x.commit = "nunca".into();
        assert_eq!(autorizacao(&x, "BMS"), "autorização insuficiente (push auto com commit nunca)");
        x.push = "nunca".into();
        x.commit.clear();
        x.pr = "auto".into();
        assert_eq!(autorizacao(&x, "BMS"), "autorização insuficiente (pr auto sem push auto)");
        x.pr.clear();
        assert_eq!(autorizacao(&x, "BMS"), "");
    }

    #[test]
    fn descendentes_inclui_netos_sem_a_mae() {
        let mut f1 = it("f1", "P2", None, &[]);
        f1.parent = "mae".into();
        let mut n1 = it("n1", "P2", None, &[]);
        n1.parent = "f1".into();
        let v = vec![it("mae", "P2", None, &[]), f1, n1, it("fora", "P2", None, &[])];
        assert_eq!(descendentes(&v, "mae"), ["f1", "n1"]);
    }

    #[test]
    fn falhas_so_com_teto() {
        assert_eq!(falhas(&json!({"seguidas": 3})), None);
        assert_eq!(falhas(&json!({"max_falhas": 2, "seguidas": 1})), None);
        assert_eq!(falhas(&json!({"max_falhas": 2, "seguidas": 2})).as_deref(), Some("2 falhas seguidas (máximo 2)"));
    }

    #[test]
    fn limite_paralelo_max_e_hora() {
        let e = json!({"max": 2, "feitos": ["a"], "falhados": [], "sessoes": {"b": {}}});
        assert_eq!(limite_paralelo(&e, 9, 0).unwrap().as_deref(), Some("atingido o máximo de 2 SPs"));
        let e = json!({"max": null, "feitos": [], "falhados": [], "ate": "10:30"});
        assert_eq!(limite_paralelo(&e, 10, 29).unwrap(), None);
        assert_eq!(limite_paralelo(&e, 10, 30).unwrap().as_deref(), Some("atingida a hora limite 10:30"));
    }

    #[test]
    fn render_plan_vazio_e_com_itens() {
        assert_eq!(render_plan(&[], &[], &[]), "Ordem de execução:\n  (vazia)\nExcluídos:\n  (nenhum)");
        let v = vec![it("a", "P1", Some("2026-10-01"), &[]), it("b", "P2", None, &[])];
        let t = render_plan(&v, &[0, 1], &[("z".into(), "porque".into())]);
        assert_eq!(t, "Ordem de execução:\n  1. a (p, P1, 2026-10-01)\n  2. b (p, P2, ?)\nExcluídos:\n  - z: porque");
    }

    #[test]
    fn migrar_converte_lancado_e_mantem_ordem() {
        let mut m = serde_json::from_str::<Map<String, Value>>(r#"{"max":3,"lancado":"x","inicio":"t"}"#).unwrap();
        migrar(&mut m);
        let chaves: Vec<&String> = m.keys().collect();
        assert_eq!(chaves, ["max", "inicio", "sessoes", "feitos", "falhados"]);
        assert_eq!(m["sessoes"], json!({"x": {}}));
        let mut m2 = serde_json::from_str::<Map<String, Value>>(r#"{"sessoes":{"a":{"p":1}},"lancado":"a"}"#).unwrap();
        migrar(&mut m2);
        assert_eq!(m2["sessoes"], json!({"a": {"p": 1}}));
    }

    #[test]
    fn run_rejeita_versao_e_json_invalidos() {
        let (_, e, rc) = run(&["plano".into()], b"{\"v\":2}");
        assert_eq!(rc, 2);
        assert!(e.contains("versão"));
        let (_, e, rc) = run(&["plano".into()], b"nao json");
        assert_eq!((rc, e.contains("JSON inválido")), (2, true));
        let (_, _, rc) = run(&[], b"");
        assert_eq!(rc, 2);
    }
}
