//! `kf sp-metricas`: porte de `core/scripts/sp-metricas.py` (linha de métricas por SP fechado e modo `--reflect`).
//!
//! `registar` acrescenta a linha do SP no 1º ancestral com `knowledge/infra/reports` (dedup pelo slug);
//! `--reflect` lê a tabela do 1.º ancestral com `knowledge/infra/reports` (defeito: cwd) e imprime custo/mediana. O custo é sempre vazio (sem `claude-usage.py`).

use crate::pytext::{splitlines, strip};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const REL: &str = "knowledge/infra/reports/sp-metricas.md";

pub const PHASE_WAIVER: &str = "## Dispensa de fases";

pub const HEADER: &str = "# Métricas por SP\n\n| data | projeto | slug | horas | custo USD | reflects | gates à 1ª | horas por fase |\n|---|---|---|---|---|---|---|---|\n";

pub const DOC: &str = "Regista uma linha por SP fechado em knowledge/infra/reports/sp-metricas.md.\n\nColunas: data | projeto | slug | horas (created→fecho) | custo USD | reflects | gates à 1ª | horas por fase (journal do SP, n/d sem journal).\nCusto: soma das sessões `/michi <SP>` do claude-usage (0.00 se não houver transcripts).\nReflects: linhas «reflect» do SP. Gates à 1ª: `gates_tentativas` no frontmatter (1 = sim, mais = não, senão n/d).\nChamado por kf sp-move ao fechar; sem a pasta de relatórios é no-op.\n\nUso: kf sp-metricas <ficheiro-sp-em-Done>\n     kf sp-metricas --reflect <ficheiro-sp|slug>  (custo do SP, mediana dos anteriores, aviso a 2x)\n     kf sp-metricas --excecoes  (SPs fechados com --sem-fases e percentagem sobre os Done)\nrc: 0 ok, 2 erro de uso\n";

type Erro = String;

fn campo(fm: &serde_json::Map<String, serde_json::Value>, chave: &str) -> String {
    fm.get(chave)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn stem_slug(stem: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"-\d{4}-\d{2}-\d{2}$").unwrap())
        .replace(stem, "")
        .to_string()
}

fn parse_dt(valor: &str) -> Result<Option<DateTime<Utc>>, Erro> {
    if valor.is_empty() {
        return Ok(None);
    }
    let v = valor.replace('Z', "+00:00");
    if let Ok(dt) = DateTime::parse_from_rfc3339(&v) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&v, fmt) {
            return Ok(Some(dt.and_utc()));
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(&v, "%Y-%m-%d") {
        return Ok(Some(d.and_hms_opt(0, 0, 0).unwrap().and_utc()));
    }
    Err(format!("Invalid isoformat string: {valor:?}"))
}

fn fase_horas(slug: &str) -> String {
    let Ok(root) = std::env::current_dir() else {
        return "n/d".to_string();
    };
    let journal = crate::sp_journal::paths(&root, slug).1;
    let Ok(text) = std::fs::read_to_string(journal) else {
        return "n/d".to_string();
    };
    let mut fases: Vec<(String, f64)> = crate::sp_timings::hours_by_phase(&text)
        .into_iter()
        .collect();
    fases.sort_by(|a, b| b.1.total_cmp(&a.1));
    if fases.is_empty() {
        return "n/d".to_string();
    }
    fases
        .iter()
        .map(|(f, h)| format!("{f} {h:.1}h"))
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn linha(
    sp_path: &Path,
    custos: &HashMap<String, f64>,
    project: Option<&str>,
    agora: DateTime<Utc>,
) -> Result<String, Erro> {
    let texto = std::fs::read_to_string(sp_path).map_err(|e| e.to_string())?;
    let fm = kf_engine::frontmatter(&texto);
    let stem = sp_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let slug_fm = campo(&fm, "slug");
    let slug = if slug_fm.is_empty() {
        stem_slug(&stem)
    } else {
        slug_fm
    };
    let fim = match parse_dt(&campo(&fm, "updated"))? {
        Some(dt) => dt,
        None => agora,
    };
    let ini = parse_dt(&campo(&fm, "created"))?;
    let horas = match ini {
        Some(ini) => format!("{:.1}", (fim - ini).num_milliseconds() as f64 / 3_600_000.0),
        None => "n/d".to_string(),
    };
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?im)^\s*[-*|].*\breflect\b").unwrap());
    let reflects = re.find_iter(&texto).count();
    let gates = match campo(&fm, "gates_tentativas").parse::<u32>() {
        Ok(1) => "sim",
        Ok(n) if n > 1 => "não",
        _ => "n/d",
    };
    let fases = fase_horas(&slug);
    let proj = match project {
        Some(p) => p.to_string(),
        None => match fm.get("project") {
            Some(v) => v.as_str().unwrap_or("").to_string(),
            None => "?".to_string(),
        },
    };
    let custo = custos.get(&slug).copied().unwrap_or(0.0);
    Ok(format!(
        "| {} | {} | {} | {} | {:.2} | {} | {} | {} |\n",
        fim.format("%Y-%m-%d"),
        proj,
        slug,
        horas,
        custo,
        reflects,
        gates,
        fases
    ))
}

