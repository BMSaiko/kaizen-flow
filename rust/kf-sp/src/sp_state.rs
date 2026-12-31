use crate::frontmatter::parse;
use crate::gates::parse_gates;
use crate::kf_errors;
use crate::panel_state as pe;
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::pytext::{splitlines, strip};
use crate::sp_list::Sp;
use crate::sp_report::{git_line, sp_root_of};
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;

const MAX_LINES: usize = 30;
const MAX_FILES: usize = 8;
const MAX_PROGRESS: usize = 3;
const FRAGMENT_MIN: usize = 6;
const BRIEF_LABELS: [&str; 8] = [
    "fase",
    "estado",
    "próximo passo",
    "ler",
    "factos",
    "em aberto",
    "gates por correr",
    "último passo",
];
const BRIEF_LINE_MAX: usize = 200;

pub fn progress_field(lines: &[String], label: &str) -> Option<String> {
    let wanted = label.to_lowercase();
    lines.iter().enumerate().find_map(|(i, l)| {
        let t = l
            .trim()
            .trim_start_matches(['-', '*', ' '])
            .trim_start_matches("**");
        let lower = t.to_lowercase();
        let rest = lower.strip_prefix(&wanted)?;
        let rest = rest.trim_start_matches("**");
        let cut = t.len() - rest.len();
        let value = rest.strip_prefix(':')?;
        let value = t[cut + (rest.len() - value.len())..]
            .trim()
            .trim_start_matches("**")
            .trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
        let items: Vec<&str> = lines[i + 1..]
            .iter()
            .map(|l| l.trim())
            .map_while(|l| l.strip_prefix("- ").filter(|v| !v.starts_with("**")))
            .collect();
        (!items.is_empty()).then(|| items.join(" · "))
    })
}

fn clip(text: &str) -> String {
    if text.chars().count() <= BRIEF_LINE_MAX {
        return text.to_string();
    }
    let head: String = text.chars().take(BRIEF_LINE_MAX).collect();
    format!("{head}…")
}

pub fn progress_brief(lines: &[String]) -> Vec<String> {
    let picked: Vec<String> = BRIEF_LABELS
        .iter()
        .filter_map(|label| {
            progress_field(lines, label).map(|v| format!("{}: {}", label_title(label), clip(&v)))
        })
        .collect();
    if picked.is_empty() {
        return lines[lines.len().saturating_sub(MAX_PROGRESS)..]
            .iter()
            .map(|l| clip(strip(l)))
            .collect();
    }
    picked
}

fn label_title(label: &str) -> String {
    let mut chars = label.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

pub fn stale_progress(lines: &[String], git_files: &[String]) -> Option<String> {
    let touched = progress_field(lines, "Ficheiros tocados")?;
    let missing: Vec<String> = git_files
        .iter()
        .filter_map(|l| l.get(3..).map(|p| p.trim().to_string()))
        .filter(|p| !p.is_empty() && !touched.contains(p.as_str()))
        .collect();
    if missing.is_empty() {
        None
    } else {
        Some(format!(
            "⚠ progresso desatualizado: {} ficheiro(s) alterado(s) fora de «Ficheiros tocados»",
            missing.len()
        ))
    }
}

pub fn section(text: &str, prefix: &str) -> String {
    let head = Regex::new(&format!(r"(?m)^##\s+{}[^\n]*\n", regex::escape(prefix))).unwrap();
    let Some(found) = head.find(text) else {
        return String::new();
    };
    let next = Regex::new(r"(?m)^##\s").unwrap();
    let end = next
        .find_at(text, found.end())
        .map_or(text.len(), |m| m.start());
    text[found.end()..end].to_string()
}

fn project_ok(sp: &Sp, project: Option<&str>) -> bool {
    let Some(project) = project.filter(|p| !p.is_empty()) else {
        return true;
    };
    let project = project.replace('\\', "/");
    let project = project.trim_matches('/');
    let posix = sp.path.to_string_lossy().replace('\\', "/");
    sp.project == project || format!("/{posix}").contains(&format!("/{project}/sp/"))
}

fn without_date(slug: &str) -> String {
    Regex::new(r"-\d{4}-\d{2}-\d{2}$")
        .unwrap()
        .replace(slug, "")
        .into_owned()
}

fn fragment<'a>(sps: &[&'a Sp], reference: &str) -> Vec<&'a Sp> {
    let has_date = Regex::new(r"\d{4}-\d{2}-\d{2}")
        .unwrap()
        .is_match(reference);
    if reference.chars().count() < FRAGMENT_MIN || reference.contains('/') || has_date {
        return Vec::new();
    }
    sps.iter()
        .copied()
        .filter(|sp| sp.slug.contains(reference))
        .collect()
}

