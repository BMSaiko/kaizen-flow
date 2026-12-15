use crate::frontmatter::parse;
use crate::pytext::universal_newlines;
use crate::sp_list::{eligibility, parse_date, Data};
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
    let all = crate::sp_find::collect_with_central(root);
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
    let mut s = String::from("A subir de prioridade (kf sp-envelhecer --apply):\n");
    for r in rows {
        s.push_str(&format!(
            "  {}: {} -> {} ({}d parado)\n",
            r.slug, r.old, r.new, r.age
        ));
    }
    s
}

pub fn aplicar_texto(texto: &str, nova: &str, base: &str) -> String {
    let mut linhas: Vec<String> = texto.split('\n').map(str::to_string).collect();
    let Some(i) = linhas.iter().position(|l| l.starts_with("priority:")) else {
        return texto.to_string();
    };
    linhas[i] = format!("priority: {nova}");
    if !linhas.iter().any(|l| l.starts_with("priority_base:")) {
        linhas.insert(i + 1, format!("priority_base: {base}"));
    }
    linhas.join("\n")
}

pub fn apply(raise: &Raise) -> std::io::Result<()> {
    let bruto = fs::read(&raise.path)?;
    let texto = String::from_utf8(bruto)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(
        &raise.path,
        aplicar_texto(&texto, &raise.new, &raise.base).into_bytes(),
    )
}

fn relativos(repo: &Path, rows: &[Raise]) -> Vec<String> {
    let Ok(base) = repo.canonicalize() else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|r| {
            let rel = r
                .path
                .canonicalize()
                .ok()?
                .strip_prefix(&base)
                .ok()?
                .to_owned();
            let texto = rel.to_string_lossy().replace('\\', "/");
            (!texto.is_empty()).then_some(texto)
        })
        .collect()
}

fn erro(msg: String) -> (String, String, i32) {
    (String::new(), format!("kf sp-envelhecer: {msg}\n"), 2)
}

