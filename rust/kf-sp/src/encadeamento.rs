//! Encadeamento de SPs children de um programa (kind: program).
//!
//! `next` é **derivado** do grafo (`parent` + `depends_on`), sem campo novo. Estas funções são puras
//! sobre [`Sp`] (I/O só no [`claim`] e no comando [`run`]):
//! - [`proximos`] — slugs de filhos TODO cujas `depends_on` estão todas em Done (inclui o filho fechado);
//! - [`fechar_mae`] — `true` quando todos os filhos do programa estão Done;
//! - [`ciclo`] — slug envolvido num ciclo de `depends_on`, ou `None`;
//! - [`validate_programa`] — avisos de ciclos e referências inexistentes (agregado, não altera `schema::validate`);
//! - [`claim`] — move TODO→Doing por rename (ponto de commit); falha = já reclamado;
//! - [`run`] — `kf sp-close`: lança os next elegíveis e sinaliza o fecho da mãe.

use crate::sp_list::Sp;
use kf_engine::rewrite_fields;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Filhos de `kid` (mesmo projeto e `parent`, excluindo o próprio), pela ordem de `sps`.
fn irmaos<'a>(sps: &'a [Sp], kid: &Sp) -> Vec<&'a Sp> {
    sps.iter()
        .filter(|s| s.project == kid.project && s.parent == kid.parent && s.slug != kid.slug)
        .collect()
}

/// Slugs de filhos TODO elegíveis: todas as `depends_on` em Done (o filho fechado conta como Done).
pub fn proximos(sps: &[Sp], kid: &Sp) -> Vec<String> {
    let mut feitos: HashSet<&str> = sps
        .iter()
        .filter(|s| s.status == "Done")
        .map(|s| s.slug.as_str())
        .collect();
    feitos.insert(kid.slug.as_str());
    irmaos(sps, kid)
        .into_iter()
        .filter(|s| s.status == "TODO" && s.depends_on.iter().all(|d| feitos.contains(d.as_str())))
        .map(|s| s.slug.clone())
        .collect()
}

/// `true` quando `kid` tem mãe e todos os filhos do programa estão Done (o próprio incluído).
pub fn fechar_mae(sps: &[Sp], kid: &Sp) -> bool {
    if kid.parent.is_empty() {
        return false;
    }
    let filhos = irmaos(sps, kid);
    !filhos.is_empty() && filhos.iter().all(|s| s.status == "Done") && kid.status == "Done"
}

/// Slug de um filho de `programa` (mesmo projeto) envolvido num ciclo de `depends_on`, ou `None`.
pub fn ciclo(sps: &[Sp], programa: &str) -> Option<String> {
    let nos: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.parent == programa && !s.parent.is_empty())
        .collect();
    let nomes: HashSet<&str> = nos.iter().map(|s| s.slug.as_str()).collect();
    // 0 por visitar, 1 no caminho, 2 fechado.
    let mut cor: std::collections::HashMap<&str, u8> = nomes.iter().map(|&n| (n, 0)).collect();
    fn dfs<'a>(
        slug: &'a str,
        por_slug: &std::collections::HashMap<&'a str, &'a Sp>,
        cor: &mut std::collections::HashMap<&'a str, u8>,
    ) -> Option<String> {
        cor.insert(slug, 1);
        if let Some(sp) = por_slug.get(slug) {
            for d in &sp.depends_on {
                if !por_slug.contains_key(d.as_str()) {
                    continue;
                }
                match cor.get(d.as_str()).copied().unwrap_or(0) {
                    1 => return Some(d.clone()),
                    0 => {
                        if let Some(c) = dfs(d, por_slug, cor) {
                            return Some(c);
                        }
                    }
                    _ => {}
                }
            }
        }
        cor.insert(slug, 2);
        None
    }
    let por_slug: std::collections::HashMap<&str, &Sp> =
        nos.iter().map(|s| (s.slug.as_str(), *s)).collect();
    for s in &nos {
        if cor.get(s.slug.as_str()).copied().unwrap_or(0) == 0 {
            if let Some(c) = dfs(s.slug.as_str(), &por_slug, &mut cor) {
                return Some(c);
            }
        }
    }
    None
}

/// Avisos de um programa: ciclo de dependências e `depends_on` para slugs inexistentes.
pub fn validate_programa(sps: &[Sp]) -> Vec<String> {
    let mut avisos = Vec::new();
    let programas: HashSet<&str> = sps
        .iter()
        .filter(|s| s.kind == "program")
        .map(|s| s.slug.as_str())
        .collect();
    for &prog in &programas {
        let filhos: Vec<&Sp> = sps.iter().filter(|s| s.parent == prog).collect();
        let nomes: HashSet<&str> = filhos.iter().map(|s| s.slug.as_str()).collect();
        if let Some(c) = ciclo(sps, prog) {
            avisos.push(format!("{prog}: ciclo de depends_on em '{c}'"));
        }
        for f in &filhos {
            for d in &f.depends_on {
                if !nomes.contains(d.as_str()) {
                    avisos.push(format!(
                        "{prog}: depends_on de '{}' aponta slug inexistente '{d}'",
                        f.slug
                    ));
                }
            }
        }
    }
    avisos
}

