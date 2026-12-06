use crate::frontmatter::parse;
use crate::pytext::universal_newlines;
use crate::sp_list::{collect, eligibility, parse_date, Data};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const STEP_DAYS: i64 = 14;
const ORDER: [&str; 3] = ["P3", "P2", "P1"];

#[derive(Debug, PartialEq, Eq)]
pub struct Raise {
    pub slug: String,
    pub old: String,
    pub new: String,
    pub base: String,
    pub age: i64,
    pub path: PathBuf,
}

fn rank(p: &str) -> usize {
    ORDER.iter().position(|x| *x == p).unwrap_or(0)
}

fn target(base: &str, age: i64) -> &'static str {
    let steps = age.max(0) / STEP_DAYS;
    ORDER[(rank(base) as i64 + steps).min(2) as usize]
}

fn is_priority(s: &str) -> bool {
    matches!(s, "P1" | "P2" | "P3")
}

pub fn plan(root: &Path, today: Data) -> Vec<Raise> {
    let mut warnings = String::new();
    let all = collect(root, true, &mut warnings);
    let blocked: HashSet<(String, String)> = eligibility(&all)
        .1
        .iter()
        .map(|(i, _)| (all[*i].project.clone(), all[*i].slug.clone()))
        .collect();
    let mut out = Vec::new();
    for sp in all.iter().filter(|s| s.status != "Done") {
        if blocked.contains(&(sp.project.clone(), sp.slug.clone())) {
            continue;
        }
        let text = fs::read(&sp.path)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .map(|t| universal_newlines(&t))
            .unwrap_or_default();
        let fm = parse(&text).unwrap_or_default();
        let updated = if fm.tem("updated") {
            parse_date(fm.texto("updated"))
        } else {
            None
        };
        let age = updated
            .or(sp.created)
            .map_or(0, |d| today.dias() - d.dias());
        let base = if is_priority(fm.texto("priority_base")) {
            fm.texto("priority_base").to_string()
        } else {
            sp.priority.clone()
        };
        let new = target(&base, age);
        if rank(new) > rank(&sp.priority) {
            out.push(Raise {
                slug: sp.slug.clone(),
                old: sp.priority.clone(),
                new: new.to_string(),
                base,
                age,
                path: sp.path.clone(),
            });
        }
    }
    out
}

pub fn render(rows: &[Raise]) -> String {
    rows.iter()
        .map(|r| format!("{}: {} -> {} ({}d parado)\n", r.slug, r.old, r.new, r.age))
        .collect()
}

pub fn warning(rows: &[Raise]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let mut s = String::from("A subir de prioridade (sp-envelhecer.py --apply):\n");
    for r in rows {
        s.push_str(&format!("  {}: {} -> {} ({}d parado)\n", r.slug, r.old, r.new, r.age));
    }
    s
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut root = None;
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--root" => root = it.next().cloned(),
            "--json" => json = true,
            other => return (String::new(), format!("kf sp-envelhecer-plan: argumento inesperado: {other}\n"), 2),
        }
    }
    let root = match root {
        Some(r) => PathBuf::from(r),
        None => match crate::sp_report::repo_root() {
            Some(r) => crate::sp_report::sp_root_of(&r),
            None => {
                return (
                    String::new(),
                    "kf sp-envelhecer-plan: sem --root e fora de um repositório\n".into(),
                    2,
                )
            }
        },
    };
    let rows = plan(&root, crate::sp_list::hoje_real());
    if json {
        let items: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                serde_json::json!({"slug": r.slug, "old": r.old, "new": r.new, "base": r.base, "age": r.age, "path": r.path.to_string_lossy()})
            })
            .collect();
        return (format!("{}\n", serde_json::Value::Array(items)), String::new(), 0);
    }
    (render(&rows), String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(root: &Path, name: &str, folder: &str, extra: &str) {
        let p = root.join(format!("proj/sp/{folder}/{name}.md"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, format!("---\nstatus: {folder}\nslug: {name}\nproject: proj\n{extra}---\nx\n")).unwrap();
    }

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-envelhecer-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn envelhecer_sobe_por_idade_e_respeita_base() {
        let r = tmp("a");
        sp(&r, "velho", "TODO", "priority: P3\nupdated: 2026-10-01\ncreated: 2026-10-01\n");
        sp(&r, "novo", "TODO", "priority: P3\ncreated: 2026-11-25\n");
        sp(&r, "base", "Doing", "priority: P2\npriority_base: P3\nupdated: 2026-10-20\n");
        sp(&r, "topo", "TODO", "priority: P1\ncreated: 2025-01-01\n");
        let rows = plan(&r, Data(2026, 11, 28));
        let got: Vec<(String, String, String, i64)> = rows
            .iter()
            .map(|x| (x.slug.clone(), x.old.clone(), x.new.clone(), x.age))
            .collect();
        assert!(got.contains(&("velho".into(), "P3".into(), "P1".into(), 58)));
        assert!(got.contains(&("base".into(), "P2".into(), "P1".into(), 39)));
        assert!(got.iter().all(|g| g.0 != "novo" && g.0 != "topo"));
    }

    #[test]
    fn target_sobe_a_cada_14_dias_e_para_em_p1() {
        assert_eq!(target("P3", 13), "P3");
        assert_eq!(target("P3", 14), "P2");
        assert_eq!(target("P3", 28), "P1");
        assert_eq!(target("P1", 99), "P1");
    }

    #[test]
    fn aviso_lista_subidas_e_e_vazio_sem_nada() {
        let r = tmp("c");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let w = warning(&plan(&r, Data(2026, 11, 28)));
        assert_eq!(
            w,
            "A subir de prioridade (sp-envelhecer.py --apply):\n  velho: P3 -> P1 (58d parado)\n"
        );
        assert_eq!(warning(&[]), "");
    }

    #[test]
    fn envelhecer_ignora_bloqueados() {
        let r = tmp("b");
        sp(&r, "dep", "TODO", "priority: P3\ncreated: 2026-01-01\n");
        sp(&r, "bloq", "TODO", "priority: P3\ncreated: 2026-01-01\ndepends_on: [dep]\n");
        let rows = plan(&r, Data(2026, 11, 28));
        assert!(rows.iter().any(|x| x.slug == "dep"));
        assert!(rows.iter().all(|x| x.slug != "bloq"));
    }
}
