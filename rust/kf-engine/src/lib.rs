pub mod auth;

use serde_json::{json, Map, Value};
use std::path::Path;

use kf_core::pytext::{splitlines, splitlines_keep};

pub const VERSAO: i64 = 1;

pub fn frontmatter_lines(texto: &str) -> Vec<String> {
    let linhas = kf_core::pytext::splitlines(texto);
    if linhas
        .first()
        .is_none_or(|l| kf_core::pytext::strip(l) != "---")
    {
        return vec![];
    }
    linhas[1..]
        .iter()
        .take_while(|l| kf_core::pytext::strip(l) != "---")
        .map(|l| l.to_string())
        .collect()
}

/// `re.sub(r"\s+#.*$", "", v)` para `v` sem quebras de linha.
fn sem_comentario(v: &str) -> &str {
    let cs: Vec<(usize, char)> = v.char_indices().collect();
    let mut i = 0;
    while i < cs.len() {
        if kf_core::pytext::is_space(cs[i].1) {
            let mut j = i;
            while j < cs.len() && kf_core::pytext::is_space(cs[j].1) {
                j += 1;
            }
            if j < cs.len() && cs[j].1 == '#' {
                return &v[..cs[i].0];
            }
            i = j;
        } else {
            i += 1;
        }
    }
    v
}

/// Frontmatter: campos sem comentários `# ...` nem aspas; sem frontmatter `{}`.
pub fn frontmatter(texto: &str) -> Map<String, Value> {
    let mut fm = Map::new();
    let linhas = splitlines(texto);
    if linhas
        .first()
        .is_none_or(|l| kf_core::pytext::strip(l) != "---")
    {
        return fm;
    }
    for linha in &linhas[1..] {
        if kf_core::pytext::strip(linha) == "---" {
            break;
        }
        let Some((chave, valor)) = linha.split_once(':') else {
            continue;
        };
        let chave = kf_core::pytext::strip(chave);
        if chave.is_empty() {
            continue;
        }
        let v =
            sem_comentario(kf_core::pytext::strip(valor)).trim_matches(|c| c == '\'' || c == '"');
        fm.insert(chave.to_string(), json!(v));
    }
    fm
}

fn lf(texto: &str) -> String {
    texto.replace("\r\n", "\n")
}

pub fn bloco(texto: &str) -> String {
    let t = lf(texto);
    let Some(resto) = t.strip_prefix("---\n") else {
        return String::new();
    };
    resto
        .find("\n---")
        .map_or_else(String::new, |i| resto[..i].to_string())
}

pub fn campos(texto: &str) -> Map<String, Value> {
    let mut out = Map::new();
    let b = bloco(texto);
    for linha in splitlines(&b) {
        if let Some((chave, valor)) = linha.split_once(':') {
            if !chave.starts_with(' ') {
                out.insert(
                    kf_core::pytext::strip(chave).to_string(),
                    json!(kf_core::pytext::strip(valor)),
                );
            }
        }
    }
    out
}

fn cabecalho(linha: &str) -> Option<&str> {
    let resto = linha.strip_prefix("##")?;
    let mut it = resto.chars();
    it.next().filter(|c| kf_core::pytext::is_space(*c))?;
    Some(resto.trim_start_matches(kf_core::pytext::is_space))
}

pub fn seccao(texto: &str, titulo: &str, maiusculas: bool) -> String {
    let alvo = if maiusculas {
        titulo.to_string()
    } else {
        titulo.to_lowercase()
    };
    let mut corpo = String::new();
    let mut dentro = false;
    for linha in texto.split_inclusive('\n') {
        if dentro {
            if cabecalho(linha).is_some() {
                break;
            }
            corpo.push_str(linha);
        } else if linha.ends_with('\n') {
            if let Some(t) = cabecalho(linha) {
                let t = if maiusculas {
                    t.to_string()
                } else {
                    t.to_lowercase()
                };
                dentro = t.starts_with(&alvo);
            }
        }
    }
    corpo
}

pub fn parse_list(valor: Option<&str>) -> Vec<String> {
    valor
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .map(kf_core::pytext::strip)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub(crate) fn parse_permitir(valor: Option<&str>) -> Vec<String> {
    valor
        .unwrap_or("")
        .split(';')
        .map(kf_core::pytext::strip)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => {
            if *b {
                "True".into()
            } else {
                "False".into()
            }
        }
        outro => outro.to_string(),
    }
}

