//! Porte de `ds_core.py`: tokens DTCG, contraste WCAG 2.2, geração e exportação.

use crate::pyfmt::{dumps, fmt_g, pystr, repr};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::LazyLock;

static HEX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$").unwrap());
static HEXA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$").unwrap());
static ALIAS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\{([^{}]+)\}$").unwrap());
static DIM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?[0-9]+(?:\.[0-9]+)?(px|rem)$").unwrap());
static DUR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]+(?:\.[0-9]+)?(ms|s)$").unwrap());
static FAM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w-]+$").unwrap());
const TIPOS: [&str; 8] = [
    "color",
    "dimension",
    "fontFamily",
    "fontWeight",
    "duration",
    "cubicBezier",
    "number",
    "shadow",
];
const TEMAS: [&str; 2] = ["light", "dark"];

type Folha<'a> = (Vec<String>, Option<&'a Value>, &'a Value);

/// Cada token folha: (caminho, tipo herdado, dict do token), pela ordem do ficheiro.
pub(crate) fn folhas<'a>(
    no: &'a Value,
    caminho: &[String],
    tipo: Option<&'a Value>,
    out: &mut Vec<Folha<'a>>,
) {
    let Some(m) = no.as_object() else { return };
    let tipo = match m.get("$type") {
        Some(Value::Null) => None,
        Some(t) => Some(t),
        None => tipo,
    };
    if m.contains_key("$value") {
        out.push((caminho.to_vec(), tipo, no));
        return;
    }
    for (k, filho) in m {
        if !k.starts_with('$') {
            let mut c = caminho.to_vec();
            c.push(k.clone());
            folhas(filho, &c, tipo, out);
        }
    }
}

pub(crate) fn obter<'a>(raiz: &'a Value, caminho: &str) -> Option<&'a Value> {
    let mut no = raiz;
    for parte in caminho.split('.') {
        no = no.as_object()?.get(parte)?;
    }
    no.as_object()
        .filter(|m| m.contains_key("$value"))
        .map(|_| no)
}

pub(crate) fn obter_grupo<'a>(raiz: &'a Value, caminho: &str) -> Option<&'a Value> {
    let mut no = raiz;
    for parte in caminho.split('.') {
        no = no.as_object()?.get(parte)?;
    }
    Some(no)
}

/// Resolve `{alias}` (também em listas e objetos); `Err` em alias partido ou ciclo.
pub fn resolver(valor: &Value, raiz: &Value, vistos: &[String]) -> Result<Value, String> {
    match valor {
        Value::String(s) => {
            let Some(c) = ALIAS_RE.captures(s) else {
                return Ok(valor.clone());
            };
            let r = c[1].to_string();
            if vistos.contains(&r) {
                let mut cad = vistos.to_vec();
                cad.push(r);
                return Err(format!("ciclo de alias: {}", cad.join(" -> ")));
            }
            let Some(alvo) = obter(raiz, &r) else {
                return Err(format!("alias partido: {{{r}}}"));
            };
            let mut v2 = vistos.to_vec();
            v2.push(r);
            resolver(&alvo["$value"], raiz, &v2)
        }
        Value::Array(a) => a
            .iter()
            .map(|v| resolver(v, raiz, vistos))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(m) => {
            let mut o = Map::new();
            for (k, v) in m {
                o.insert(k.clone(), resolver(v, raiz, vistos)?);
            }
            Ok(Value::Object(o))
        }
        o => Ok(o.clone()),
    }
}

/// Dimensão ('4px', '0.5rem' ou {value, unit}) em px (rem = 16px); `None` se inválida.
pub(crate) fn px(valor: &Value) -> Option<f64> {
    let s = match valor {
        Value::Object(m) => {
            let g = |k: &str| m.get(k).map_or_else(|| "None".to_string(), pystr);
            format!("{}{}", g("value"), g("unit"))
        }
        Value::String(s) => s.clone(),
        _ => return None,
    };
    let c = DIM_RE.captures(&s)?;
    let un = c.get(1)?.as_str();
    let n: f64 = s[..s.len() - un.len()].parse().ok()?;
    Some(if un == "rem" { n * 16.0 } else { n })
}

// --- contraste ---------------------------------------------------------------

fn rgb(h: &str) -> [u8; 3] {
    let h = h.trim_start_matches('#');
    let h: String = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect()
    } else {
        h.to_string()
    };
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    [p(0), p(2), p(4)]
}

fn luminancia(h: &str) -> f64 {
    let canal = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb(h);
    0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b)
}

