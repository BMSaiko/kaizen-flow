//! `kf sp-metricas`: porte de `core/scripts/sp-metricas.py` (linha de métricas por SP fechado e modo `--reflect`).
//!
//! `registar` acrescenta a linha do SP no 1º ancestral com `knowledge/infra/reports` (dedup pelo slug);
//! `--reflect` lê a tabela do 1.º ancestral com `knowledge/infra/reports` (defeito: cwd) e imprime custo/mediana.

use crate::pytext::{splitlines, strip};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const REL: &str = "knowledge/infra/reports/sp-metricas.md";

pub const PHASE_WAIVER: &str = "## Dispensa de fases";

pub const HEADER: &str = "# Métricas por SP\n\n| data | projeto | slug | horas | custo USD | reflects | gates à 1ª | horas por fase |\n|---|---|---|---|---|---|---|---|\n";

pub const DOC: &str = "Regista uma linha por SP fechado.\n\nDestino: knowledge/infra/reports/sp-metricas.md do vault que contém o SP; SP central: `reportsRoot` do kaizen.config.json da pasta de dados, senão reports/sp-metricas.md nessa pasta.\n\nColunas: data | projeto | slug | horas (created→fecho) | custo USD | reflects | gates à 1ª | horas por fase (journal do SP, n/d sem journal).\nCusto: transcripts do Claude; cada resposta conta para o último SP citado pelo user ou por uma chamada de ferramenta (n/d sem transcripts).\nReflects: linhas «reflect» do SP. Gates à 1ª: `gates_tentativas` no frontmatter (1 = sim, mais = não, senão n/d).\nChamado por kf sp-move ao fechar.\n\nUso: kf sp-metricas <ficheiro-sp-em-Done>\n     kf sp-metricas --reflect <ficheiro-sp|slug>  (custo do SP, mediana dos anteriores, aviso a 2x)\n     kf sp-metricas --excecoes  (SPs fechados com --sem-fases e percentagem sobre os Done)\n     kf sp-metricas --reprocessar <AAAA-MM-DD>  (recalcula custo, gates e fases dos Done desde a data)\nrc: 0 ok, 2 erro de uso\n";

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

fn parse_dt(valor: &str) -> Result<Option<Timestamp>, Erro> {
    if valor.is_empty() {
        return Ok(None);
    }
    let v = valor.replace('Z', "+00:00");
    if let Ok(t) = v.parse::<Timestamp>() {
        return Ok(Some(t));
    }
    let utc = |dt: DateTime| dt.to_zoned(TimeZone::UTC).map(|z| z.timestamp());
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
    ] {
        if let Ok(dt) = DateTime::strptime(fmt, &v) {
            return utc(dt).map(Some).map_err(|e| e.to_string());
        }
    }
    if let Ok(d) = Date::strptime("%Y-%m-%d", &v) {
        return utc(d.at(0, 0, 0, 0)).map(Some).map_err(|e| e.to_string());
    }
    Err(format!("Invalid isoformat string: {valor:?}"))
}

fn fase_horas(slug: &str) -> String {
    let Ok(root) = std::env::current_dir() else {
        return "n/d".to_string();
    };
    let Some(text) = crate::sp_timings::journal_text(&root, slug) else {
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
    agora: Timestamp,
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
        Some(ini) => format!(
            "{:.1}",
            fim.duration_since(ini).as_millis() as f64 / 3_600_000.0
        ),
        None => "n/d".to_string(),
    };
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?im)^\s*[-*|].*\breflect\b").unwrap());
    let reflects = re.find_iter(&texto).count();
    let gates = match fm
        .get("gates_tentativas")
        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
        .unwrap_or_default()
        .parse::<u32>()
    {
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
    let custo = custos
        .get(&slug)
        .map_or_else(|| "n/d".to_string(), |c| format!("{c:.2}"));
    Ok(format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
        fim.strftime("%Y-%m-%d"),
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
    agora: Timestamp,
) -> Result<PathBuf, Erro> {
    let resolvido = std::fs::canonicalize(sp_path).unwrap_or_else(|_| {
        if sp_path.is_absolute() {
            sp_path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(sp_path)
        }
    });
    let dest = tabela_reflect(&resolvido);
    let row = linha(sp_path, custos, project, agora)?;
    let existing = if dest.exists() {
        std::fs::read_to_string(&dest).map_err(|e| e.to_string())?
    } else {
        HEADER.to_string()
    };
    let celula = row.split('|').nth(3).unwrap_or("").trim();
    if existing.contains(&format!("| {celula} |")) {
        return Ok(dest);
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&dest, existing + &row).map_err(|e| e.to_string())?;
    Ok(dest)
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
    } else if custos.contains_key(&stem) || table_text.contains(&format!("| {stem} |")) {
        stem
    } else {
        stem_slug(&stem)
    };
    let cost = custos.get(&slug).copied();
    let mut prev = custos_anteriores(table_text, &slug);
    prev.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Ok(linhas_reflect(&slug, cost, &prev))
}

fn reports_ancestor(from: &Path) -> Option<&Path> {
    from.ancestors()
        .find(|b| b.join("knowledge").join("infra").join("reports").is_dir())
}

