use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cli;
use crate::cmd::links_check;
use crate::cmd::wt_curator::{self, Linha};
use crate::time;

use super::hooks::hooks_rc;
use super::scripts::{scripts_lidos, sem_teste, subprocess_direto};
use super::{res, run_kf, Res, FALHA_LINKS, R};

fn contexto(raiz: &Path) -> R<Res> {
    let Some((_, stdout, _)) = run_kf(
        &["context-budget".into()],
        Some(("KF_BUDGET_ROOT", &raiz.to_string_lossy())),
    ) else {
        return Ok(res(
            "contexto",
            "aviso",
            "kf ausente; contexto por medir",
            vec![],
            0,
        ));
    };
    let total = stdout
        .lines()
        .filter_map(|l| {
            if !l.starts_with("TOTAL") {
                return None;
            }
            let partes: Vec<&str> = l.split('|').collect();
            partes
                .get(1)
                .map(|v| v.trim())
                .filter(|v| cli::e_inteiro(v))
                .and_then(|v| v.parse::<i64>().ok())
        })
        .next()
        .unwrap_or(0);
    let falhas: Vec<String> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("FALHA: ").map(String::from))
        .collect();
    let limite = stdout
        .lines()
        .filter(|l| l.starts_with("TOTAL"))
        .find_map(|l| l.rsplit("limite ").next()?.trim().parse::<i64>().ok())
        .unwrap_or_default();
    let resumo = format!("{total}/{limite} B");
    if falhas.is_empty() {
        Ok(res("contexto", "ok", &resumo, vec![], 0))
    } else {
        Ok(res("contexto", "falha", &resumo, falhas, 0))
    }
}

fn guard(_raiz: &Path) -> R<Res> {
    let Some((rc, stdout, _)) = run_kf(&["guard".into(), "audit".into()], None) else {
        return Ok(res(
            "guard",
            "aviso",
            "kf ausente; guard por medir",
            vec![],
            0,
        ));
    };
    let falhas: Vec<String> = stdout
        .lines()
        .filter(|l| l.starts_with("FAIL"))
        .map(|l| l.get(5..).unwrap_or("").trim().to_string())
        .collect();
    if rc != 0 && falhas.is_empty() {
        return Ok(res(
            "guard",
            "aviso",
            "kf guard audit sem saída válida",
            vec![],
            0,
        ));
    }
    if !falhas.is_empty() {
        return Ok(res(
            "guard",
            "falha",
            &format!("{} brechas", falhas.len()),
            falhas,
            0,
        ));
    }
    Ok(res("guard", "ok", "sem brechas", vec![], 0))
}

pub(super) fn links_partidos(raiz: &Path) -> Vec<links_check::Partido> {
    let Some((rc, stdout, stderr)) = run_kf(
        &[
            "links-check".into(),
            "--root".into(),
            raiz.to_string_lossy().into_owned(),
            "--json".into(),
        ],
        None,
    ) else {
        return links_check::links_partidos(raiz);
    };
    if rc != 0 {
        eprintln!(
            "health: kf links-check rc {rc}, a usar o caminho Python: {}",
            stderr.trim()
        );
        return links_check::links_partidos(raiz);
    }
    match serde_json::from_str::<Value>(stdout.trim()) {
        Ok(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| {
                Some((
                    v[0].as_str()?.to_string(),
                    v[1].as_str()?.to_string(),
                    v[2].as_str().map(String::from),
                ))
            })
            .collect(),
        _ => {
            eprintln!("health: kf links-check devolveu saída inválida, a usar o caminho Python");
            links_check::links_partidos(raiz)
        }
    }
}

fn links(raiz: &Path) -> R<Res> {
    if let Some(m) = FALHA_LINKS.with(|f| f.borrow().clone()) {
        return Err(m);
    }
    let quebrados = links_partidos(raiz);
    if quebrados.is_empty() {
        return Ok(res("links", "ok", "0 partidos", vec![], 0));
    }
    let triviais = quebrados.iter().filter(|(_, _, c)| c.is_some()).count();
    let det: Vec<String> = quebrados
        .iter()
        .take(30)
        .map(|(f, a, c)| match c {
            Some(c) => format!("{f}: [[{a}]] → [[{c}]]"),
            None => format!("{f}: [[{a}]]"),
        })
        .collect();
    Ok(res(
        "links",
        "aviso",
        &format!("{} partidos ({triviais} triviais)", quebrados.len()),
        det,
        triviais as i64,
    ))
}

