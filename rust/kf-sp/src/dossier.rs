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

pub fn draft(fase: &str, steps: &[String], files: &[String], gates: &[String]) -> String {
    let join = |v: &[String], empty: &str| {
        if v.is_empty() {
            empty.to_string()
        } else {
            v.join(", ")
        }
    };
    format!(
        "Feito: fase {fase}; passos: {}\nDecisões: sem decisões novas registadas (rever antes de gravar)\nProvas: {}\nFicheiros: {}\nPróximo passo: continuar a seguir à fase {fase}",
        join(steps, "nenhum passo no journal"),
        join(gates, "sem gates registados"),
        join(files, "nenhum ficheiro alterado"),
    )
}

pub fn changed_files(dir: &Path) -> Vec<String> {
    let run = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
    };
    run(&["diff", "--name-only", "origin/HEAD...HEAD"])
        .or_else(|| run(&["diff", "--name-only", "HEAD~1"]))
        .unwrap_or_default()
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let get = |f: &str| {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let (Some(sp), Some(fase)) = (get("--sp"), get("--fase")) else {
        return (
            String::new(),
            "usage: kf dossier --sp FILE --fase F [--draft | --write TEXT | --check]\n".into(),
            2,
        );
    };
    let path = std::path::PathBuf::from(&sp);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return (String::new(), format!("{sp}: {e}\n"), 3),
    };
    if args.iter().any(|a| a == "--check") {
        return match check(&text, &fase) {
            Ok(()) => (format!("dossier {fase}: ok\n"), String::new(), 0),
            Err(e) => (String::new(), format!("{e}\n"), 1),
        };
    }
    if let Some(entry) = get("--write") {
        return match append(&path, &fase, &entry) {
            Ok(()) => (format!("dossier {fase}: gravado\n"), String::new(), 0),
            Err(e) => (String::new(), format!("{e}\n"), 1),
        };
    }
    let dir = get("--dir")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let files = changed_files(&dir);
    let gates: Vec<String> = args
        .windows(2)
        .filter(|w| w[0] == "--gate")
        .map(|w| w[1].clone())
        .collect();
    let steps: Vec<String> = args
        .windows(2)
        .filter(|w| w[0] == "--passo")
        .map(|w| w[1].clone())
        .collect();
    (
        format!("{}\n", draft(&fase, &steps, &files, &gates)),
        String::new(),
        0,
    )
}

pub fn retomar(text: &str) -> String {
    match brief(text) {
        Some((fase, next)) => format!("retomar: última fase {fase}; próximo passo: {next}\n"),
        None => "retomar: sem dossier\n".into(),
    }
}

pub fn retomar_run(args: &[String]) -> (String, String, i32) {
    let Some(sp) = args
        .windows(2)
        .find(|w| w[0] == "--sp")
        .map(|w| w[1].clone())
    else {
        return (String::new(), "usage: kf retomar --sp FILE\n".into(), 2);
    };
    match std::fs::read_to_string(&sp) {
        Ok(t) => (retomar(&t), String::new(), 0),
        Err(e) => (String::new(), format!("{sp}: {e}\n"), 3),
    }
}

pub fn missing_phases(text: &str, phases: &[&str]) -> Vec<String> {
    phases
        .iter()
        .filter(|f| check(text, f).is_err())
        .map(|f| f.to_string())
        .collect()
}

pub fn split_gate(args: &[String]) -> (Vec<String>, Option<String>, bool) {
    let mut rest = Vec::new();
    let mut sp = None;
    let mut skip = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sp" if i + 1 < args.len() => {
                sp = Some(args[i + 1].clone());
                i += 1;
            }
            "--sem-dossier" => skip = true,
            _ => rest.push(args[i].clone()),
        }
        i += 1;
    }
    (rest, sp, skip)
}

pub fn gate_report(sp: &str, phases: &[&str]) -> Result<(), String> {
    let text = std::fs::read_to_string(sp).map_err(|e| format!("{sp}: {e}"))?;
    let miss = missing_phases(&text, phases);
    if miss.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "dossier: faltam entradas completas para: {} (kf dossier --sp {sp} --fase F --draft; --sem-dossier é a exceção)",
            miss.join(", ")
        ))
    }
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

    #[test]
    fn draft_is_valid_and_cold_start_works() {
        let d = draft(
            "dr",
            &["dr/p1".into()],
            &["a.rs".into()],
            &["cargo test rc=0".into()],
        );
        assert!(validate(&d).is_ok());
        assert!(validate(&draft("dr", &[], &[], &[])).is_ok());
        let t = format!("## Dossier\n\n### dr\n{d}\n");
        assert!(retomar(&t).contains("fase dr"));
        assert!(retomar("x").contains("sem dossier"));
    }

    #[test]
    fn run_write_then_check() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sp.md");
        std::fs::write(&p, "# t\n").unwrap();
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let sp = p.to_str().unwrap();
        assert_eq!(run(&a(&["--sp", sp, "--fase", "dr", "--check"])).2, 1);
        assert_eq!(run(&a(&["--sp", sp, "--fase", "dr", "--write", FULL])).2, 0);
        assert_eq!(run(&a(&["--sp", sp, "--fase", "dr", "--check"])).2, 0);
        assert_eq!(run(&a(&["--fase", "dr"])).2, 2);
    }

    #[test]
    fn split_gate_strips_flags_and_reports_missing() {
        let a: Vec<String> = ["--slug", "x", "--sp", "f.md", "--sem-dossier"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (rest, sp, skip) = split_gate(&a);
        assert_eq!(rest, vec!["--slug", "x"]);
        assert_eq!(sp.as_deref(), Some("f.md"));
        assert!(skip);
        let t = format!("## Dossier\n\n### dr\n{FULL}\n");
        assert_eq!(missing_phases(&t, &["dr", "dp"]), vec!["dp"]);
    }
}
