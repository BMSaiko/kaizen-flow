//! `kf skill-cut SKILL "## Secção" REF --title TXT [--numbered]`: porte de `skill-cut.py`.
use regex::Regex;
use std::path::{Component, Path};

fn comps(p: &Path) -> Vec<Component<'_>> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect()
}

fn splitlines(t: &str) -> Vec<String> {
    t.split('\n').map(String::from).collect()
}

fn split_blocks(body: &[String], numbered: bool) -> Vec<String> {
    let start = Regex::new(if numbered {
        r"^(\d+\. |### )"
    } else {
        r"^(- |### )"
    })
    .unwrap();
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in body {
        if start.is_match(line) {
            blocks.push(vec![line]);
        } else if let Some(b) = blocks.last_mut() {
            b.push(line);
        }
    }
    blocks
        .into_iter()
        .map(|b| b.join("\n").trim_end_matches('\n').to_string())
        .collect()
}

fn label(block: &str) -> String {
    let first = block.split('\n').next().unwrap_or("");
    if let Some(r) = first.strip_prefix("### ") {
        return r.trim().to_string();
    }
    let bold = Regex::new(r"\*\*(.+?)\*\*")
        .unwrap()
        .captures(block)
        .map(|c| c[1].to_string());
    let text = bold.unwrap_or_else(|| {
        Regex::new(r"^(- |\d+\. )")
            .unwrap()
            .replace(first, "")
            .to_string()
    });
    let t = Regex::new(r"\s+").unwrap().replace_all(&text, " ");
    t.trim()
        .trim_end_matches(['.', ':'])
        .chars()
        .take(110)
        .collect()
}

fn executar(a: &Args) -> Result<String, String> {
    let (skill, refp) = (Path::new(&a.skill), Path::new(&a.refp));
    let bruto = std::fs::read(skill).map_err(|e| format!("{}: {e}", a.skill))?;
    let texto = String::from_utf8(bruto)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines = splitlines(&texto);
    let level = a.heading.split(' ').next().unwrap_or("").chars().count();
    let begin = lines
        .iter()
        .position(|l| *l == a.heading)
        .ok_or("heading não encontrado")?;
    let fim = Regex::new(&format!(r"^#{{1,{level}}} ")).map_err(|e| e.to_string())?;
    let end = (begin + 1..lines.len())
        .find(|&i| fim.is_match(&lines[i]))
        .unwrap_or(lines.len());
    let blocks = split_blocks(&lines[begin + 1..end], a.numbered);
    if blocks.is_empty() {
        return Err("nenhum bloco encontrado".into());
    }
    let (rc, sc) = (comps(refp), comps(skill.parent().unwrap_or(Path::new(""))));
    if rc.len() < sc.len() || rc[..sc.len()] != sc[..] {
        return Err("a referência não fica sob a pasta da skill".into());
    }
    let rel: Vec<String> = rc[sc.len()..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let rel = rel.join("/");
    let n = blocks.len();
    let index: Vec<String> = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| format!("{}. {}", i + 1, label(b)))
        .collect();
    let mut rt = vec![
        format!("# {}", a.title),
        String::new(),
        format!(
            "Movido de `SKILL.md` ({}); texto integral, {n} entradas.",
            a.heading
        ),
        String::new(),
    ];
    for (i, b) in blocks.iter().enumerate() {
        rt.extend([
            format!("## {}. {}", i + 1, label(b)),
            String::new(),
            b.clone(),
            String::new(),
        ]);
    }
    let ref_out = rt.join("\n");
    if !blocks.iter().all(|b| ref_out.contains(b.as_str())) {
        return Err("bloco perdido na referência".into());
    }
    let total: usize = blocks.iter().map(|b| b.chars().count()).sum();
    let mut out: Vec<String> = lines[..=begin].to_vec();
    out.extend([String::new(), format!("Texto integral em `{rel}` ({n} entradas, numeradas como abaixo). Ler só a entrada relevante."), String::new()]);
    out.extend(index.iter().cloned());
    out.push(String::new());
    out.extend(lines[end..].iter().cloned());
    if let Some(p) = refp.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(refp, ref_out).map_err(|e| e.to_string())?;
    std::fs::write(skill, out.join("\n")).map_err(|e| e.to_string())?;
    Ok(format!(
        "blocos={n} indice={} chars_movidos={total} linhas_skill={}\n",
        index.len(),
        out.len()
    ))
}

struct Args {
    skill: String,
    heading: String,
    refp: String,
    title: String,
    numbered: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut pos, mut title, mut numbered) = (Vec::new(), None, false);
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--numbered" {
            numbered = true;
        } else if a == "--title" {
            i += 1;
            title = Some(
                args.get(i)
                    .ok_or("argument --title: expected one argument")?
                    .clone(),
            );
        } else if let Some(v) = a.strip_prefix("--title=") {
            title = Some(v.to_string());
        } else if a.starts_with("--") && a.len() > 2 {
            return Err(format!("unrecognized arguments: {a}"));
        } else {
            pos.push(a.clone());
        }
        i += 1;
    }
    let title = title.ok_or("the following arguments are required: --title")?;
    if pos.len() != 3 {
        return Err("uso: skill-cut SKILL \"## Secção\" REF --title TXT [--numbered]".into());
    }
    let mut it = pos.into_iter();
    Ok(Args {
        skill: it.next().unwrap(),
        heading: it.next().unwrap(),
        refp: it.next().unwrap(),
        title,
        numbered,
    })
}

pub fn run(args: &[String]) -> (String, String, i32) {
    match parse(args) {
        Err(e) => (String::new(), format!("kf skill-cut: {e}\n"), 2),
        Ok(a) => match executar(&a) {
            Ok(s) => (s, String::new(), 0),
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
        },
    }
}