/// Hoje: `KF_HOJE` (AAAA-MM-DD) ou a data UTC.
fn hoje() -> String {
    if let Ok(d) = std::env::var("KF_HOJE") {
        if d.len() == 10 {
            return d;
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (ano, mes, dia) = civil_de_dias(secs.div_euclid(86400));
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// `(ano, mês, dia)` a partir de dias desde a época (algoritmo de Howard Hinnant).
pub fn civil_de_dias(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Move `src` para `dst` com `git mv` se tracked, senão `std::fs::rename`.
pub fn relocate(src: &Path, dst: &Path) -> Result<(), String> {
    let pai = src.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dst.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let nome = src.file_name().unwrap_or_default();
    let tracked = std::process::Command::new("git")
        .arg("-C")
        .arg(pai)
        .args(["ls-files", "--error-unmatch"])
        .arg(nome)
        .output()
        .is_ok_and(|o| o.status.success());
    if tracked {
        // `git -C pai` reinterpreta paths relativos a partir de `pai`; usar absolutos evita duplicar o prefixo.
        let abs = |p: &Path| {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                std::env::current_dir().unwrap_or_default().join(p)
            }
        };
        let src_abs = abs(src);
        let dst_abs = abs(dst);
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(pai)
            .arg("mv")
            .arg(&src_abs)
            .arg(&dst_abs)
            .output()
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).into_owned());
        }
        Ok(())
    } else {
        std::fs::rename(src, dst).map_err(|e| e.to_string())
    }
}

/// Reclama `sp` para Doing: reescreve `status`/`updated` e move TODO→Doing por rename.
/// `Err` se a origem já não existe (já reclamado) ou a escrita falha.
pub fn claim(sp: &Sp) -> Result<PathBuf, String> {
    if sp.status != "TODO" {
        return Err(format!(
            "{} já está em {} (claim recusado)",
            sp.slug, sp.status
        ));
    }
    let raw = std::fs::read(&sp.path).map_err(|e| format!("{} já reclamado ({e})", sp.slug))?;
    let mut campos = Map::new();
    campos.insert("status".into(), Value::String("Doing".into()));
    campos.insert("updated".into(), Value::String(hoje()));
    let novo = rewrite_fields(&raw, &campos)?;
    let sp_dir = sp
        .path
        .parent()
        .and_then(|p| p.parent())
        .ok_or("caminho do SP sem pasta 'sp'")?;
    let dst = sp_dir
        .join("Doing")
        .join(sp.path.file_name().unwrap_or_default());
    std::fs::write(&sp.path, &novo).map_err(|e| e.to_string())?;
    relocate(&sp.path, &dst)?;
    Ok(dst)
}

const USO: &str = "usage: sp-close.py [-h] --root ROOT --slug SLUG [--project PROJECT]\n";