pub(crate) fn contraste(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

// --- validação ---------------------------------------------------------------

fn e_num(v: &Value) -> Option<f64> {
    if v.is_number() {
        v.as_f64()
    } else {
        None
    }
}

fn valida_valor(tipo: &str, v: &Value) -> Option<String> {
    let str_ok = |re: &Regex| v.as_str().is_some_and(|s| re.is_match(s));
    match tipo {
        "color" => (!str_ok(&HEX_RE)).then(|| format!("cor inválida: {}", repr(v))),
        "dimension" => px(v)
            .is_none()
            .then(|| format!("dimensão inválida: {}", repr(v))),
        "duration" => (!str_ok(&DUR_RE)).then(|| format!("duração inválida: {}", repr(v))),
        "fontFamily" => {
            let ok = v.is_string()
                || v.as_array()
                    .is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string));
            (!ok).then(|| format!("fontFamily inválida: {}", repr(v)))
        }
        "fontWeight" => (!e_num(v).is_some_and(|n| (1.0..=1000.0).contains(&n)))
            .then(|| format!("fontWeight inválido: {}", repr(v))),
        "number" => e_num(v)
            .is_none()
            .then(|| format!("número inválido: {}", repr(v))),
        "cubicBezier" => {
            let ok = v.as_array().is_some_and(|a| {
                a.len() == 4
                    && a.iter().all(|x| e_num(x).is_some())
                    && [0, 2]
                        .iter()
                        .all(|&i| e_num(&a[i]).is_some_and(|n| (0.0..=1.0).contains(&n)))
            });
            (!ok).then(|| format!("cubicBezier inválida: {}", repr(v)))
        }
        "shadow" => {
            let lista: Vec<&Value> = match v {
                Value::Array(a) => a.iter().collect(),
                o => vec![o],
            };
            for s in lista {
                let Some(m) = s.as_object() else {
                    return Some("sombra precisa de color, offsetX, offsetY, blur e spread".into());
                };
                if !["color", "offsetX", "offsetY", "blur", "spread"]
                    .iter()
                    .all(|k| m.contains_key(*k))
                {
                    return Some("sombra precisa de color, offsetX, offsetY, blur e spread".into());
                }
                let cor_ok = m["color"].as_str().is_some_and(|c| HEXA_RE.is_match(c));
                if !cor_ok
                    || ["offsetX", "offsetY", "blur", "spread"]
                        .iter()
                        .any(|k| px(&m[*k]).is_none())
                {
                    return Some(format!("sombra inválida: {}", repr(s)));
                }
            }
            None
        }
        _ => Some(format!(
            "tipo desconhecido: {}",
            repr(&Value::String(tipo.into()))
        )),
    }
}

pub fn validar(raiz: &Value) -> Vec<String> {
    if !raiz.is_object() {
        return vec!["[schema] (raiz): o JSON tem de ser um objeto".into()];
    }
    let mut falhas = Vec::new();
    let mut fs = Vec::new();
    folhas(raiz, &[], None, &mut fs);
    for (caminho, tipo, tok) in &fs {
        let nome = caminho.join(".");
        let Some(tipo) = tipo else {
            falhas.push(format!("[schema] {nome}: sem $type (nem herdado)"));
            continue;
        };
        let Some(t) = tipo.as_str().filter(|t| TIPOS.contains(t)) else {
            falhas.push(format!("[schema] {nome}: tipo desconhecido {}", repr(tipo)));
            continue;
        };
        match resolver(&tok["$value"], raiz, &[]) {
            Err(e) => falhas.push(format!("[alias] {nome}: {e}")),
            Ok(v) => {
                if let Some(e) = valida_valor(t, &v) {
                    falhas.push(format!("[schema] {nome}: {e}"));
                }
            }
        }
    }
    if fs.is_empty() {
        falhas.push("[schema] (raiz): sem tokens".into());
    }
    falhas.extend(valida_contraste(raiz));
    falhas.extend(valida_escalas(raiz));
    falhas
}