fn find<'a>(sps: &'a [Sp], reference: &str, project: Option<&str>) -> Vec<&'a Sp> {
    let name = Path::new(reference)
        .file_name()
        .map_or(reference.to_string(), |n| n.to_string_lossy().into_owned());
    let base = name.strip_suffix(".md").unwrap_or(&name).to_string();
    let ok: Vec<&Sp> = sps.iter().filter(|sp| project_ok(sp, project)).collect();
    let exact: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|sp| sp.slug == reference || sp.slug == base)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let undated = without_date(&base);
    let matched: Vec<&Sp> = ok
        .iter()
        .copied()
        .filter(|sp| sp.slug == undated || (undated == base && without_date(&sp.slug) == base))
        .collect();
    if !matched.is_empty() {
        return matched;
    }
    fragment(&ok, &base)
}

pub fn estado(
    _root: &Path,
    reference: &str,
    project: Option<&str>,
    git_lines: &[String],
    behind: u32,
) -> String {
    let sps = crate::sp_resolve::central_sps();
    let by_path: Vec<&Sp> = if reference.ends_with(".md") {
        let wanted = std::fs::canonicalize(reference).ok();
        sps.iter()
            .filter(|sp| wanted.is_some() && std::fs::canonicalize(&sp.path).ok() == wanted)
            .collect()
    } else {
        Vec::new()
    };
    let found = if by_path.is_empty() {
        find(&sps, reference, project)
    } else {
        by_path
    };
    if found.len() > 1 {
        let names: Vec<String> = found
            .iter()
            .map(|s| format!("{} [{}]", s.slug, s.project))
            .collect();
        return format!(
            "SP ambíguo: {reference} ({}); usar o slug completo ou --project",
            names.join(", ")
        );
    }
    let Some(target) = found.first().copied() else {
        return format!(
            "SP não encontrado: {reference}{}",
            crate::sp_resolve::MIGRATE_HINT
        );
    };
    let text = crate::pytext::universal_newlines(&String::from_utf8_lossy(
        &std::fs::read(&target.path).unwrap_or_default(),
    ));
    let fm = parse(&text).unwrap_or_default();
    let done: HashSet<&str> = sps
        .iter()
        .filter(|s| s.status == "Done")
        .map(|s| s.slug.as_str())
        .collect();
    let unmet: Vec<&str> = target
        .depends_on
        .iter()
        .map(String::as_str)
        .filter(|d| !done.contains(d))
        .collect();

    let criteria = Regex::new(r"(?m)^- \[([ xX])\]").unwrap();
    let checked = criteria
        .captures_iter(&section(&text, "4."))
        .filter(|c| c[1].eq_ignore_ascii_case("x"))
        .count();
    let total = criteria.captures_iter(&section(&text, "4.")).count();
    let step_re = Regex::new(r"(?m)^\d+\.\s+(.*)").unwrap();
    let steps: Vec<String> = step_re
        .captures_iter(&section(&text, "7."))
        .map(|c| c[1].to_string())
        .collect();
    let progress_all: Vec<String> = splitlines(&section(&text, "Progresso"))
        .into_iter()
        .filter(|l| !strip(l).is_empty())
        .map(str::to_string)
        .collect();
    let mut progress = progress_brief(&progress_all);
    let git_files: Vec<String> = git_lines.iter().skip(1).cloned().collect();
    if let Some(w) = stale_progress(&progress_all, &git_files) {
        progress.push(w);
    }
    let branch = git_lines.first().map_or("?", String::as_str);
    let files: &[String] = if git_lines.is_empty() {
        &[]
    } else {
        &git_lines[1..]
    };

    let children = sps
        .iter()
        .filter(|s| s.parent == target.slug && s.project == target.project)
        .count();
    let deps = if unmet.is_empty() {
        (if target.depends_on.is_empty() {
            "-"
        } else {
            "ok"
        })
        .to_string()
    } else {
        format!("por cumprir {}", unmet.join(", "))
    };
    let mut out = vec![
        format!(
            "{} · {} · {} · {} · modo {}",
            target.slug,
            target.status,
            target.priority,
            target.project,
            Some(fm.texto("modo"))
                .filter(|m| !m.is_empty())
                .unwrap_or("auto")
        ),
        format!(
            "parent: {} · dependências: {deps}",
            if target.parent.is_empty() {
                "-"
            } else {
                &target.parent
            }
        ),
        format!(
            "critérios: {checked}/{total} · gates: {} · michi: {}",
            parse_gates(&text).len(),
            Some(fm.texto("michi_modelo"))
                .filter(|m| !m.is_empty())
                .unwrap_or("default")
        ),
        format!(
            "passos ({}): {}",
            steps.len(),
            steps
                .iter()
                .take(6)
                .map(|s| s.trim_end_matches('.'))
                .collect::<Vec<_>>()
                .join(" | ")
        ),
    ];
    if strip(fm.texto("spike")) == "incerto" {
        out.push(format!(
            "spike: incerto · max_requests {} · antes do plano",
            fm.get("max_requests").unwrap_or("15")
        ));
    }
    if children > 0 {
        out.push(format!("filhos: {children} filhos"));
    }
    if fm.texto("kind") == "program" {
        let exec = fm.texto("execucao");
        out.push(format!(
            "execução: {}",
            if exec.is_empty() {
                crate::sp_execution::DEFAULT_MODE
            } else {
                exec
            }
        ));
    }
    if !progress.is_empty() {
        out.push("progresso:".to_string());
        out.extend(progress.iter().map(|l| format!("  {}", strip(l))));
    }
    if behind > 0 {
        out.push(format!(
            "⚠ ramo {behind} commits atrás de master: git merge master antes de criar SP"
        ));
    }
    out.push(format!("git: {branch} · {} alterados", files.len()));
    out.extend(files.iter().take(MAX_FILES).map(|l| format!("  {l}")));
    if files.len() > MAX_FILES {
        out.push(format!("  … +{}", files.len() - MAX_FILES));
    }
    out.truncate(MAX_LINES);
    out.join("\n")
}