pub fn registar(
    sp_path: &Path,
    custos: &HashMap<String, f64>,
    project: Option<&str>,
    agora: DateTime<Utc>,
) -> Result<Option<PathBuf>, Erro> {
    let resolvido = std::fs::canonicalize(sp_path).unwrap_or_else(|_| {
        if sp_path.is_absolute() {
            sp_path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(sp_path)
        }
    });
    let base = resolvido
        .ancestors()
        .find(|b| b.join("knowledge").join("infra").join("reports").is_dir());
    let Some(base) = base else {
        return Ok(None);
    };
    let dest = base.join(REL);
    let row = linha(sp_path, custos, project, agora)?;
    let existing = if dest.exists() {
        std::fs::read_to_string(&dest).map_err(|e| e.to_string())?
    } else {
        HEADER.to_string()
    };
    let celula = row.split('|').nth(3).unwrap_or("").trim();
    if existing.contains(&format!("| {celula} |")) {
        return Ok(Some(dest));
    }
    std::fs::write(&dest, existing + &row).map_err(|e| e.to_string())?;
    Ok(Some(dest))
}

pub(crate) fn custos_anteriores(table_text: &str, slug: &str) -> Vec<f64> {
    let mut out = vec![];
    for row in splitlines(table_text) {
        let cells: Vec<String> = strip(row)
            .trim_matches('|')
            .split('|')
            .map(strip)
            .map(String::from)
            .collect();
        if cells.len() < 7 || cells[2] == slug {
            continue;
        }
        let Some(v) = crate::pyargs::py_float(&cells[4]) else {
            continue;
        };
        if v > 0.0 {
            out.push(v);
        }
    }
    out
}

pub(crate) fn mediana(mut valores: Vec<f64>) -> Option<f64> {
    if valores.is_empty() {
        return None;
    }
    valores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = valores.len();
    Some(if n % 2 == 1 {
        valores[n / 2]
    } else {
        (valores[n / 2 - 1] + valores[n / 2]) / 2.0
    })
}

pub(crate) fn linhas_reflect(slug: &str, cost: Option<f64>, prev: &[f64]) -> Vec<String> {
    let cost = cost.filter(|c| *c != 0.0);
    let mediana = mediana(prev.to_vec());
    let mediana = mediana.filter(|m| *m != 0.0);
    let mut out = vec![
        format!(
            "custo {slug}: {} (- = sem transcripts, não é zero)",
            cost.map(|c| format!("{c:.2} USD"))
                .unwrap_or_else(|| "-".to_string())
        ),
        match mediana {
            Some(m) => format!("mediana dos anteriores: {m:.2} USD (n={})", prev.len()),
            None => "mediana dos anteriores: -".to_string(),
        },
    ];
    if let (Some(c), Some(m)) = (cost, mediana) {
        if c >= 2.0 * m {
            out.push(format!(
                "AVISO: custo {c:.2} >= 2x a mediana {m:.2}; registar como fricção"
            ));
        }
    }
    out
}

fn reflect(
    sp_arg: &str,
    custos: &HashMap<String, f64>,
    table_text: &str,
) -> Result<Vec<String>, Erro> {
    let p = Path::new(sp_arg);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let slug = if p.is_file() {
        let texto = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        let fm = kf_engine::frontmatter(&texto);
        let slug_fm = campo(&fm, "slug");
        if slug_fm.is_empty() {
            stem_slug(&stem)
        } else {
            slug_fm
        }
    } else {
        stem_slug(&stem)
    };
    let cost = custos.get(&slug).copied();
    let mut prev = custos_anteriores(table_text, &slug);
    prev.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Ok(linhas_reflect(&slug, cost, &prev))
}

fn tabela_reflect(desde: &Path) -> PathBuf {
    desde
        .ancestors()
        .find(|b| b.join("knowledge").join("infra").join("reports").is_dir())
        .unwrap_or(desde)
        .join(REL)
}

