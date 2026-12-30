use crate::frontmatter::parse;
use crate::gates::parse_gates;
use crate::pyargs::{parse as parse_args, py_int, Opt, AJUDA};
use crate::schema::errors_new;
use crate::sp_approval::{eight_sections, now, pending, write_fields, MIN_ROUNDS};
use crate::sp_find::{default_root, find, locate};
use crate::sp_list::Sp;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: kf sp-aprovar [-h] [--programa] [--rondas RONDAS] [--verificar] [--project PROJECT] slug\n";

fn read(sp: &Sp) -> Result<String, String> {
    std::fs::read(&sp.path)
        .map_err(|e| e.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
}

fn pick<'a>(sps: &'a [Sp], slug: &str, project: &str) -> Result<&'a Sp, String> {
    let found = find(sps, slug, project);
    match found.len() {
        0 => Err(format!("SP '{slug}' não encontrado; ver kf sp-list")),
        1 => Ok(found[0]),
        _ => Err(format!(
            "SP '{slug}' ambíguo ({}); usar o slug completo ou --project",
            found
                .iter()
                .map(|s| s.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn field(text: &str, key: &str) -> String {
    parse(text).unwrap_or_default().texto(key).to_string()
}

fn auto_gaps(text: &str) -> Vec<String> {
    let fm = match parse(text) {
        Ok(fm) => fm,
        Err(_) => return Vec::new(),
    };
    if fm.get("modo") == Some("manual") {
        return Vec::new();
    }
    let mut gaps = errors_new(&fm, text);
    if parse_gates(text).is_empty() && gaps.iter().all(|g| !g.contains("gates:")) {
        gaps.push("modo auto exige 'gates:' executáveis".to_string());
    }
    gaps
}

pub fn verify(root: &Path, slug: &str, project: &str) -> (i32, String) {
    let loc = locate(root, slug);
    let sp = match pick(&loc.sps, slug, project) {
        Ok(s) => s,
        Err(e) => return (1, format!("erro: {e}")),
    };
    let text = read(sp).unwrap_or_default();
    if pending(
        &field(&text, "date"),
        &field(&text, "aprovado"),
        &field(&text, "origem"),
    ) {
        return (
            1,
            format!(
                "{slug}: por aprovar. Correr `kf sp-resumo {slug}`, mostrar o resumo ao user e, com o «sim», `kf sp-aprovar {slug} --rondas N`"
            ),
        );
    }
    (0, format!("{slug}: aprovado"))
}

pub(crate) fn approve(
    root: &Path,
    slug: &str,
    rounds: i64,
    program: bool,
    project: &str,
) -> Result<String, String> {
    let loc = locate(root, slug);
    let sp = pick(&loc.sps, slug, project)?;
    let slug = sp.slug.clone();
    let text = read(sp)?;
    let dirs = crate::plan_cuts::plan_dirs_for(Path::new("."), &slug);
    if let Some(gap) = crate::plan_cuts::cuts_gap(&text, &dirs, &slug) {
        if gap.blocking {
            return Err(gap.message);
        }
        eprintln!("aviso: {}", gap.message);
    }
    let gaps = auto_gaps(&text);
    if !gaps.is_empty() {
        return Err(format!("SP em modo auto incompleto: {}", gaps.join("; ")));
    }
    if rounds < MIN_ROUNDS && !(rounds == 0 && eight_sections(&text)) {
        return Err(format!(
            "grill-me obrigatório: mínimo {MIN_ROUNDS} ronda (--rondas); `--rondas 0` só com as 8 secções do SP preenchidas"
        ));
    }
    let mut targets: Vec<&Sp> = vec![sp];
    if program {
        targets.extend(
            loc.sps
                .iter()
                .filter(|s| s.project == sp.project && s.parent == slug),
        );
    }
    let mut done = 0;
    for s in targets {
        let t = read(s)?;
        if !field(&t, "aprovado").is_empty() && field(&t, "grill") == rounds.to_string() {
            continue;
        }
        write_fields(
            &s.path,
            &[("aprovado", now()), ("grill", rounds.to_string())],
        )?;
        done += 1;
    }
    Ok(format!(
        "{slug}: aprovado ({done} SP gravados, grill {rounds})"
    ))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "programa",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "rondas",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "verificar",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => {
            return (
                String::new(),
                format!("{USAGE}kf sp-aprovar: error: {e}\n"),
                2,
            )
        }
    };
    let rounds = match a.get("rondas") {
        None => 0,
        Some(v) => match py_int(v) {
            Some(n) => n,
            None => {
                return (
                    String::new(),
                    format!(
                    "{USAGE}kf sp-aprovar: error: argument --rondas: invalid int value: '{v}'\n"
                ),
                    2,
                )
            }
        },
    };
    let explicit_root = a.get("root").map(PathBuf::from);
    let root = explicit_root.clone().unwrap_or_else(default_root);
    let project = a.get("project").unwrap_or("");
    let slug = locate(&root, &a.posicionais[0]).slug;
    if a.flag("verificar") {
        let verify_root = if explicit_root.is_none() {
            crate::sp_report::repo_root()
                .and_then(|repo| kf_wt::redirect::worktree_of_sp(&repo, &slug))
                .map(|wt| crate::sp_report::sp_root_of(&wt))
                .unwrap_or_else(|| root.clone())
        } else {
            root
        };
        let (rc, msg) = verify(&verify_root, &slug, project);
        return if rc == 0 {
            (format!("{msg}\n"), String::new(), 0)
        } else {
            (String::new(), format!("{msg}\n"), rc)
        };
    }
    if explicit_root.is_none() {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
        let mut fwd = vec!["sp-aprovar".to_string()];
        fwd.extend(args.iter().cloned());
        let repo = crate::sp_report::repo_root().unwrap_or_else(|| PathBuf::from("."));
        if let Some(rc) = kf_wt::redirect::redirect(&repo, &slug, &program, &fwd) {
            return (String::new(), String::new(), rc);
        }
    }
    match approve(&root, &slug, rounds, a.flag("programa"), project) {
        Ok(m) => (format!("{m}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(modo: &str, gates: &str, decisions: &str) -> String {
        let mut t = format!(
            "---\nstatus: TODO\ncreated: c\nupdated: u\nphase: SP\nslug: s\ndate: 2026-12-06\nproject: p\npriority: P2\nmodo: {modo}\n{gates}---\n"
        );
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
            t.push_str(&format!("## {}. {n}\nbody\n\n", i + 1));
        }
        t + decisions
    }

    const GATES: &str = "gates:\n  - cmd: cargo test\n";
    const DECISIONS: &str = "## Decisões\n- chosen\n";

    #[test]
    fn auto_without_gates_is_refused_and_named() {
        let gaps = auto_gaps(&sp("auto", "", DECISIONS));
        assert!(gaps.iter().any(|g| g.contains("gates")), "{gaps:?}");
    }

    #[test]
    fn auto_without_decisions_is_refused_and_named() {
        let gaps = auto_gaps(&sp("auto", GATES, ""));
        assert!(gaps.iter().any(|g| g.contains("Decisões")), "{gaps:?}");
    }

    #[test]
    fn complete_auto_is_accepted() {
        assert!(auto_gaps(&sp("auto", GATES, DECISIONS)).is_empty());
    }

    #[test]
    fn missing_mode_counts_as_auto() {
        let text = sp("auto", "", DECISIONS).replace("modo: auto\n", "");
        assert!(!text.contains("modo:"));
        let gaps = auto_gaps(&text);
        assert!(gaps.iter().any(|g| g.contains("gates")), "{gaps:?}");
    }

    #[test]
    fn manual_is_untouched() {
        assert!(auto_gaps(&sp("manual", "", "")).is_empty());
    }

    fn approve_dated(slug: &str, date: &str, cuts: &str) -> Result<String, String> {
        let root = kf_test::env_guard::CentralRoot::new(slug);
        let folder = root.join("p").join("TODO");
        std::fs::create_dir_all(&folder).unwrap();
        let text = sp("manual", "", cuts)
            .replace("slug: s\n", &format!("slug: {slug}\n"))
            .replace("date: 2026-12-06", &format!("date: {date}"));
        std::fs::write(folder.join(format!("{slug}.md")), text).unwrap();
        approve(&root, slug, 1, false, "")
    }

    #[test]
    fn new_manual_sp_without_cuts_is_refused() {
        for cuts in ["", "## Cortes\n"] {
            let e = approve_dated("cuts-new-refused", "2030-01-01", cuts).unwrap_err();
            assert!(e.contains("## Cortes"), "{e}");
        }
    }

    #[test]
    fn cuts_listed_or_old_sp_are_approved() {
        approve_dated("cuts-mid-listed", "2026-12-28", "## Cortes\n- nenhum: x\n").unwrap();
        let answered = "## Cortes\n- requisitos: a (dono: B)\n- eliminado: c\n- simplificado: d\n";
        approve_dated("cuts-new-answered", "2030-01-01", answered).unwrap();
        let partial = answered.replace("- eliminado: c\n", "");
        let e = approve_dated("cuts-new-partial", "2030-01-01", &partial).unwrap_err();
        assert!(e.contains("- eliminado:"), "{e}");
        approve_dated("cuts-old-missing", "2026-12-06", "").unwrap();
    }
}