/// Reescreve campos do frontmatter: devolve os bytes reescritos ou a mensagem de erro.
pub fn rewrite_fields(raw: &[u8], campos: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let texto = std::str::from_utf8(raw).map_err(|e| format!("utf-8: {e}"))?;
    let mut linhas: Vec<String> = splitlines_keep(texto)
        .into_iter()
        .map(String::from)
        .collect();
    if linhas
        .first()
        .is_none_or(|l| kf_core::pytext::strip(l) != "---")
    {
        return Err("SP sem frontmatter".into());
    }
    let mut vistos: Vec<&str> = Vec::new();
    let mut fechou = false;
    for i in 1..linhas.len() {
        if kf_core::pytext::strip(&linhas[i]) == "---" {
            fechou = true;
            break;
        }
        let nome = linhas[i].split(':').next().unwrap_or("").to_string();
        if let Some((k, v)) = campos.get_key_value(nome.as_str()) {
            if linhas[i].starts_with(&format!("{nome}:")) {
                let eol = &linhas[i][sem_eol_cr_lf(&linhas[i]).len()..].to_string();
                linhas[i] = format!("{nome}: {}{eol}", py_str(v));
                vistos.push(k.as_str());
            }
        }
    }
    if !fechou {
        return Err("frontmatter sem fecho".into());
    }
    let todos = campos.keys().all(|k| vistos.contains(&k.as_str()));
    if !todos {
        return Err(format!(
            "frontmatter sem {}",
            campos
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("/")
        ));
    }
    Ok(linhas.concat().into_bytes())
}

/// `line.rstrip("\r\n")`.
fn sem_eol_cr_lf(l: &str) -> &str {
    l.trim_end_matches(['\r', '\n'])
}

fn opcao<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn ok(valor: Value) -> (String, String, i32) {
    (
        format!("{}\n", json!({"v": VERSAO, "valor": valor})),
        String::new(),
        0,
    )
}

fn erro(msg: &str) -> (String, String, i32) {
    (
        format!("{}\n", json!({"v": VERSAO, "erro": msg})),
        format!("{msg}\n"),
        2,
    )
}