/// `kf sp-close`: lança os next elegíveis (claim TODO→Doing) e sinaliza o fecho da mãe.
pub fn run(args: &[String]) -> (String, String, i32) {
    let (mut root, mut slug, mut project) = (None, None, None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => root = args.get(i + 1).cloned(),
            "--slug" => slug = args.get(i + 1).cloned(),
            "--project" => project = args.get(i + 1).cloned(),
            outro => {
                return (
                    String::new(),
                    format!("{USO}sp-close.py: error: argumento desconhecido '{outro}'\n"),
                    2,
                )
            }
        }
        i += 2;
    }
    let (Some(root), Some(slug)) = (root, slug) else {
        return (
            String::new(),
            format!("{USO}sp-close.py: error: --root e --slug são obrigatórios\n"),
            2,
        );
    };
    let root = Path::new(&root);
    let avisos = String::new();
    let sps = crate::sp_find::collect_with_central(root);
    let kid = sps
        .iter()
        .find(|s| s.slug == slug && project.as_ref().is_none_or(|p| s.project == *p));
    let Some(kid) = kid else {
        return (
            String::new(),
            format!("sp-close: SP '{slug}' não encontrado\n{avisos}"),
            1,
        );
    };
    if kid.parent.is_empty() {
        return (
            format!("{slug}: sem mãe, nada a encadear\n"),
            String::new(),
            0,
        );
    }
    let mut out = String::new();
    let next = proximos(&sps, kid);
    if !next.is_empty() {
        let por_slug: std::collections::HashMap<&str, &Sp> =
            sps.iter().map(|s| (s.slug.as_str(), s)).collect();
        for n in &next {
            match por_slug.get(n.as_str()) {
                Some(sp) => match claim(sp) {
                    Ok(dst) => out.push_str(&format!("PRÓXIMO: {n} → Doing ({})\n", dst.display())),
                    Err(e) => out.push_str(&format!("PRÓXIMO: {n} não reclamado: {e}\n")),
                },
                None => out.push_str(&format!("PRÓXIMO: {n} desapareceu\n")),
            }
        }
    } else if fechar_mae(&sps, kid) {
        out.push_str(&format!(
            "FECHAR MÃE: {} (todos os filhos Done)\n",
            kid.parent
        ));
    } else {
        out.push_str(&format!(
            "SEGUINTE: nenhum filho elegível de {} (os restantes dependem de SPs por fechar)\n",
            kid.parent
        ));
    }
    out.push_str(&avisos);
    for a in validate_programa(&sps) {
        out.push_str(&format!("aviso: {a}\n"));
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sp(slug: &str, status: &str, parent: &str, deps: &[&str]) -> Sp {
        Sp {
            slug: slug.into(),
            status: status.into(),
            priority: "P3".into(),
            created: None,
            project: "kaizenflow".into(),
            warning: String::new(),
            origin: String::new(),
            parent: parent.into(),
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
            kind: String::new(),
            path: PathBuf::from(format!("/tmp/sp/{status}/{slug}.md")),
        }
    }

    #[test]
    fn cadeia_linear_proximo_unico() {
        let sps = vec![
            sp("A", "Done", "P", &[]),
            sp("B", "TODO", "P", &["A"]),
            sp("C", "TODO", "P", &["B"]),
        ];
        let a = &sps[0];
        assert_eq!(proximos(&sps, a), vec!["B".to_string()]);
    }

    #[test]
    fn join_so_elegivel_com_dois_antecessores() {
        let sps = vec![
            sp("A", "Done", "P", &[]),
            sp("B", "Done", "P", &[]),
            sp("C", "TODO", "P", &["A", "B"]),
        ];
        assert_eq!(proximos(&sps, &sps[1]), vec!["C".to_string()]);
        let sps2 = vec![
            sp("A", "Done", "P", &[]),
            sp("B", "TODO", "P", &[]),
            sp("C", "TODO", "P", &["A", "B"]),
        ];
        assert!(!proximos(&sps2, &sps2[0]).contains(&"C".to_string()));
    }

    #[test]
    fn ciclo_detectado() {
        let sps = vec![sp("A", "TODO", "P", &["B"]), sp("B", "TODO", "P", &["A"])];
        assert!(ciclo(&sps, "P").is_some());
    }

    #[test]
    fn ultimo_child_fecha_mae() {
        let sps = vec![sp("A", "Done", "P", &[]), sp("B", "Done", "P", &["A"])];
        assert!(fechar_mae(&sps, &sps[1]));
        let sps2 = vec![sp("A", "Done", "P", &[]), sp("B", "TODO", "P", &["A"])];
        assert!(!fechar_mae(&sps2, &sps2[0]));
    }

    #[test]
    fn validate_programa_aponta_ciclo_e_inexistente() {
        let mut a = sp("P", "TODO", "P", &["X"]);
        a.kind = "program".into();
        let sps = vec![
            a,
            sp("B", "TODO", "P", &["C"]),
            sp("C", "TODO", "P", &["B"]),
        ];
        let avisos = validate_programa(&sps);
        assert!(avisos.iter().any(|w| w.contains("inexistente 'X'")));
        assert!(avisos.iter().any(|w| w.contains("ciclo")));
    }

    #[test]
    fn claim_recusa_sp_nao_todo() {
        let sp = sp("A", "Doing", "P", &[]);
        assert!(claim(&sp).is_err());
    }

    #[test]
    fn relocate_relativo_nao_duplica_prefixo() {
        // Regressão: `git -C <pai> mv <src relativo ao cwd>` duplicava o prefixo e falhava.
        use std::sync::{Mutex, OnceLock};
        static GUARD: OnceLock<Mutex<()>> = OnceLock::new();
        let _g = GUARD.get_or_init(|| Mutex::new(())).lock().unwrap();

        let tmp = std::env::temp_dir().join(format!("kf-relocate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("sp/TODO")).unwrap();
        std::fs::create_dir_all(tmp.join("sp/Doing")).unwrap();
        std::fs::write(tmp.join("sp/TODO/A.md"), b"x").unwrap();
        let cmds: Vec<Vec<&str>> = vec![
            vec!["init"],
            vec!["add", "-A"],
            vec![
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "commit",
                "-qm",
                "i",
            ],
        ];
        for a in cmds {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&tmp)
                .args(a)
                .output()
                .unwrap();
        }

        let r = {
            let _g = kf_test::env_guard::lock();
            let _cwd = kf_test::env_guard::CwdGuard::new(&tmp);
            relocate(Path::new("sp/TODO/A.md"), Path::new("sp/Doing/A.md"))
        };

        assert!(r.is_ok(), "relocate falhou: {r:?}");
        assert!(!tmp.join("sp/TODO/A.md").exists());
        assert!(tmp.join("sp/Doing/A.md").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