pub const USAGE: &str = "usage: kf sp-estado [-h] [--project PROJECT] [--msg MSG] [--fila FILA] [--root ROOT] [--listar] [--json] [--todas] [--migrar] [--antigo ANTIGO] [sp] [estado]\n";

fn one_line(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn git_state(repo: &Path) -> Vec<String> {
    let branch = git_line(repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["status", "--short"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut lines = Vec::new();
    if !branch.is_empty() {
        lines.push(branch);
    }
    lines.extend(splitlines(&status).into_iter().map(str::to_string));
    lines
}

fn behind_master(repo: &Path) -> u32 {
    git_line(repo, &["rev-list", "--count", "HEAD..master"])
        .parse()
        .unwrap_or(0)
}

fn orphans() -> Vec<String> {
    crate::sp_resume::candidates(Path::new("."))
}

fn str_field<'a>(sp: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    sp.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
}

pub fn list(root: Option<&Path>, as_json: bool, all: bool) -> String {
    let mut queues = pe::queues(root);
    if !all {
        queues.retain(|f| {
            f.get("erro").is_some()
                || f["sps"].as_array().is_none_or(|a| a.is_empty())
                || f["sps"].as_array().unwrap().iter().any(|sp| {
                    !sp.get("estado")
                        .and_then(|v| v.as_str())
                        .is_some_and(crate::state_base::is_final)
                })
        });
    }
    let orphan_slugs = orphans();
    let free = pe::free_slots(root);
    if as_json {
        let cleaned: Vec<serde_json::Value> = queues
            .iter()
            .map(|f| {
                let mut f = f.clone();
                if let Some(sps) = f.get_mut("sps").and_then(|v| v.as_array_mut()) {
                    for sp in sps {
                        if let Some(o) = sp.as_object_mut() {
                            o.shift_remove("pane");
                        }
                    }
                }
                f
            })
            .collect();
        let orphans_json: Vec<serde_json::Value> = orphan_slugs
            .iter()
            .map(|s| serde_json::json!({"slug": s, "estado": "interrompido", "proximo": format!("kaizen resume {s}")}))
            .collect();
        let doc = serde_json::json!({"vagas_livres": free, "max": pe::MAX_PARALLEL, "filas": cleaned, "interrompidos": orphans_json});
        return kf_disco::serializar(&doc);
    }
    if queues.is_empty() && orphan_slugs.is_empty() {
        return format!("sem filas · vagas livres {free}/{}", pe::MAX_PARALLEL);
    }
    let mut out = vec![format!("vagas livres {free}/{}", pe::MAX_PARALLEL)];
    out.extend(
        orphan_slugs
            .iter()
            .map(|s| format!("{s} · interrompido · kaizen resume {s}")),
    );
    for f in &queues {
        let sps = f["sps"].as_array().cloned().unwrap_or_default();
        let mode = str_field(f, "modo").unwrap_or("-");
        let mut head = format!(
            "{} · {mode} · {} SPs",
            f["fila"].as_str().unwrap_or(""),
            sps.len()
        );
        if let Some(e) = str_field(f, "erro") {
            head.push_str(&format!(" · {e}"));
        }
        out.push(head);
        for sp in &sps {
            let mut parts = vec![
                sp["slug"].as_str().unwrap_or("").to_string(),
                sp["estado"].as_str().unwrap_or("").to_string(),
            ];
            for k in ["modelo", "msg"] {
                if let Some(v) = str_field(sp, k) {
                    parts.push(one_line(v));
                }
            }
            if let Some(m) = str_field(sp, "motivo") {
                if !str_field(sp, "msg").is_some_and(|msg| msg.contains(m)) {
                    parts.push(one_line(m));
                }
            }
            if let Some(r) = str_field(sp, "retoma_em") {
                parts.push(format!("retoma {r}"));
            }
            out.push(format!("  {}", parts.join(" · ")));
        }
    }
    out.join("\n")
}

fn refusal(e: &crate::state_base::StateError) -> String {
    let (ec, what, why, state, next) = if e.msg.contains("lock") && e.msg.contains("timeout") {
        (
            "EC-028",
            format!("sp-estado: {e}"),
            "outro processo tem o lock do estado das filas",
            "nada escrito",
            "repetir daqui a uns segundos",
        )
    } else if e.no_slot {
        (
            "EC-033",
            format!("sp-estado: {e}"),
            "o teto global de painéis ativos está atingido",
            "o SP fica no estado em que estava",
            "esperar que um painel acabe; a fila reaproveita a vaga",
        )
    } else if e.msg.contains(crate::state_base::UNREADABLE) {
        (
            "EC-031",
            format!("sp-estado: {e}"),
            "o JSON do estado do painel está corrompido",
            "ficheiro intacto (nada adivinhado)",
            "`kf sp-estado --listar`",
        )
    } else {
        (
            "EC-046",
            format!("sp-estado: {e}"),
            "pedido inválido ao estado da fila",
            "nada escrito",
            "`kf sp-estado --listar` mostra slugs e estados válidos",
        )
    };
    kf_errors::erro(ec, &what, why, state, next).unwrap_or_else(|m| m)
}

fn usage_error(msg: &str) -> (String, String, i32) {
    (
        String::new(),
        format!("{USAGE}kf sp-estado: error: {msg}\n"),
        2,
    )
}

pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("sp-estado", args, run_inner(args))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "msg",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "fila",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "listar",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "json",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "todas",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "migrar",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "antigo",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["sp", "estado"], 0, 2) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return usage_error(&e),
    };
    let root = a.get("root").map(std::path::PathBuf::from);
    let new_state = a.posicionais.get(1).map(String::as_str);
    if a.flag("listar") || a.flag("migrar") || new_state.is_some() {
        if a.flag("listar") {
            return (
                format!(
                    "{}\n",
                    list(root.as_deref(), a.flag("json"), a.flag("todas"))
                ),
                String::new(),
                0,
            );
        }
        if a.flag("migrar") {
            let old = a.get("antigo").map(std::path::PathBuf::from);
            return match crate::state_migration::migrate_old(old.as_deref(), root.as_deref(), None)
            {
                Ok(Some(id)) => (format!("migrado para a fila {id}\n"), String::new(), 0),
                Ok(None) => (
                    "sem estado antigo: nada a migrar\n".to_string(),
                    String::new(),
                    0,
                ),
                Err(e) => (String::new(), format!("{}\n", refusal(&e)), 1),
            };
        }
        let slug = a.posicionais.first().map_or("", String::as_str);
        return match pe::transition(
            slug,
            &pe::Change {
                state: new_state.unwrap_or(""),
                msg: a.get("msg"),
                now: None,
                force_done: false,
                fields: &Default::default(),
            },
            a.get("fila"),
            root.as_deref(),
        ) {
            Ok(sp) => (
                format!(
                    "{} · {} · fila {}\n",
                    sp["slug"].as_str().unwrap_or(""),
                    sp["estado"].as_str().unwrap_or(""),
                    sp["fila"].as_str().unwrap_or("")
                ),
                String::new(),
                0,
            ),
            Err(e) => (String::new(), format!("{}\n", refusal(&e)), 1),
        };
    }
    let Some(reference) = a.posicionais.first() else {
        return usage_error("falta o slug (ou --listar / --migrar)");
    };
    let repo = kf_wt::root::git_toplevel_cwd()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let out = estado(
        &sp_root_of(&repo),
        reference,
        a.get("project"),
        &git_state(&repo),
        behind_master(&repo),
    );
    let rc = if out.starts_with("SP não encontrado") {
        1
    } else {
        0
    };
    (format!("{out}\n"), String::new(), rc)
}