pub(crate) fn configured_reports_root() -> Option<PathBuf> {
    let sp_root = crate::sp_resolve::sp_root();
    let data = sp_root.parent().unwrap_or(&sp_root);
    kf_config::ler(data)
        .get("reportsRoot")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .filter(|p| reports_ancestor(p) == Some(p.as_path()))
}

fn tabela_reflect(desde: &Path) -> PathBuf {
    if let Some(base) = reports_ancestor(desde) {
        return base.join(REL);
    }
    let sp_root = crate::sp_resolve::sp_root();
    let data = sp_root.parent().unwrap_or(&sp_root);
    match configured_reports_root() {
        Some(root) => root.join(REL),
        None => data.join("reports").join("sp-metricas.md"),
    }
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

fn cells(row: &str) -> Vec<String> {
    let row = strip(row);
    if !row.starts_with('|') {
        return vec![];
    }
    row.trim_matches('|')
        .split('|')
        .map(|c| strip(c).to_string())
        .collect()
}

fn merge_row(old: &[String], new: &[String]) -> String {
    let mut merged = old.to_vec();
    merged.resize(new.len(), "n/d".to_string());
    for i in [4, 6, 7] {
        if new[i] != "n/d" {
            merged[i] = new[i].clone();
        }
    }
    if merged[4] == "0.00" {
        merged[4] = new[4].clone();
    }
    format!("| {} |", merged.join(" | "))
}

fn reprocess(since: &str) -> Result<String, Erro> {
    let since =
        Date::strptime("%Y-%m-%d", since).map_err(|e| format!("invalid date {since:?}: {e}"))?;
    let table = tabela_reflect(&std::env::current_dir().map_err(|e| e.to_string())?);
    let text = std::fs::read_to_string(&table).map_err(|e| format!("{}: {e}", table.display()))?;
    let mut lines: Vec<String> = splitlines(&text)
        .into_iter()
        .map(|l| l.to_string())
        .collect();
    if let Some(header) = lines.iter().position(|l| l.starts_with("| data |")) {
        let head: Vec<String> = HEADER.lines().skip(2).map(str::to_string).collect();
        lines.splice(header..(header + 2).min(lines.len()), head);
    }
    let listed: Vec<String> = lines
        .iter()
        .filter_map(|l| cells(l).get(2).cloned())
        .collect();
    let custos = crate::sp_cost::costs(&listed)?;
    let mut done: Vec<_> = crate::sp_resolve::central_sps()
        .into_iter()
        .filter(|s| s.status == "Done")
        .collect();
    done.sort_by(|a, b| a.slug.cmp(&b.slug));
    let mut count = 0;
    for sp in done {
        let row = linha(&sp.path, &custos, None, Timestamp::now())?;
        let new = cells(&row);
        let Ok(date) = Date::strptime("%Y-%m-%d", &new[0]) else {
            continue;
        };
        if date < since {
            continue;
        }
        count += 1;
        match lines.iter().position(|l| cells(l).get(2) == Some(&new[2])) {
            Some(i) => lines[i] = merge_row(&cells(&lines[i]), &new),
            None => lines.push(strip(&row).to_string()),
        }
    }
    for line in &mut lines {
        let old = cells(line);
        let recent = old
            .first()
            .and_then(|d| Date::strptime("%Y-%m-%d", d).ok())
            .is_some_and(|d| d >= since);
        if recent && old.len() >= 7 {
            let mut new = old.clone();
            new.resize(8, "n/d".to_string());
            new[4] = custos
                .get(&old[2])
                .map_or_else(|| "n/d".to_string(), |c| format!("{c:.2}"));
            new[7] = fase_horas(&old[2]);
            *line = merge_row(&old, &new);
        }
    }
    std::fs::write(&table, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(format!("reprocessed: {count} SPs in {}\n", table.display()))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    if args.len() == 2 && args[0] == "--reflect" {
        let tabela = tabela_reflect(&std::env::current_dir().unwrap_or_default());
        let text = std::fs::read_to_string(&tabela).unwrap_or_default();
        let stem = Path::new(&args[1])
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned());
        let custos = crate::sp_cost::costs(stem.as_slice());
        return match custos.and_then(|c| reflect(&args[1], &c, &text)) {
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
    if args.len() == 2 && args[0] == "--reprocessar" {
        return match reprocess(&args[1]) {
            Ok(out) => (out, String::new(), 0),
            Err(e) => (String::new(), e, 1),
        };
    }
    if args.len() != 1 || args[0].starts_with("--") {
        return (format!("{DOC}\n"), String::new(), 2);
    }
    let agora = Timestamp::now();
    let sp = Path::new(&args[0]);
    let slug = std::fs::read_to_string(sp)
        .ok()
        .map(|t| campo(&kf_engine::frontmatter(&t), "slug"));
    let custos = match crate::sp_cost::costs(slug.as_slice()) {
        Ok(c) => c,
        Err(e) => return (String::new(), e, 1),
    };
    match registar(sp, &custos, None, agora) {
        Ok(dest) => (format!("métricas: {}\n", dest.display()), String::new(), 0),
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
        assert!(tabela_reflect(&sem).ends_with("sp-metricas.md"));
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