fn valida_contraste(raiz: &Value) -> Vec<String> {
    let ext = raiz
        .get("$extensions")
        .and_then(Value::as_object)
        .and_then(|e| e.get("kaizen"));
    let pares = ext
        .and_then(Value::as_object)
        .and_then(|k| k.get("contrast"))
        .and_then(Value::as_array);
    let Some(pares) = pares.filter(|p| !p.is_empty()) else {
        return vec!["[contraste] $extensions.kaizen.contrast: sem pares declarados".into()];
    };
    let mut falhas = Vec::new();
    for (i, par) in pares.iter().enumerate() {
        let rot = format!("$extensions.kaizen.contrast[{i}]");
        let fg = par.get("fg").and_then(Value::as_str);
        let bg = par.get("bg").and_then(Value::as_str);
        let (Some(fg), Some(bg)) = (fg, bg) else {
            falhas.push(format!("[contraste] {rot}: par precisa de fg e bg"));
            continue;
        };
        let kind = par
            .get("kind")
            .cloned()
            .unwrap_or_else(|| Value::String("text".into()));
        let (minimo, rotulo) = match kind.as_str() {
            Some("text") => (4.5, "4.5"),
            Some("ui") => (3.0, "3.0"),
            _ => {
                falhas.push(format!("[contraste] {rot}: kind {} (text|ui)", repr(&kind)));
                continue;
            }
        };
        let mut cores = Vec::new();
        let mut partido = false;
        for lado in [fg, bg] {
            let Some(tok) = obter(raiz, lado) else {
                falhas.push(format!("[contraste] {rot}: token inexistente {lado}"));
                partido = true;
                break;
            };
            match resolver(&tok["$value"], raiz, &[]) {
                Err(e) => {
                    falhas.push(format!("[contraste] {rot}: {e}"));
                    partido = true;
                    break;
                }
                Ok(c) => match c.as_str().filter(|s| HEX_RE.is_match(s)) {
                    Some(s) => cores.push(s.to_string()),
                    None => {
                        falhas.push(format!("[contraste] {rot}: {lado} não é uma cor"));
                        partido = true;
                        break;
                    }
                },
            }
        }
        if !partido {
            let r = contraste(&cores[0], &cores[1]);
            if r < minimo {
                falhas.push(format!(
                    "[contraste] {fg} sobre {bg}: {r:.2}:1 < {rotulo}:1 ({})",
                    kind.as_str().unwrap_or("")
                ));
            }
        }
    }
    falhas
}

fn valores(raiz: &Value, prefixo: &str) -> Vec<(String, Value)> {
    let Some(base) = obter_grupo(raiz, prefixo) else {
        return Vec::new();
    };
    let pre: Vec<String> = prefixo.split('.').map(String::from).collect();
    let mut fs = Vec::new();
    folhas(base, &pre, None, &mut fs);
    fs.into_iter()
        .filter_map(|(c, _, tok)| {
            resolver(&tok["$value"], raiz, &[])
                .ok()
                .map(|v| (c.join("."), v))
        })
        .collect()
}

fn valida_escalas(raiz: &Value) -> Vec<String> {
    let mut falhas = Vec::new();
    for (n, v) in valores(raiz, "space") {
        if let Some(p) = px(&v) {
            if p % 4.0 != 0.0 {
                falhas.push(format!("[escala] {n}: {}px não é múltiplo de 4", fmt_g(p)));
            }
        }
    }
    for pref in ["space", "font.size", "breakpoint"] {
        let vals: Vec<(String, f64)> = valores(raiz, pref)
            .into_iter()
            .filter_map(|(n, v)| px(&v).map(|p| (n, p)))
            .collect();
        for w in vals.windows(2) {
            let ((_, pa), (b, pb)) = (&w[0], &w[1]);
            if pb <= pa {
                falhas.push(format!(
                    "[escala] {b}: {}px não é maior que o anterior ({}px)",
                    fmt_g(*pb),
                    fmt_g(*pa)
                ));
            }
        }
    }
    falhas
}

// --- geração -------------------------------------------------------------------

fn misturar(a: &str, b: &str, t: f64) -> String {
    let (ra, rb) = (rgb(a), rgb(b));
    let mut o = String::from("#");
    for (x, y) in ra.iter().zip(rb.iter()) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        let v = (x + (y - x) * t).round_ties_even() as i64;
        o.push_str(&format!("{v:02x}"));
    }
    o
}

type Escala = Vec<(i64, String)>;