/// `kf engine <cmd> (--file F | --valor V) [--campos JSON] --json` -> (stdout, stderr, rc).
pub fn run(args: &[String], forbidden: auth::Forbidden) -> (String, String, i32) {
    let Some(cmd) = args.first() else {
        return (String::new(), "uso: kf engine <frontmatter|frontmatter-lines|list|permitir|rewrite> (--file F|--valor V) --json\n".into(), 2);
    };
    let bytes = opcao(args, "--file").map(|f| std::fs::read(Path::new(f)));
    let valor = opcao(args, "--valor");
    let texto = || -> Result<String, String> {
        match &bytes {
            Some(Ok(b)) => String::from_utf8(b.clone()).map_err(|e| format!("utf-8: {e}")),
            Some(Err(e)) => Err(format!("{e}")),
            None => Err("falta --file".into()),
        }
    };
    match cmd.as_str() {
        "frontmatter" => match texto() {
            Ok(t) => ok(Value::Object(frontmatter(&t))),
            Err(e) => erro(&e),
        },
        "frontmatter-lines" => match texto() {
            Ok(t) => ok(json!(frontmatter_lines(&t))),
            Err(e) => erro(&e),
        },
        "bloco" => match texto() {
            Ok(t) => ok(json!(bloco(&t))),
            Err(e) => erro(&e),
        },
        "campos" => match texto() {
            Ok(t) => ok(Value::Object(campos(&t))),
            Err(e) => erro(&e),
        },
        "seccao" => match (texto(), opcao(args, "--titulo")) {
            (Ok(t), Some(ti)) => ok(json!(seccao(
                &t,
                ti,
                !args.iter().any(|a| a == "--ignorar-caixa")
            ))),
            (Err(e), _) => erro(&e),
            _ => erro("falta --titulo"),
        },
        "list" => ok(json!(parse_list(valor))),
        "permitir" => ok(json!(parse_permitir(valor))),
        "autorizacoes" | "precisa" => {
            let fm = match texto() {
                Ok(t) => frontmatter(&t),
                Err(e) => return erro(&e),
            };
            let repo = opcao(args, "--repo").map(Path::new);
            let branch = opcao(args, "--ramo");
            if cmd == "autorizacoes" {
                return ok(Value::Object(auth::authorizations(&fm, repo, branch)));
            }
            let Some(action) = opcao(args, "--acao") else {
                return erro("falta --acao");
            };
            ok(json!(auth::needs_question(
                &fm, action, repo, branch, forbidden
            )))
        }
        "relocate" => match (opcao(args, "--src"), opcao(args, "--dst")) {
            (Some(s), Some(d)) => match auth::relocate(Path::new(s), Path::new(d)) {
                Ok(()) => ok(Value::Null),
                Err(e) => erro(&e),
            },
            _ => erro("falta --src/--dst"),
        },
        "rewrite" => {
            let Some(Ok(b)) = &bytes else {
                return erro("falta --file");
            };
            let campos: Value = match opcao(args, "--campos").map(serde_json::from_str) {
                Some(Ok(Value::Object(m))) => Value::Object(m),
                _ => return erro("--campos tem de ser um objeto JSON"),
            };
            match rewrite_fields(b, campos.as_object().unwrap()) {
                Ok(out) => match String::from_utf8(out) {
                    Ok(s) => ok(json!(s)),
                    Err(e) => erro(&format!("utf-8: {e}")),
                },
                Err(e) => erro(&e),
            }
        }
        outro => erro(&format!("kf engine: comando desconhecido: {outro}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_comentarios_e_aspas() {
        let fm = frontmatter("---\na: 'x'  # c\nb:\n: v\nlinha\nc: \"y#z\"\n---\nd: 1\n");
        assert_eq!(Value::Object(fm), json!({"a": "x", "b": "", "c": "y#z"}));
        assert!(frontmatter("sem").is_empty());
    }

    const LF: &str = "---\nslug: x\nmodo: 'auto'  # nota\ngates:\n  - cmd: pytest\n---\n# T\n\n## 4. Criterios\n- a\n\n## Progresso\nfeito\n";

    #[test]
    fn bloco_campos_lf_e_crlf() {
        for t in [LF.to_string(), LF.replace('\n', "\r\n")] {
            assert!(bloco(&t).starts_with("slug: x\n"));
            let c = campos(&t);
            assert_eq!(c["slug"], "x");
            assert_eq!(c["modo"], "'auto'  # nota");
            assert!(!c.contains_key("- cmd") && !c.contains_key("cmd"));
        }
    }

    #[test]
    fn block_without_frontmatter_or_to_close() {
        assert_eq!(bloco("# so corpo\n"), "");
        assert!(campos("# so corpo\n").is_empty());
        assert_eq!(bloco("---\nslug: x\nmodo: auto\n"), "");
        assert!(campos("---\nslug: x\nmodo: auto\n").is_empty());
    }

    #[test]
    fn seccao_como_python() {
        assert_eq!(seccao(LF, "4.", true).trim(), "- a");
        assert_eq!(seccao(LF, "Progresso", true).trim(), "feito");
        assert_eq!(seccao(LF, "Reflect", true), "");
        assert_eq!(seccao(LF, "progresso", true), "");
        assert_eq!(seccao(LF, "progresso", false).trim(), "feito");
    }

    #[test]
    fn command_fields_block_section() {
        let d = kf_test::scratch(&format!("kf-engine-leitura-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("sp.md");
        std::fs::write(&f, LF).unwrap();
        let a = |c: &str, extra: &[&str]| {
            let mut v = vec![c.to_string(), "--file".into(), f.to_string_lossy().into()];
            v.extend(extra.iter().map(|s| s.to_string()));
            run(&v, |_| None).0
        };
        assert!(a("campos", &[]).contains("\"slug\":\"x\""));
        assert!(a("bloco", &[]).contains("slug: x"));
        assert!(a("seccao", &["--titulo", "Progresso"]).contains("feito"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn listas() {
        assert_eq!(parse_list(Some("[a, b,, c ]")), vec!["a", "b", "c"]);
        assert!(parse_list(None).is_empty());
        assert_eq!(parse_permitir(Some("x; y ;;")), vec!["x", "y"]);
    }

    #[test]
    fn rewrite_preserves_eol_and_errors() {
        let c = json!({"a": "9"});
        let o = rewrite_fields(
            b"---\r\na: 1\r\nb: 2\r\n---\r\ncorpo\r\n",
            c.as_object().unwrap(),
        )
        .unwrap();
        assert_eq!(o, b"---\r\na: 9\r\nb: 2\r\n---\r\ncorpo\r\n");
        assert_eq!(
            rewrite_fields(b"x", c.as_object().unwrap()).unwrap_err(),
            "SP sem frontmatter"
        );
        assert_eq!(
            rewrite_fields(b"---\na: 1\n", c.as_object().unwrap()).unwrap_err(),
            "frontmatter sem fecho"
        );
        assert_eq!(
            rewrite_fields(b"---\nb: 1\n---\n", c.as_object().unwrap()).unwrap_err(),
            "frontmatter sem a"
        );
    }
}