pub fn run_with(
    args: &[String],
    hoje: Data,
    repo: &Path,
    runner: kf_git::Runner<'_>,
) -> (String, String, i32) {
    let mut root: Option<PathBuf> = None;
    let mut selo: Option<PathBuf> = None;
    let mut json = false;
    let mut aplicar = false;
    let mut hook = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut valor = |o: &str| match it.next() {
            Some(v) => Ok(v.clone()),
            None => Err(format!("falta o valor de {o}")),
        };
        match a.as_str() {
            "--root" => match valor("--root") {
                Ok(v) => root = Some(PathBuf::from(v)),
                Err(m) => return erro(m),
            },
            "--stamp" => match valor("--stamp") {
                Ok(v) => selo = Some(PathBuf::from(v)),
                Err(m) => return erro(m),
            },
            "--apply" => aplicar = true,
            "--hook" => {
                hook = true;
                aplicar = true;
            }
            "--json" => json = true,
            other => return erro(format!("argumento inesperado: {other}")),
        }
    }
    let sp_root = root.unwrap_or_else(|| crate::sp_report::sp_root_of(repo));
    let stamp = selo.unwrap_or_else(|| repo.join(".sp-envelhecer.stamp"));
    if json {
        let items: Vec<serde_json::Value> = plan(&sp_root, hoje)
            .iter()
            .map(|r| {
                serde_json::json!({"slug": r.slug, "old": r.old, "new": r.new, "base": r.base, "age": r.age, "path": r.path.to_string_lossy()})
            })
            .collect();
        return (
            format!("{}\n", serde_json::Value::Array(items)),
            String::new(),
            0,
        );
    }
    if hook {
        let repetido = fs::read_to_string(&stamp)
            .map(|t| t.trim() == hoje.to_string())
            .unwrap_or(false);
        if repetido {
            return (String::new(), String::new(), 0);
        }
    }
    let rows = plan(&sp_root, hoje);
    let mut out = String::new();
    let mut err = String::new();
    let mut escrita_partida = false;
    for r in &rows {
        out.push_str(&render(std::slice::from_ref(r)));
        if aplicar {
            if let Some(e) = apply(r).err() {
                escrita_partida = true;
                err.push_str(&format!("kf sp-envelhecer: {}: {e}\n", r.slug));
            }
        }
    }
    if hook && !rows.is_empty() {
        let rel = relativos(repo, &rows);
        if !rel.is_empty() {
            let msg = format!("vault: envelhece prioridade de {} SP(s)", rel.len());
            let linha = kf_git::auto_commit(&repo.to_string_lossy(), &rel, &msg, runner);
            if !linha.is_empty() {
                out.push_str(&linha);
                out.push('\n');
            }
        }
    }
    if rows.is_empty() {
        out.push_str("nada a subir\n");
    }
    if hook {
        let _ = fs::write(&stamp, hoje.to_string());
        return (out, err, 0);
    }
    if escrita_partida {
        return (out, err, 1);
    }
    (out, err, 0)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let repo = match crate::sp_report::repo_root() {
        Some(r) => r,
        None => match args
            .iter()
            .position(|a| a == "--root")
            .and_then(|i| args.get(i + 1))
        {
            Some(r) => PathBuf::from(r),
            None => {
                return (
                    String::new(),
                    "kf sp-envelhecer: sem --root e fora de um repositório\n".into(),
                    2,
                )
            }
        },
    };
    run_with(
        args,
        crate::sp_list::hoje_real(),
        &repo,
        &kf_git::system_runner_timed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(root: &Path, name: &str, folder: &str, extra: &str) {
        let p = root.join(format!("proj/sp/{folder}/{name}.md"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(
            p,
            format!("---\nstatus: {folder}\nslug: {name}\nproject: proj\n{extra}---\nx\n"),
        )
        .unwrap();
    }

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-envelhecer-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn envelhecer_sobe_por_idade_e_respeita_base() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("a");
        sp(
            &r,
            "velho",
            "TODO",
            "priority: P3\nupdated: 2026-10-01\ncreated: 2026-10-01\n",
        );
        sp(&r, "novo", "TODO", "priority: P3\ncreated: 2026-11-25\n");
        sp(
            &r,
            "base",
            "Doing",
            "priority: P2\npriority_base: P3\nupdated: 2026-10-20\n",
        );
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
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("c");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let w = warning(&plan(&r, Data(2026, 11, 28)));
        assert_eq!(
            w,
            "A subir de prioridade (kf sp-envelhecer --apply):\n  velho: P3 -> P1 (58d parado)\n"
        );
        assert_eq!(warning(&[]), "");
    }

    type Calls = std::rc::Rc<std::cell::RefCell<Vec<Vec<String>>>>;

    fn calls() -> Calls {
        std::rc::Rc::new(std::cell::RefCell::new(Vec::new()))
    }

    fn git_runner(
        branch: &str,
        registo: Calls,
    ) -> impl Fn(&[String]) -> std::io::Result<kf_git::Output> + '_ {
        move |a: &[String]| {
            registo.borrow_mut().push(a.to_vec());
            let stdout = if a.iter().any(|x| x == "rev-parse") {
                format!("{branch}\n")
            } else {
                String::new()
            };
            Ok(kf_git::Output {
                code: 0,
                stdout,
                stderr: String::new(),
            })
        }
    }

    fn caminho<'a>(r: &'a Path, extra: &[&'a str]) -> Vec<String> {
        let mut v = vec!["--root".to_string(), r.to_string_lossy().into_owned()];
        v.extend(extra.iter().map(|s| s.to_string()));
        v
    }

    fn texto(r: &Path) -> String {
        fs::read_to_string(r.join("proj/sp/TODO/velho.md")).unwrap()
    }

    #[test]
    fn aplicar_texto_reescreve_priority_e_insere_base_depois() {
        let t = "---\nstatus: TODO\npriority: P3\nslug: x\n---\ncorpo\n";
        assert_eq!(
            aplicar_texto(t, "P1", "P3"),
            "---\nstatus: TODO\npriority: P1\npriority_base: P3\nslug: x\n---\ncorpo\n"
        );
    }

    #[test]
    fn aplicar_texto_preserva_base_existente() {
        let t = "---\npriority: P2\npriority_base: P3\nslug: x\n---\ncorpo\n";
        assert_eq!(
            aplicar_texto(t, "P1", "P3"),
            "---\npriority: P1\npriority_base: P3\nslug: x\n---\ncorpo\n"
        );
    }

    #[test]
    fn aplicar_texto_sem_priority_devolve_inalterado() {
        let t = "---\nstatus: TODO\n---\ncorpo\n";
        assert_eq!(aplicar_texto(t, "P1", "P3"), t);
    }

    #[test]
    fn run_dry_run_mostra_mas_nao_escreve_nem_chama_git() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("dry");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let registo = calls();
        let (out, err, rc) = run_with(
            &caminho(&r, &[]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!(
            (out.as_str(), err.as_str(), rc),
            ("velho: P3 -> P1 (58d parado)\n", "", 0)
        );
        assert!(registo.borrow().is_empty());
        assert!(texto(&r).contains("priority: P3"));
        assert!(!texto(&r).contains("priority_base"));
    }

    #[test]
    fn run_apply_escreve_e_a_segunda_corrida_nada_a_subir() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("apply");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let registo = calls();
        let (out, err, rc) = run_with(
            &caminho(&r, &["--apply"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!(
            (out.as_str(), err.as_str(), rc),
            ("velho: P3 -> P1 (58d parado)\n", "", 0)
        );
        assert!(texto(&r).contains("priority: P1\npriority_base: P3\n"));
        assert!(registo.borrow().is_empty());
        let (out2, err2, rc2) = run_with(
            &caminho(&r, &["--apply"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!(
            (out2.as_str(), err2.as_str(), rc2),
            ("nada a subir\n", "", 0)
        );
    }

    #[test]
    fn run_hook_commita_caminho_relativo_e_poe_selo_sem_newline() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("hook");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let registo = calls();
        let (out, err, rc) = run_with(
            &caminho(&r, &["--hook"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!((err.as_str(), rc), ("", 0));
        assert!(out.contains("velho: P3 -> P1 (58d parado)\n"));
        assert!(out.contains("auto-commit: 1 ficheiro(s) commitados e enviados\n"));
        let c = registo.borrow();
        let repo = r.to_string_lossy().into_owned();
        assert_eq!(
            c[0],
            [
                "git",
                "-C",
                repo.as_str(),
                "rev-parse",
                "--abbrev-ref",
                "HEAD"
            ]
        );
        assert_eq!(
            c[1],
            [
                "git",
                "-C",
                repo.as_str(),
                "add",
                "--",
                "proj/sp/TODO/velho.md"
            ]
        );
        assert_eq!(
            c[2],
            [
                "git",
                "-C",
                repo.as_str(),
                "commit",
                "-q",
                "-m",
                "vault: envelhece prioridade de 1 SP(s)",
                "--",
                "proj/sp/TODO/velho.md"
            ]
        );
        assert_eq!(c[3], ["git", "-C", repo.as_str(), "push"]);
        assert_eq!(
            fs::read_to_string(r.join(".sp-envelhecer.stamp")).unwrap(),
            "2026-11-28"
        );
        drop(c);
        let (out2, err2, rc2) = run_with(
            &caminho(&r, &["--hook"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!((out2.as_str(), err2.as_str(), rc2), ("", "", 0));
        assert_eq!(registo.borrow().len(), 4);
    }

    #[test]
    fn run_hook_stamp_personalizado_bloca_no_mesmo_dia() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("stamp");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let selo = r.join("selo");
        let extra = selo.to_string_lossy().into_owned();
        let registo = calls();
        let args = caminho(&r, &["--hook", "--stamp", extra.as_str()]);
        let (out, _, rc) = run_with(
            &args,
            Data(2026, 11, 28),
            &r,
            &git_runner("main", registo.clone()),
        );
        assert_eq!(rc, 0);
        assert!(out.contains("auto-commit: fora de master, ignorado\n"));
        assert!(texto(&r).contains("priority: P1"));
        assert_eq!(fs::read_to_string(&selo).unwrap(), "2026-11-28");
        assert!(!r.join(".sp-envelhecer.stamp").exists());
        let (out2, err2, rc2) = run_with(
            &args,
            Data(2026, 11, 28),
            &r,
            &git_runner("main", registo.clone()),
        );
        assert_eq!((out2.as_str(), err2.as_str(), rc2), ("", "", 0));
    }

    #[test]
    fn run_hook_sem_subidas_nao_chama_git_mas_poe_selo() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("hook_vazio");
        sp(&r, "novo", "TODO", "priority: P3\ncreated: 2026-11-25\n");
        let registo = calls();
        let (out, err, rc) = run_with(
            &caminho(&r, &["--hook"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo.clone()),
        );
        assert_eq!((out.as_str(), err.as_str(), rc), ("nada a subir\n", "", 0));
        assert!(registo.borrow().is_empty());
        assert_eq!(
            fs::read_to_string(r.join(".sp-envelhecer.stamp")).unwrap(),
            "2026-11-28"
        );
    }

    #[test]
    fn run_hook_fora_de_master_escreve_mas_nao_faz_push() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("hook_ramo");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let registo = calls();
        let (out, _, rc) = run_with(
            &caminho(&r, &["--hook"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("topic", registo.clone()),
        );
        assert_eq!(rc, 0);
        assert!(out.contains("auto-commit: fora de master, ignorado\n"));
        assert!(texto(&r).contains("priority: P1\npriority_base: P3\n"));
        assert_eq!(registo.borrow().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn falha_de_escrita_da_rc_1_no_apply_e_aviso_no_hook() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        use std::os::unix::fs::PermissionsExt;
        for (flag, rc_esperada) in [("--apply", 1), ("--hook", 0)] {
            let r = tmp(&format!("escrita_{}", rc_esperada));
            sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
            let p = r.join("proj/sp/TODO/velho.md");
            fs::set_permissions(&p, fs::Permissions::from_mode(0o444)).unwrap();
            let registo = calls();
            let (out, err, rc) = run_with(
                &caminho(&r, &[flag]),
                Data(2026, 11, 28),
                &r,
                &git_runner("master", registo.clone()),
            );
            assert_eq!(rc, rc_esperada, "{flag}: {err}");
            assert!(out.contains("velho: P3 -> P1 (58d parado)\n"));
            assert!(err.contains("kf sp-envelhecer: "), "{flag}: {err}");
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o644));
        }
    }

    #[test]
    fn run_argumento_inesperado_rc_2_com_prefixo_kf_sp_envelhecer() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("args");
        let registo = calls();
        let (out, err, rc) = run_with(
            &["--x".into()],
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo),
        );
        assert_eq!((out.as_str(), rc), ("", 2));
        assert_eq!(err, "kf sp-envelhecer: argumento inesperado: --x\n");
    }

    #[test]
    fn run_json_devolve_o_formato_actual() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("json");
        sp(&r, "velho", "TODO", "priority: P3\ncreated: 2026-10-01\n");
        let registo = calls();
        let (out, err, rc) = run_with(
            &caminho(&r, &["--json"]),
            Data(2026, 11, 28),
            &r,
            &git_runner("master", registo),
        );
        assert_eq!((err.as_str(), rc), ("", 0));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let o = &v[0];
        assert_eq!(o["slug"], "velho");
        assert_eq!(o["old"], "P3");
        assert_eq!(o["new"], "P1");
        assert_eq!(o["base"], "P3");
        assert_eq!(o["age"], 58);
    }

    #[test]
    fn envelhecer_ignora_bloqueados() {
        let _g = kf_test::env_guard::lock();
        let _sr = kf_test::env_guard::SpRootGuard::empty();
        let r = tmp("b");
        sp(&r, "dep", "TODO", "priority: P3\ncreated: 2026-01-01\n");
        sp(
            &r,
            "bloq",
            "TODO",
            "priority: P3\ncreated: 2026-01-01\ndepends_on: [dep]\n",
        );
        let rows = plan(&r, Data(2026, 11, 28));
        assert!(rows.iter().any(|x| x.slug == "dep"));
        assert!(rows.iter().all(|x| x.slug != "bloq"));
    }
}
