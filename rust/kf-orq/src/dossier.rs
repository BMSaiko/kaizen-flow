use regex::Regex;
use std::path::Path;

pub const FIELDS: [&str; 5] = ["Feito", "Decisões", "Provas", "Ficheiros", "Próximo passo"];

pub const MODEL: &str = "### <fase>\nFeito: <o que ficou feito>\nDecisões: <decisões e porquês>\nProvas: <comando e rc>\nFicheiros: <ficheiros tocados>\nPróximo passo: <próxima ação>";

fn section(text: &str) -> String {
    Regex::new(r"(?ms)^## Dossier[^\n]*\n(.*?)(?:^## |\z)")
        .expect("fixed regex is valid")
        .captures(text)
        .map(|c| c[1].to_string())
        .unwrap_or_default()
}

pub fn entries(text: &str) -> Vec<(String, String)> {
    let body = section(text);
    let head = Regex::new(r"(?m)^### +(\S[^\n]*)$").expect("fixed regex is valid");
    let marks: Vec<(usize, usize, String)> = head
        .captures_iter(&body)
        .map(|c| {
            let m = c.get(0).expect("whole match");
            (m.start(), m.end(), c[1].trim().to_string())
        })
        .collect();
    marks
        .iter()
        .enumerate()
        .map(|(i, (_, end, name))| {
            let stop = marks.get(i + 1).map(|n| n.0).unwrap_or(body.len());
            (name.clone(), body[*end..stop].to_string())
        })
        .collect()
}

pub fn missing_fields(entry: &str) -> Vec<&'static str> {
    FIELDS
        .iter()
        .copied()
        .filter(|f| {
            let re = Regex::new(&format!(
                r"(?m)^[ \t]*(?:[-*][ \t]+)?{}:[ \t]*(\S.*)$",
                regex::escape(f)
            ))
            .expect("escaped regex is valid");
            !re.is_match(entry)
        })
        .collect()
}

pub fn validate(entry: &str) -> Result<(), String> {
    let miss = missing_fields(entry);
    if miss.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "dossier: entrada incompleta, faltam: {}\nmodelo:\n{}",
            miss.join(", "),
            MODEL
        ))
    }
}

pub fn check(text: &str, fase: &str) -> Result<(), String> {
    match entries(text).into_iter().find(|(n, _)| n == fase) {
        None => Err(format!(
            "dossier: sem entrada para a fase {fase} (kf dossier --draft --fase {fase}; --sem-dossier é a exceção)"
        )),
        Some((_, body)) => validate(&body),
    }
}

pub fn render(fase: &str, entry: &str) -> String {
    format!("### {}\n{}\n", fase, entry.trim())
}

pub fn append(path: &Path, fase: &str, entry: &str) -> Result<(), String> {
    validate(entry)?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if entries(&text).iter().any(|(n, _)| n == fase) {
        return Err(format!("dossier: a fase {fase} já tem entrada"));
    }
    let block = render(fase, entry);
    let out = if section(&text).is_empty()
        && !Regex::new(r"(?m)^## Dossier")
            .expect("fixed regex is valid")
            .is_match(&text)
    {
        format!("{}\n\n## Dossier\n\n{}", text.trim_end(), block)
    } else {
        let re =
            Regex::new(r"(?ms)(^## Dossier[^\n]*\n.*?)(\n## |\z)").expect("fixed regex is valid");
        re.replace(&text, |c: &regex::Captures| {
            format!(
                "{}\n{}{}",
                c[1].trim_end(),
                block,
                if c[2].is_empty() {
                    String::new()
                } else {
                    format!("\n{}", &c[2][1..])
                }
            )
        })
        .into_owned()
    };
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn brief(text: &str) -> Option<(String, String)> {
    let (name, body) = entries(text).pop()?;
    let re = Regex::new(r"(?m)^[ \t]*(?:[-*][ \t]+)?Próximo passo:[ \t]*(\S.*)$")
        .expect("fixed regex is valid");
    let next = re
        .captures(&body)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default();
    Some((name, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "Feito: a\nDecisões: b\nProvas: c rc=0\nFicheiros: d\nPróximo passo: e";

    #[test]
    fn validate_lists_missing_fields_and_model() {
        let e = validate("Feito: a\nProvas: x").unwrap_err();
        assert!(e.contains("Decisões"));
        assert!(e.contains("Ficheiros"));
        assert!(e.contains("Próximo passo"));
        assert!(e.contains("modelo:"));
        assert!(!e.contains("faltam: Feito"));
    }

    #[test]
    fn validate_accepts_full_entry() {
        assert!(validate(FULL).is_ok());
    }

    #[test]
    fn empty_field_value_counts_as_missing() {
        assert_eq!(
            missing_fields("Feito:\nDecisões: b\nProvas: c\nFicheiros: d\nPróximo passo: e"),
            vec!["Feito"]
        );
    }

    #[test]
    fn check_needs_entry_for_the_phase() {
        let t = format!("# x\n\n## Dossier\n\n### dr\n{FULL}\n\n## Outra\nz\n");
        assert!(check(&t, "dr").is_ok());
        assert!(check(&t, "dp").unwrap_err().contains("sem entrada"));
        assert!(check("# sem dossier", "dr").is_err());
    }

    #[test]
    fn append_creates_section_and_rejects_duplicates() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sp.md");
        std::fs::write(&p, "# t\n\n## Decisões\n- x\n").unwrap();
        append(&p, "dr", FULL).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("## Dossier"));
        assert!(check(&t, "dr").is_ok());
        assert!(append(&p, "dr", FULL).unwrap_err().contains("já tem"));
        append(&p, "dp", FULL).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(entries(&t).len(), 2);
        assert!(t.contains("## Decisões"));
    }

    #[test]
    fn append_keeps_following_sections() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sp.md");
        std::fs::write(&p, "# t\n\n## Dossier\n\n### dr\nFeito: a\nDecisões: b\nProvas: c\nFicheiros: d\nPróximo passo: e\n\n## Reflect\nx\n").unwrap();
        append(&p, "dp", FULL).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.find("### dp").unwrap() < t.find("## Reflect").unwrap());
        assert_eq!(entries(&t).len(), 2);
    }

    #[test]
    fn append_refuses_incomplete_entry_without_writing() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sp.md");
        std::fs::write(&p, "# t\n").unwrap();
        assert!(append(&p, "dr", "Feito: a").is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# t\n");
    }

    #[test]
    fn brief_returns_last_entry_next_step() {
        let t = format!(
            "## Dossier\n\n### dr\n{FULL}\n\n### dp\n{}\n",
            FULL.replace("e", "zz")
        );
        assert_eq!(brief(&t).unwrap().0, "dp");
        assert!(brief("# nada").is_none());
    }
}