fn dias_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn data_iso(valor: &str) -> Option<i64> {
    let s: String = valor.chars().take(10).collect();
    let partes: Vec<&str> = s.split('-').collect();
    if partes.len() != 3 {
        return None;
    }
    let digito = |p: &str, n: usize| p.len() == n && p.bytes().all(|b| b.is_ascii_digit());
    if !digito(partes[0], 4) || !digito(partes[1], 2) || !digito(partes[2], 2) {
        return None;
    }
    let (y, m, d) = (
        partes[0].parse::<i64>().ok()?,
        partes[1].parse::<i64>().ok()?,
        partes[2].parse::<i64>().ok()?,
    );
    if !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let bissexto = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if bissexto => 29,
        _ => 28,
    };
    if d > max {
        return None;
    }
    Some(dias_civil(y, m, d))
}

struct SpRow {
    slug: String,
    status: String,
    path: PathBuf,
}

fn sps_rows(raiz: &Path) -> Vec<SpRow> {
    let Some((rc, stdout, _)) = run_kf(
        &[
            "config".into(),
            "sp_root".into(),
            "--repo".into(),
            raiz.to_string_lossy().into_owned(),
        ],
        None,
    ) else {
        return Vec::new();
    };
    if rc != 0 {
        return Vec::new();
    }
    let v: Value = serde_json::from_str(stdout.trim()).unwrap_or_default();
    let Some(root_str) = v["valor"].as_str() else {
        return Vec::new();
    };
    let p = Path::new(root_str);
    let sp_root = if p.is_absolute() {
        p.to_path_buf()
    } else {
        raiz.join(p)
    };
    let Some((rc, stdout, _)) = run_kf(
        &[
            "sp-list".into(),
            "--json".into(),
            "--root".into(),
            sp_root.to_string_lossy().into_owned(),
        ],
        None,
    ) else {
        return Vec::new();
    };
    if rc != 0 {
        return Vec::new();
    }
    let v: Value = serde_json::from_str(stdout.trim()).unwrap_or_default();
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|r| {
            Some(SpRow {
                slug: r["slug"].as_str()?.to_string(),
                status: r["status"].as_str()?.to_string(),
                path: PathBuf::from(r["path"].as_str()?),
            })
        })
        .collect()
}

fn frontmatter(caminho: &Path) -> Option<Value> {
    let (rc, stdout, _) = run_kf(
        &[
            "engine".into(),
            "frontmatter".into(),
            "--file".into(),
            caminho.to_string_lossy().into_owned(),
            "--json".into(),
        ],
        None,
    )?;
    if rc != 0 {
        return None;
    }
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    v["valor"].as_object().cloned().map(Value::Object)
}

fn stopped_sps(raiz: &Path, dias: i64) -> R<Res> {
    let hoje = time::agora().div_euclid(86_400);
    let mut parados = Vec::new();
    for sp in sps_rows(raiz) {
        if sp.status != "Doing" {
            continue;
        }
        let Some(fm) = frontmatter(&sp.path) else {
            continue;
        };
        let valor = fm
            .get("updated")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| fm.get("created").and_then(Value::as_str));
        let Some(d) = valor.and_then(data_iso) else {
            continue;
        };
        let idade = hoje - d;
        if idade > dias {
            parados.push(format!("{}: Doing há {} dias", sp.slug, idade));
        }
    }
    if parados.is_empty() {
        Ok(res(
            "sps",
            "ok",
            &format!("0 parados >{dias} dias"),
            vec![],
            0,
        ))
    } else {
        Ok(res(
            "sps",
            "aviso",
            &format!("{} parados >{dias} dias", parados.len()),
            parados,
            0,
        ))
    }
}

fn worktrees(raiz: &Path, dias: i64) -> R<Res> {
    let linhas = match wt_curator::inventario(raiz, None, dias) {
        Ok(l) => l,
        Err(e) => {
            return Ok(res(
                "worktrees",
                "aviso",
                &format!("indisponível ({e})"),
                vec![],
                0,
            ))
        }
    };
    let limpar: Vec<&Linha> = linhas.iter().filter(|l| l.acao == "limpar").collect();
    let rever: Vec<&Linha> = linhas.iter().filter(|l| l.acao == "rever").collect();
    let det: Vec<String> = limpar
        .iter()
        .chain(rever.iter())
        .map(|l| format!("{} {} — {}", l.classe, l.slug, l.motivo))
        .collect();
    if !limpar.is_empty() {
        Ok(res(
            "worktrees",
            "aviso",
            &format!("{} a limpar, {} a rever", limpar.len(), rever.len()),
            det,
            limpar.len() as i64,
        ))
    } else if !rever.is_empty() {
        Ok(res(
            "worktrees",
            "aviso",
            &format!("0 a limpar, {} a rever", rever.len()),
            det,
            0,
        ))
    } else {
        Ok(res("worktrees", "ok", "0 a limpar", vec![], 0))
    }
}