#[cfg(test)]
mod brief_tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn brief_keeps_next_step_even_when_it_is_not_in_the_last_lines() {
        let lines = v(&[
            "Fase: da",
            "Estado: gates verdes",
            "Último passo: migrei X",
            "Próximo passo: kf test --fase 4",
            "Ficheiros tocados: a.rs b.rs",
            "Gates por correr: cargo test",
            "Decisões: nenhuma",
        ]);
        let brief = progress_brief(&lines);
        assert!(brief.iter().any(|l| l == "Próximo passo: kf test --fase 4"));
        assert!(brief.iter().any(|l| l == "Fase: da"));
        assert!(brief.iter().all(|l| !l.starts_with("Decisões")));
    }

    #[test]
    fn stale_progress_flags_untracked_changes() {
        let lines = v(&["Ficheiros tocados: a.rs b.rs"]);
        assert!(stale_progress(&lines, &v(&[" M a.rs", "?? b.rs"])).is_none());
        let w = stale_progress(&lines, &v(&[" M a.rs", " M c.rs"])).unwrap();
        assert!(w.contains("desatualizado") && w.contains('1'));
        assert!(stale_progress(&v(&["x"]), &v(&[" M c.rs"])).is_none());
    }

    #[test]
    fn brief_reads_bold_and_bullet_labels() {
        let lines = v(&["- **Fase**: da", "- **Próximo passo**: kf x"]);
        assert_eq!(
            progress_brief(&lines),
            v(&["Fase: da", "Próximo passo: kf x"])
        );
    }

    #[test]
    fn brief_falls_back_to_the_tail_and_clips_long_lines() {
        let lines = v(&["a", "b", "c", "d"]);
        assert_eq!(progress_brief(&lines), v(&["b", "c", "d"]));
        let long = format!("Próximo passo: {}", "x".repeat(400));
        let brief = progress_brief(&[long]);
        assert!(brief[0].ends_with('…') && brief[0].chars().count() <= BRIEF_LINE_MAX + 20);
    }
}