fn escala(base: &str) -> Escala {
    let b = base.trim_start_matches('#');
    let base = if b.len() == 3 {
        format!("#{}", b.chars().flat_map(|c| [c, c]).collect::<String>())
    } else {
        format!("#{}", b.to_lowercase())
    };
    let mistura: [(i64, Option<(&str, f64)>); 10] = [
        (50, Some(("#ffffff", 0.93))),
        (100, Some(("#ffffff", 0.85))),
        (200, Some(("#ffffff", 0.70))),
        (300, Some(("#ffffff", 0.50))),
        (400, Some(("#ffffff", 0.25))),
        (500, None),
        (600, Some(("#000000", 0.15))),
        (700, Some(("#000000", 0.30))),
        (800, Some(("#000000", 0.45))),
        (900, Some(("#000000", 0.60))),
    ];
    mistura
        .iter()
        .map(|(p, m)| {
            (
                *p,
                m.map_or_else(|| base.clone(), |(c, t)| misturar(&base, c, t)),
            )
        })
        .collect()
}

fn passo(e: &Escala, p: i64) -> &str {
    e.iter()
        .find(|(k, _)| *k == p)
        .map_or("", |(_, v)| v.as_str())
}

fn escolhe(e: &Escala, contra: &str, minimo: f64, pref: &[i64]) -> i64 {
    if let Some(p) = pref
        .iter()
        .find(|p| contraste(passo(e, **p), contra) >= minimo)
    {
        return *p;
    }
    let mut melhor = pref[0];
    for p in &pref[1..] {
        if contraste(passo(e, *p), contra) > contraste(passo(e, melhor), contra) {
            melhor = *p;
        }
    }
    melhor
}

fn cor(v: &str) -> Value {
    json!({"$type": "color", "$value": v})
}

fn dim(v: &str) -> Value {
    json!({"$type": "dimension", "$value": v})
}

fn sombra(y: i64, b: i64, a: &str) -> Value {
    json!({"$type": "shadow", "$value": {"color": a, "offsetX": "0px", "offsetY": format!("{y}px"), "blur": format!("{b}px"), "spread": "0px"}})
}