/// `kf sp-metricas ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("sp-metricas", args, run_inner(args))
}

fn exceptions(sps: &[crate::sp_list::Sp]) -> String {
    let done: Vec<_> = sps.iter().filter(|s| s.status == "Done").collect();
    let waived: Vec<&str> = done
        .iter()
        .filter(|s| {
            std::fs::read_to_string(&s.path)
                .is_ok_and(|t| t.lines().any(|l| l.trim_end() == PHASE_WAIVER))
        })
        .map(|s| s.slug.as_str())
        .collect();
    let pct = 100.0 * waived.len() as f64 / done.len().max(1) as f64;
    let mut out = format!(
        "sem fases: {} de {} SPs Done ({pct:.1}%)\n",
        waived.len(),
        done.len()
    );
    for slug in waived {
        out.push_str(&format!("  {slug}\n"));
    }
    out
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    if args.len() == 2 && args[0] == "--reflect" {
        let tabela = tabela_reflect(&std::env::current_dir().unwrap_or_default());
        let text = std::fs::read_to_string(&tabela).unwrap_or_default();
        return match reflect(&args[1], &HashMap::new(), &text) {
            Ok(lines) => (lines.join("\n") + "\n", String::new(), 0),
            Err(e) => (String::new(), e, 1),
        };
    }
    if args.len() == 1 && args[0] == "--excecoes" {
        return (
            exceptions(&crate::sp_resolve::central_sps()),
            String::new(),
            0,
        );
    }
    if args.len() != 1 {
        return (format!("{DOC}\n"), String::new(), 2);
    }
    let agora = Utc::now();
    match registar(Path::new(&args[0]), &HashMap::new(), None, agora) {
        Ok(Some(dest)) => (format!("métricas: {}\n", dest.display()), String::new(), 0),
        Ok(None) => (
            "métricas: sem pasta de relatórios, ignorado\n".to_string(),
            String::new(),
            0,
        ),
        Err(e) => (String::new(), e, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docstring_exato_do_py() {
        assert!(DOC.ends_with("rc: 0 ok, 2 erro de uso\n"));
        assert!(DOC.starts_with("Regista uma linha por SP fechado"));
    }

    #[test]
    fn tabela_reflect_procura_o_primeiro_ancestral_com_reports() {
        let raiz = kf_test::scratch(&format!("kf-metricas-tabela-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("knowledge/infra/reports")).unwrap();
        std::fs::create_dir_all(raiz.join("sub/profundo")).unwrap();
        assert_eq!(tabela_reflect(&raiz.join("sub/profundo")), raiz.join(REL));
        assert_eq!(tabela_reflect(&raiz), raiz.join(REL));
        let sem = kf_test::scratch(&format!("kf-metricas-tabela-sem-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sem);
        std::fs::create_dir_all(&sem).unwrap();
        assert_eq!(tabela_reflect(&sem), sem.join(REL));
        let _ = std::fs::remove_dir_all(&raiz);
        let _ = std::fs::remove_dir_all(&sem);
    }

    #[test]
    fn mediana_par_e_impar() {
        assert_eq!(mediana(vec![3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(mediana(vec![1.0, 3.0]), Some(2.0));
        assert_eq!(mediana(vec![]), None);
    }

    #[test]
    fn custos_anteriores_exclui_o_proprio_slug_e_nao_positivos() {
        let tabela = "| d | p | a | 1 | 1.00 | 1 | n/d |\n| d | p | b | 1 | 3.00 | 1 | n/d |\n| d | p | c | 1 | 0.00 | 1 | n/d |\n";
        assert_eq!(custos_anteriores(tabela, "c"), vec![1.0, 3.0]);
        assert_eq!(custos_anteriores(tabela, "a"), vec![3.0]);
    }

    #[test]
    fn reflect_avisa_a_2x_e_zero_e_traco() {
        let tabela = "| d | p | a | 1 | 1.00 | 1 | n/d |\n| d | p | b | 1 | 3.00 | 1 | n/d |\n";
        let out = linhas_reflect("novo", Some(4.0), &custos_anteriores(tabela, "novo"));
        assert_eq!(out.len(), 3);
        assert!(out[2].starts_with("AVISO"));
        let out = linhas_reflect("novo", None, &custos_anteriores(tabela, "novo"));
        assert_eq!(out.len(), 2);
        assert!(out[0].starts_with("custo novo: -"));
        assert!(out[1].contains("2.00 USD (n=2)"));
        let out = linhas_reflect("novo", Some(0.0), &[]);
        assert!(out[0].starts_with("custo novo: -"));
    }
}