const INODE_LIMIT_PCT: u64 = 80;

fn inode_usage_pct(path: &Path) -> Option<u64> {
    let c = std::ffi::CString::new(path.to_str()?).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let total = st.f_files as u64;
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(st.f_ffree as u64);
    Some(used * 100 / total)
}

fn inodes_with(path: &Path, usage: Option<u64>, limit: u64) -> Res {
    match usage {
        None => res("inodes", "ok", "sem limite de inodes", vec![], 0),
        Some(p) if p >= limit => res(
            "inodes",
            "aviso",
            &format!("{} a {p}% dos inodes (limite {limit}%)", path.display()),
            vec![format!("df -i {}", path.display())],
            0,
        ),
        Some(p) => res(
            "inodes",
            "ok",
            &format!("{} a {p}%", path.display()),
            vec![],
            0,
        ),
    }
}

fn inodes() -> R<Res> {
    let tmp = std::env::temp_dir();
    Ok(inodes_with(&tmp, inode_usage_pct(&tmp), INODE_LIMIT_PCT))
}

pub(super) fn verificar(raiz: &Path, dias: i64) -> Vec<Res> {
    let passo = |nome_fn: &str, r: R<Res>| match r {
        Ok(res) => res,
        Err(e) => res(nome_fn, "aviso", &format!("erro: {e}"), vec![], 0),
    };
    let sd = scripts_lidos(raiz);
    vec![
        passo("contexto", contexto(raiz)),
        passo("guard", guard(raiz)),
        passo("links", links(raiz)),
        passo("sps_parados", stopped_sps(raiz, dias)),
        passo("worktrees", worktrees(raiz, dias)),
        passo("inodes", inodes()),
        passo("sem_teste", sem_teste(&sd)),
        passo("hooks_rc", hooks_rc(raiz)),
        passo("subprocess_direto", subprocess_direto(&sd)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::health::testutil::*;
    use crate::cmd::health::DIAS;
    use serde_json::json;
    use std::fs;
    use std::process::Command;

    fn dia_atras(dias: i64) -> String {
        time::iso_z(time::agora() - dias * 86_400)
            .chars()
            .take(10)
            .collect()
    }

    fn ordenar(mut v: Vec<links_check::Partido>) -> Vec<links_check::Partido> {
        v.sort();
        v
    }

    #[test]
    fn links_ok_e_codigo_ignorado() {
        let v = vault();
        kf_ausente();
        assert_eq!(links(v.path()).unwrap().nivel, "ok");
    }

    #[test]
    fn links_partido_e_trivial() {
        let v = vault();
        kf_ausente();
        fs::write(
            v.path().join("knowledge/infra/b.md"),
            "[[velho/caminho/nota]] [[nao-existe]]\n",
        )
        .unwrap();
        let r = links(v.path()).unwrap();
        assert_eq!(r.nivel, "aviso");
        assert_eq!(r.resumo, "2 partidos (1 triviais)");
        assert_eq!(r.corrigivel, 1);
    }

    #[test]
    fn verificar_isola_excecoes() {
        let v = vault();
        kf_ausente();
        FALHA_LINKS.with(|f| *f.borrow_mut() = Some("x".into()));
        let r = verificar(v.path(), DIAS);
        assert!(
            r.iter()
                .any(|r| r.resumo == "erro: x" && r.nivel == "aviso" && r.nome == "links"),
            "{r:?}"
        );
    }

    #[test]
    fn links_relativos_e_sufixo_resolvem() {
        let v = vault();
        kf_ausente();
        let k = v.path().join("knowledge/infra");
        fs::create_dir_all(k.join("livro")).unwrap();
        fs::write(k.join("livro/resumo.md"), "# r\n").unwrap();
        fs::write(
            k.join("livro/index.md"),
            "[[livro/resumo]] [[resumo]] [[../real/nota]] [[real/nota#sec]] | [[livro/resumo\\|r]] |\n",
        )
        .unwrap();
        assert_eq!(links(v.path()).unwrap().nivel, "ok");
        fs::write(k.join("c.md"), "[[outro/resumo]] [[../../nada]]\n").unwrap();
        assert!(links(v.path()).unwrap().resumo.starts_with("2 partidos"));
    }

    #[test]
    fn links_para_pastas_com_ponto_existentes() {
        let v = vault();
        kf_ausente();
        fs::create_dir_all(v.path().join(".claude/skills/x")).unwrap();
        fs::write(v.path().join(".claude/skills/x/SKILL.md"), "# x\n").unwrap();
        fs::write(
            v.path().join("knowledge/infra/d.md"),
            "[[.claude/skills/x/SKILL]]\n",
        )
        .unwrap();
        assert_eq!(links(v.path()).unwrap().nivel, "ok");
    }

    #[test]
    fn guard_falha_com_brechas() {
        let v = vault();
        kf_falso(vec![(
            vec!["guard".into(), "audit".into()],
            1,
            "ok   a x\nFAIL ssh-agent unset\n".into(),
            "".into(),
        )]);
        let r = guard(v.path()).unwrap();
        assert_eq!(r.nivel, "falha");
        assert_eq!(r.detalhe, vec!["ssh-agent unset".to_string()]);
    }

    #[test]
    fn guard_ok_sem_brechas() {
        let v = vault();
        kf_falso(vec![(
            vec!["guard".into(), "audit".into()],
            0,
            "ok   a x\n".into(),
            "".into(),
        )]);
        assert_eq!(guard(v.path()).unwrap().nivel, "ok");
    }

    fn sps_setup(v: &Path, sps: &[(&str, &str, i64)]) {
        let sp_root = v.join("knowledge/projects/p/sp");
        let rows: Vec<Value> = sps
            .iter()
            .map(|(slug, status, dias)| {
                let dir = sp_root.join(status);
                fs::create_dir_all(&dir).unwrap();
                let caminho = dir.join(format!("{slug}.md"));
                fs::write(
                    &caminho,
                    format!(
                        "---\nslug: {slug}\nstatus: {status}\nupdated: {}\n---\n",
                        dia_atras(*dias)
                    ),
                )
                .unwrap();
                json!({"slug": slug, "status": status, "path": caminho.to_string_lossy()})
            })
            .collect();
        let mut respostas = vec![(
            vec![
                "config".into(),
                "sp_root".into(),
                "--repo".into(),
                v.to_string_lossy().into_owned(),
            ],
            0,
            json!({"valor": "knowledge/projects/p/sp"}).to_string(),
            "".into(),
        )];
        respostas.push((
            vec![
                "sp-list".into(),
                "--json".into(),
                "--root".into(),
                sp_root.to_string_lossy().into_owned(),
            ],
            0,
            Value::Array(rows).to_string(),
            "".into(),
        ));
        for (slug, _, dias) in sps {
            let caminho = sp_root.join("Doing").join(format!("{slug}.md"));
            if !caminho.exists() {
                continue;
            }
            respostas.push((
                vec![
                    "engine".into(),
                    "frontmatter".into(),
                    "--file".into(),
                    caminho.to_string_lossy().into_owned(),
                    "--json".into(),
                ],
                0,
                json!({"valor": {"updated": dia_atras(*dias)}}).to_string(),
                "".into(),
            ));
        }
        kf_falso(respostas);
    }

    #[test]
    fn sps_parados_so_doing_velhos() {
        let v = vault();
        sps_setup(
            v.path(),
            &[
                ("velho", "Doing", 30),
                ("recente", "Doing", 1),
                ("feito", "Done", 40),
            ],
        );
        let r = stopped_sps(v.path(), 7).unwrap();
        assert_eq!(r.nivel, "aviso");
        assert_eq!(r.detalhe, vec!["velho: Doing há 30 dias".to_string()]);
    }

    #[test]
    fn sps_parados_ignora_frontmatter_ilegivel() {
        let v = vault();
        let sp_root = v.path().join("knowledge/projects/p/sp/Doing");
        fs::create_dir_all(&sp_root).unwrap();
        let caminho = sp_root.join("partido.md");
        fs::write(&caminho, b"\xff\xfe not utf8").unwrap();
        kf_falso(vec![
            (
                vec![
                    "config".into(),
                    "sp_root".into(),
                    "--repo".into(),
                    v.path().to_string_lossy().into_owned(),
                ],
                0,
                json!({"valor": "knowledge/projects/p/sp"}).to_string(),
                "".into(),
            ),
            (
                vec![
                    "sp-list".into(),
                    "--json".into(),
                    "--root".into(),
                    v.path()
                        .join("knowledge/projects/p/sp")
                        .to_string_lossy()
                        .into_owned(),
                ],
                0,
                json!([{"slug": "partido", "status": "Doing", "path": caminho.to_string_lossy()}])
                    .to_string(),
                "".into(),
            ),
            (
                vec![
                    "engine".into(),
                    "frontmatter".into(),
                    "--file".into(),
                    caminho.to_string_lossy().into_owned(),
                    "--json".into(),
                ],
                2,
                "".into(),
                "".into(),
            ),
        ]);
        assert_eq!(stopped_sps(v.path(), 7).unwrap().nivel, "ok");
    }

    fn vault_com_partidos(v: &Path) -> Vec<links_check::Partido> {
        fs::write(
            v.join("knowledge/infra/b.md"),
            "[[velho/caminho/nota]] [[nao-existe]]\n",
        )
        .unwrap();
        vec![
            ("knowledge/infra/b.md".into(), "nao-existe".into(), None),
            (
                "knowledge/infra/b.md".into(),
                "velho/caminho/nota".into(),
                Some("knowledge/infra/real/nota".into()),
            ),
        ]
    }

    #[test]
    fn links_delega_no_kf() {
        let v = vault();
        kf_falso(vec![(
            vec![
                "links-check".into(),
                "--root".into(),
                v.path().to_string_lossy().into_owned(),
                "--json".into(),
            ],
            0,
            "[[\"x.md\", \"alvo\", null], [\"y.md\", \"a/b\", \"c/b\"]]".into(),
            "".into(),
        )]);
        assert_eq!(
            links_partidos(v.path()),
            vec![
                ("x.md".into(), "alvo".into(), None),
                ("y.md".into(), "a/b".into(), Some("c/b".into())),
            ]
        );
    }

    #[test]
    fn links_sem_kf_cai_no_python() {
        let v = vault();
        kf_ausente();
        let esperado = ordenar(vault_com_partidos(v.path()));
        assert_eq!(ordenar(links_partidos(v.path())), esperado);
    }

    #[test]
    fn links_kf_falha_cai_no_python() {
        for (rc, saida) in [(2, ""), (0, "isto não é json"), (0, "{\"a\": 1}")] {
            let v = vault();
            let esperado = ordenar(vault_com_partidos(v.path()));
            kf_falso(vec![(
                vec![
                    "links-check".into(),
                    "--root".into(),
                    v.path().to_string_lossy().into_owned(),
                    "--json".into(),
                ],
                rc,
                saida.into(),
                "kf: comando desconhecido".into(),
            )]);
            assert_eq!(ordenar(links_partidos(v.path())), esperado);
        }
    }

    #[test]
    fn links_kf_real_tem_paridade_com_python() {
        let v = vault();
        let probe = Command::new("kf")
            .args(["links-check", "--root", &v.path().to_string_lossy()])
            .output();
        if probe.map(|o| !o.status.success()).unwrap_or(true) {
            return;
        }
        let esperado = {
            let mut e = vault_com_partidos(v.path());
            fs::create_dir_all(v.path().join("knowledge/infra/livro")).unwrap();
            fs::write(
                v.path().join("knowledge/infra/livro/i.md"),
                "[[../real/nota]] [[x/nota]] [[{p}]]\n",
            )
            .unwrap();
            e.push((
                "knowledge/infra/livro/i.md".into(),
                "x/nota".into(),
                Some("knowledge/infra/real/nota".into()),
            ));
            e
        };
        assert_eq!(ordenar(links_partidos(v.path())), ordenar(esperado.clone()));
        assert_eq!(
            ordenar(links_check::links_partidos(v.path())),
            ordenar(esperado)
        );
    }

    #[test]
    fn verificar_resultados_na_ordem() {
        let v = vault();
        kf_ausente();
        let r = verificar(v.path(), DIAS);
        let nomes: Vec<&str> = r.iter().map(|r| r.nome.as_str()).collect();
        assert_eq!(
            nomes,
            vec![
                "contexto",
                "guard",
                "links",
                "sps",
                "worktrees",
                "inodes",
                "sem-teste",
                "hooks-rc",
                "subprocess"
            ]
        );
    }

    #[test]
    fn inodes_warns_at_threshold() {
        let p = Path::new("/tmp");
        assert_eq!(inodes_with(p, Some(79), 80).nivel, "ok");
        assert_eq!(inodes_with(p, Some(80), 80).nivel, "aviso");
        assert_eq!(inodes_with(p, Some(100), 80).nivel, "aviso");
        assert_eq!(inodes_with(p, None, 80).nivel, "ok");
    }

    #[test]
    fn inode_usage_reads_real_fs() {
        let p = inode_usage_pct(Path::new("/"));
        assert!(p.is_none_or(|v| v <= 100));
    }
}