/// Tokens DTCG completos a partir de uma cor primária e de uma neutra.
pub fn gerar(primaria: &str, neutra: &str) -> Result<Value, String> {
    if !HEX_RE.is_match(primaria) || !HEX_RE.is_match(neutra) {
        return Err("cores base têm de ser #rgb ou #rrggbb".into());
    }
    let (br, ne) = (escala(primaria), escala(neutra));
    let (branco, preto) = ("#ffffff", "#000000");
    let estados = [
        ("success", "#15803d"),
        ("warning", "#b45309"),
        ("danger", "#b91c1c"),
        ("info", "#1d4ed8"),
    ];
    let al = |esc: &str, p: i64| cor(&format!("{{color.palette.{esc}.{p}}}"));

    let mut pal = Map::new();
    pal.insert(
        "brand".into(),
        Value::Object(br.iter().map(|(p, c)| (p.to_string(), cor(c))).collect()),
    );
    pal.insert(
        "neutral".into(),
        Value::Object(ne.iter().map(|(p, c)| (p.to_string(), cor(c))).collect()),
    );
    pal.insert("white".into(), cor(branco));
    pal.insert("black".into(), cor(preto));
    for (n, v) in estados {
        pal.insert(n.into(), cor(v));
    }

    let tema = |claro: bool| -> Value {
        let fundo = if claro {
            branco.to_string()
        } else {
            passo(&ne, 900).to_string()
        };
        let sup = if claro {
            passo(&ne, 50).to_string()
        } else {
            misturar(passo(&ne, 900), branco, 0.06)
        };
        let txt = escolhe(
            &ne,
            &fundo,
            7.0,
            if claro { &[900, 800] } else { &[50, 100] },
        );
        let mut_ = escolhe(
            &ne,
            &fundo,
            4.5,
            if claro {
                &[600, 700, 800, 900]
            } else {
                &[400, 300, 200, 100]
            },
        );
        let bor = escolhe(
            &ne,
            &fundo,
            3.0,
            if claro {
                &[400, 500, 600, 700, 800]
            } else {
                &[500, 400, 300, 600, 700]
            },
        );
        let pri = escolhe(
            &br,
            &fundo,
            3.0,
            if claro {
                &[500, 600, 700, 800, 900]
            } else {
                &[500, 400, 300, 200, 100]
            },
        );
        let sobre_branco = contraste(passo(&br, pri), branco) >= contraste(passo(&br, pri), preto);
        let mut p = Map::new();
        p.insert(
            "bg".into(),
            if claro {
                cor("{color.palette.white}")
            } else {
                al("neutral", 900)
            },
        );
        p.insert("surface".into(), cor(&sup));
        p.insert("text".into(), al("neutral", txt));
        p.insert("text-muted".into(), al("neutral", mut_));
        p.insert("border".into(), al("neutral", bor));
        p.insert("primary".into(), al("brand", pri));
        p.insert(
            "on-primary".into(),
            cor(if sobre_branco {
                "{color.palette.white}"
            } else {
                "{color.palette.black}"
            }),
        );
        p.insert("focus".into(), al("brand", pri));
        for (n, v) in estados {
            p.insert(
                n.into(),
                if claro {
                    cor(&format!("{{color.palette.{n}}}"))
                } else {
                    cor(&misturar(v, branco, 0.45))
                },
            );
        }
        Value::Object(p)
    };
    let (claro, escuro) = (tema(true), tema(false));

    let mut pares: Vec<Value> = Vec::new();
    for t in TEMAS {
        for (r, b, k) in [
            ("text", "bg", "text"),
            ("text", "surface", "text"),
            ("text-muted", "bg", "text"),
            ("on-primary", "primary", "text"),
            ("border", "bg", "ui"),
            ("focus", "bg", "ui"),
            ("primary", "bg", "ui"),
        ] {
            pares.push(
                json!({"fg": format!("color.{t}.{r}"), "bg": format!("color.{t}.{b}"), "kind": k}),
            );
        }
        for e in ["success", "warning", "danger", "info"] {
            pares.push(json!({"fg": format!("color.{t}.{e}"), "bg": format!("color.{t}.bg"), "kind": "text"}));
        }
    }

    let space: Map<String, Value> = [0, 4, 8, 12, 16, 24, 32, 48, 64]
        .iter()
        .enumerate()
        .map(|(i, p)| (i.to_string(), dim(&format!("{p}px"))))
        .collect();
    let tam: Map<String, Value> = [
        ("xs", "12px"),
        ("sm", "14px"),
        ("base", "16px"),
        ("lg", "20px"),
        ("xl", "24px"),
        ("2xl", "32px"),
        ("3xl", "40px"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), dim(v)))
    .collect();
    Ok(json!({
        "$description": "Design tokens (W3C DTCG). Gerado por ds-init.py; editar à mão e validar com ds-validate.py.",
        "color": {"palette": pal, "light": claro, "dark": escuro},
        "space": space,
        "radius": {"sm": dim("4px"), "md": dim("8px"), "lg": dim("16px"), "full": dim("9999px")},
        "shadow": {"sm": sombra(1, 2, "#00000026"), "md": sombra(4, 12, "#00000026"), "lg": sombra(12, 32, "#00000033")},
        "font": {
            "family": {"sans": {"$type": "fontFamily", "$value": ["Inter", "system-ui", "sans-serif"]},
                       "mono": {"$type": "fontFamily", "$value": ["ui-monospace", "Menlo", "monospace"]}},
            "size": tam,
            "weight": {"regular": {"$type": "fontWeight", "$value": 400}, "medium": {"$type": "fontWeight", "$value": 500}, "bold": {"$type": "fontWeight", "$value": 700}},
            "line-height": {"tight": {"$type": "number", "$value": 1.25}, "normal": {"$type": "number", "$value": 1.5}},
        },
        "motion": {"duration": {"fast": {"$type": "duration", "$value": "100ms"}, "base": {"$type": "duration", "$value": "200ms"}, "slow": {"$type": "duration", "$value": "400ms"}},
                   "easing": {"standard": {"$type": "cubicBezier", "$value": [0.2, 0, 0, 1]}}},
        "breakpoint": {"sm": dim("640px"), "md": dim("768px"), "lg": dim("1024px"), "xl": dim("1280px")},
        "$extensions": {"kaizen": {"contrast": pares}},
    }))
}

// --- exportação ----------------------------------------------------------------

type Vars = Vec<(String, String)>;

fn poe(v: &mut Vars, k: String, val: String) {
    match v.iter_mut().find(|(n, _)| *n == k) {
        Some(e) => e.1 = val,
        None => v.push((k, val)),
    }
}

fn num_g(x: &Value) -> String {
    fmt_g(x.as_f64().unwrap_or(0.0))
}

fn css_valor(tipo: &str, v: &Value) -> String {
    let lista =
        |v: &Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]) };
    match tipo {
        "fontFamily" => lista(v)
            .iter()
            .map(|f| {
                let s = pystr(f);
                if FAM_RE.is_match(&s) {
                    s
                } else {
                    format!("\"{s}\"")
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
        "cubicBezier" => format!(
            "cubic-bezier({})",
            v.as_array().map_or_else(String::new, |a| a
                .iter()
                .map(num_g)
                .collect::<Vec<_>>()
                .join(", "))
        ),
        "shadow" => lista(v)
            .iter()
            .map(|s| {
                ["offsetX", "offsetY", "blur", "spread", "color"]
                    .iter()
                    .map(|k| s.get(*k).map_or_else(|| "None".into(), pystr))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ if v.is_number() => num_g(v),
        _ => pystr(v),
    }
}

/// (variáveis sem tema, variáveis por tema) com valores resolvidos.
pub(crate) fn variaveis(raiz: &Value) -> Result<(Vars, Vec<Vars>), String> {
    let mut comuns: Vars = Vec::new();
    let mut temas: Vec<Vars> = vec![Vec::new(), Vec::new()];
    let mut fs = Vec::new();
    folhas(raiz, &[], None, &mut fs);
    for (c, tipo, tok) in fs {
        if c.len() >= 2 && c[0] == "color" && c[1] == "palette" {
            continue;
        }
        let valor = css_valor(
            tipo.and_then(Value::as_str).unwrap_or(""),
            &resolver(&tok["$value"], raiz, &[])?,
        );
        match TEMAS
            .iter()
            .position(|t| c.len() > 2 && c[0] == "color" && c[1] == *t)
        {
            Some(i) => poe(
                &mut temas[i],
                format!("--color-{}", c[2..].join("-")),
                valor,
            ),
            None => poe(&mut comuns, format!("--{}", c.join("-")), valor),
        }
    }
    Ok((comuns, temas))
}

fn bloco(sel: &str, d: &Vars, ind: &str) -> String {
    let mut s = format!("{ind}{sel} {{\n");
    for (k, v) in d {
        s.push_str(&format!("{ind}  {k}: {v};\n"));
    }
    s.push_str(&format!("{ind}}}\n"));
    s
}

pub fn css(raiz: &Value) -> Result<String, String> {
    let (comuns, temas) = variaveis(raiz)?;
    let mut raiz_vars = comuns;
    for (k, v) in &temas[0] {
        poe(&mut raiz_vars, k.clone(), v.clone());
    }
    Ok(format!(
        "/* Gerado por ds-export.py a partir de design/tokens.json: não editar. */\n{}\n@media (prefers-color-scheme: dark) {{\n{}}}\n\n{}{}",
        bloco(":root", &raiz_vars, ""),
        bloco(":root:not([data-theme=\"light\"])", &temas[1], "  "),
        bloco(":root[data-theme=\"dark\"]", &temas[1], ""),
        bloco(":root[data-theme=\"light\"]", &temas[0], "")
    ))
}

pub(crate) fn tailwind(raiz: &Value) -> Result<String, String> {
    let (comuns, temas) = variaveis(raiz)?;
    let grupo = |pref: &str| -> Value {
        Value::Object(
            comuns
                .iter()
                .filter(|(k, _)| k.starts_with(pref))
                .map(|(k, _)| (k[pref.len()..].to_string(), json!(format!("var({k})"))))
                .collect(),
        )
    };
    let cores: Map<String, Value> = temas[0]
        .iter()
        .map(|(k, _)| {
            (
                k["--color-".len()..].to_string(),
                json!(format!("var({k})")),
            )
        })
        .collect();
    let mut familia = Map::new();
    for (k, v) in &comuns {
        if let Some(n) = k.strip_prefix("--font-family-") {
            familia.insert(
                n.to_string(),
                Value::Array(
                    v.split(',')
                        .map(|x| json!(x.trim().trim_matches('"')))
                        .collect(),
                ),
            );
        }
    }
    let preset = json!({"theme": {"extend": {
        "colors": cores,
        "spacing": grupo("--space-"),
        "borderRadius": grupo("--radius-"),
        "boxShadow": grupo("--shadow-"),
        "fontFamily": familia,
        "fontSize": grupo("--font-size-"),
        "fontWeight": grupo("--font-weight-"),
        "screens": comuns.iter().filter_map(|(k, v)| k.strip_prefix("--breakpoint-").map(|n| (n.to_string(), json!(v)))).collect::<Map<_, _>>(),
        "transitionDuration": comuns.iter().filter_map(|(k, v)| k.strip_prefix("--motion-duration-").map(|n| (n.to_string(), json!(v)))).collect::<Map<_, _>>(),
    }}});
    Ok(format!("// Gerado por ds-export.py a partir de design/tokens.json: não editar.\nmodule.exports = {};\n", dumps(&preset, true)))
}
