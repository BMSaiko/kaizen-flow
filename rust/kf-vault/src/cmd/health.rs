//! `kf health [--detalhe] [--json] [--fix [--aplicar]] [--hook] [--refresh] [--dias N] [--repo DIR]`: health-check do vault.
//! Referência: `scripts/health.py`. Delegações via subprocesso `kf` (context-budget, guard audit, links-check, search status, engine frontmatter, sp-list).
//! `--hook` nunca falha: erro = silêncio e rc 0; refresca a cache em segundo plano.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use regex::Regex;
use serde_json::{json, Value};

use crate::cli;
use crate::cmd::links_check;
use crate::cmd::wt_curator::{self, Linha};
use crate::root::vault_root;
use crate::tempo;

type R<T> = Result<T, String>;
type Resposta = (Vec<String>, i32, String, String);

const DIAS: i64 = 7;
const CACHE_TTL: i64 = 600;
const LIMITE_B: i64 = 15 * 1024;
const SUBPROCESS_RE: &str = r"\bsubprocess\.(run|Popen|call|check_output|check_call)\b";
const SEM_TESTE_OK: [&str; 8] = [
    "android-scan.py",
    "check-readme-why-tokens.py",
    "check-why-tokens.py",
    "deploy-commit-hook.py",
    "fix-commit-author.py",
    "herdr-e2e-multiprojeto.py",
    "setup-git-author.py",
    "vault-reorg.py",
];
const HOOKS_BLOQUEIO_RC2: [&str; 5] = [
    "guard",
    "phase-guard",
    "sp-validate-hook",
    "guard-branch.js",
    "worktree-guard.js",
];
const HOOKS_BLOQUEIO_JSON: [&str; 4] = [
    "ask-guard",
    "ask-loop-block",
    "avisos-hook",
    "context-guard",
];
const HOOKS_INFORMATIVOS: [&str; 13] = [
    "ask-timeout",
    "kf-painel-hook",
    "skill-fase-aviso",
    "context-budget",
    "pendentes",
    "sp-envelhecer",
    "notes-hook",
    "wt-curator",
    "health",
    "handoff-resume",
    "study",
    "sp-journal",
    "avisos",
];
const SUBPROCESS_OK: [&str; 2] = ["painel_backend.py", "conftest.py"];

thread_local! {
    static KF_FALSO: RefCell<Option<Vec<Resposta>>> = const { RefCell::new(None) };
    static KF_AUSENTE: RefCell<bool> = const { RefCell::new(false) };
    static SPAWN_FALSO: RefCell<Option<Vec<(PathBuf, i64)>>> = const { RefCell::new(None) };
    static FALHA_LINKS: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
struct Res {
    nome: String,
    nivel: String,
    resumo: String,
    detalhe: Vec<String>,
    corrigivel: i64,
}

fn res(nome: &str, nivel: &str, resumo: &str, detalhe: Vec<String>, corrigivel: i64) -> Res {
    Res {
        nome: nome.to_string(),
        nivel: nivel.to_string(),
        resumo: resumo.to_string(),
        detalhe,
        corrigivel,
    }
}

fn kf_bin() -> String {
    std::env::var("KF_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "kf".into())
}

fn run_kf(args: &[String], env: Option<(&str, &str)>) -> Option<(i32, String, String)> {
    if KF_AUSENTE.with(|a| *a.borrow()) {
        return None;
    }
    if let Some(respostas) = KF_FALSO.with(|f| f.borrow().clone()) {
        return Some(
            respostas
                .into_iter()
                .find(|(a, _, _, _)| *a == args)
                .map(|(_, rc, out, err)| (rc, out, err))
                .unwrap_or((0, String::new(), String::new())),
        );
    }
    let mut c = Command::new(kf_bin());
    c.args(args);
    if let Some((k, v)) = env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => Some((
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )),
        Err(_) => None,
    }
}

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
    let resumo = format!("{total}/{LIMITE_B} B");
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

fn links_partidos(raiz: &Path) -> Vec<links_check::Partido> {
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

fn sps_parados(raiz: &Path, dias: i64) -> R<Res> {
    let hoje = tempo::agora().div_euclid(86_400);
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

fn ler(p: &Path) -> String {
    fs::read(p)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

fn nome(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn scripts(raiz: &Path) -> Vec<PathBuf> {
    let dir = raiz.join("scripts");
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = nome(p);
            p.is_file() && n.ends_with(".py") && !n.starts_with("test_")
        })
        .collect();
    v.sort();
    v
}

fn stem_py(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace('-', "_")
}

fn escape_re(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "-+.?*()[]{}|^$\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn refere(texto: &str, stem: &str) -> bool {
    let outro = stem.replace('_', "-");
    let alts = if outro != stem {
        format!("{}|{}", escape_re(stem), escape_re(&outro))
    } else {
        escape_re(stem)
    };
    let padrao = format!(r##"(?:\b(?:import|from)\s+(?:{alts})\b|["'/](?:{alts})\.py["'])"##);
    Regex::new(&padrao).is_ok_and(|re| re.is_match(texto))
}

fn sem_teste(raiz: &Path) -> R<Res> {
    let dir = raiz.join("scripts");
    let testes: Vec<(String, String)> = fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = nome(p);
                    p.is_file() && n.starts_with("test_") && n.ends_with(".py")
                })
                .map(|p| (nome(&p), ler(&p)))
                .collect()
        })
        .unwrap_or_default();
    let scripts: Vec<PathBuf> = scripts(raiz)
        .into_iter()
        .filter(|p| {
            let n = nome(p);
            !n.starts_with('_') && !SEM_TESTE_OK.contains(&n.as_str()) && n != "conftest.py"
        })
        .collect();
    let texto_testes: String = testes
        .iter()
        .map(|(_, c)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let testados: HashSet<String> = scripts
        .iter()
        .filter(|p| {
            let st = stem_py(p);
            testes.iter().any(|(n, _)| *n == format!("test_{st}.py")) || refere(&texto_testes, &st)
        })
        .map(|p| nome(p))
        .collect();
    let texto_testados: String = scripts
        .iter()
        .filter(|p| testados.contains(&nome(p)))
        .map(|p| ler(p))
        .collect::<Vec<_>>()
        .join("\n");
    let lista: Vec<String> = scripts
        .iter()
        .filter(|p| !testados.contains(&nome(p)) && !refere(&texto_testados, &stem_py(p)))
        .map(|p| nome(p))
        .collect();
    if lista.is_empty() {
        Ok(res("sem-teste", "ok", "0 scripts", vec![], 0))
    } else {
        Ok(res(
            "sem-teste",
            "aviso",
            &format!("{} scripts", lista.len()),
            lista.into_iter().take(30).collect(),
            0,
        ))
    }
}

fn hook_id(comando: &str) -> String {
    if let Some(i) = comando.find(".claude/hooks/") {
        let resto = &comando[i + ".claude/hooks/".len()..];
        return resto
            .split(|c: char| c == '"' || c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_string();
    }
    let tokens: Vec<&str> = comando.split_whitespace().collect();
    if let Some(i) = tokens.iter().position(|t| *t == "kf") {
        return tokens.get(i + 1).copied().unwrap_or("").to_string();
    }
    if comando.contains("study due") {
        return "study".to_string();
    }
    tokens.first().copied().unwrap_or("").to_string()
}

fn hooks_rc(raiz: &Path) -> R<Res> {
    let caminho = raiz.join(".claude/settings.json");
    let Ok(texto) = fs::read_to_string(&caminho) else {
        return Ok(res("hooks-rc", "ok", "sem settings.json", vec![], 0));
    };
    let v: Value = serde_json::from_str(&texto).map_err(|e| format!("settings.json: {e}"))?;
    let mut sem_registo: Vec<String> = Vec::new();
    let mut total = 0;
    if let Some(eventos) = v.get("hooks").and_then(Value::as_object) {
        for grupos in eventos.values().filter_map(Value::as_array) {
            for grupo in grupos {
                let hooks = grupo.get("hooks").and_then(Value::as_array);
                for h in hooks.into_iter().flatten() {
                    let Some(cmd) = h.get("command").and_then(Value::as_str) else {
                        continue;
                    };
                    total += 1;
                    let id = hook_id(cmd);
                    let conhecido = HOOKS_BLOQUEIO_RC2.contains(&id.as_str())
                        || HOOKS_BLOQUEIO_JSON.contains(&id.as_str())
                        || HOOKS_INFORMATIVOS.contains(&id.as_str());
                    if !conhecido && !sem_registo.contains(&id) {
                        sem_registo.push(id);
                    }
                }
            }
        }
    }
    if sem_registo.is_empty() {
        Ok(res(
            "hooks-rc",
            "ok",
            &format!("{total} hooks classificados"),
            vec![],
            0,
        ))
    } else {
        Ok(res(
            "hooks-rc",
            "aviso",
            &format!("{} hooks sem teste de rc", sem_registo.len()),
            sem_registo,
            0,
        ))
    }
}

fn subprocess_direto(raiz: &Path) -> R<Res> {
    let Ok(re) = Regex::new(SUBPROCESS_RE) else {
        return Ok(res("subprocess", "ok", "0 scripts", vec![], 0));
    };
    let mut lista = Vec::new();
    for p in scripts(raiz) {
        let n = nome(&p);
        if SUBPROCESS_OK.contains(&n.as_str()) {
            continue;
        }
        let Ok(bytes) = fs::read(&p) else {
            continue;
        };
        let texto = String::from_utf8_lossy(&bytes);
        let contagem = re.find_iter(&texto).count();
        if contagem > 0 {
            lista.push(format!("{n}: {contagem}"));
        }
    }
    if lista.is_empty() {
        Ok(res("subprocess", "ok", "0 scripts", vec![], 0))
    } else {
        Ok(res(
            "subprocess",
            "aviso",
            &format!("{} scripts com subprocess direto", lista.len()),
            lista.into_iter().take(30).collect(),
            0,
        ))
    }
}

fn indice_busca(raiz: &Path) -> R<Res> {
    let Some((rc, stdout, _)) = run_kf(
        &[
            "search".into(),
            "status".into(),
            "--root".into(),
            raiz.join("knowledge").to_string_lossy().into_owned(),
        ],
        None,
    ) else {
        return Ok(res("indice", "ok", "sem kf", vec![], 0));
    };
    let saida: Vec<String> = stdout.trim().lines().map(String::from).collect();
    if rc == 3 {
        return Ok(res(
            "indice",
            "aviso",
            "índice de pesquisa em falta (kf search index)",
            saida.into_iter().take(5).collect(),
            0,
        ));
    }
    if rc == 0 {
        let resumo = saida.first().cloned().unwrap_or_else(|| "ok".into());
        if resumo.contains("stale") {
            return Ok(res(
                "indice",
                "aviso",
                "índice de pesquisa desatualizado (kf search index)",
                saida.into_iter().take(5).collect(),
                0,
            ));
        }
        return Ok(res("indice", "ok", &resumo, vec![], 0));
    }
    Ok(res(
        "indice",
        "ok",
        &format!("pesquisa indisponível (rc {rc})"),
        vec![],
        0,
    ))
}

fn verificar(raiz: &Path, dias: i64) -> Vec<Res> {
    let passo = |nome_fn: &str, r: R<Res>| match r {
        Ok(res) => res,
        Err(e) => res(nome_fn, "aviso", &format!("erro: {e}"), vec![], 0),
    };
    vec![
        passo("contexto", contexto(raiz)),
        passo("guard", guard(raiz)),
        passo("links", links(raiz)),
        passo("sps_parados", sps_parados(raiz, dias)),
        passo("worktrees", worktrees(raiz, dias)),
        passo("sem_teste", sem_teste(raiz)),
        passo("hooks_rc", hooks_rc(raiz)),
        passo("subprocess_direto", subprocess_direto(raiz)),
        passo("indice_busca", indice_busca(raiz)),
    ]
}

fn linha(resultados: &[Res]) -> String {
    let mal: Vec<&Res> = resultados.iter().filter(|r| r.nivel != "ok").collect();
    if mal.is_empty() {
        return String::new();
    }
    let marca = if mal.iter().any(|r| r.nivel == "falha") {
        "falha"
    } else {
        "aviso"
    };
    let partes: Vec<String> = mal
        .iter()
        .map(|r| format!("{} {}", r.nome, r.resumo))
        .collect();
    format!(
        "health {marca}: {} → sb health --detalhe",
        partes.join(" · ")
    )
}

fn substituir_todos(dados: &mut Vec<u8>, de: &[u8], para: &[u8]) {
    if de.is_empty() || de.len() > dados.len() {
        return;
    }
    let mut i = 0;
    while i + de.len() <= dados.len() {
        if &dados[i..i + de.len()] == de {
            dados.splice(i..i + de.len(), para.iter().copied());
            i += para.len();
        } else {
            i += 1;
        }
    }
}

fn corrigir(raiz: &Path, aplicar: bool) -> R<Vec<String>> {
    let mut out = Vec::new();
    let alvo: Vec<Linha> = match wt_curator::inventario(raiz, None, DIAS) {
        Ok(linhas) => linhas.into_iter().filter(|l| l.acao == "limpar").collect(),
        Err(_) => Vec::new(),
    };
    for l in &alvo {
        out.push(format!(
            "worktree {}: {} ({})",
            l.slug,
            if aplicar { "limpar" } else { "limparia" },
            l.classe
        ));
    }
    if aplicar && !alvo.is_empty() {
        out.extend(wt_curator::aplicar(raiz, &alvo)?);
    }
    let mut por_ficheiro: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (f, a, c) in links_partidos(raiz) {
        if let Some(c) = c {
            match por_ficheiro.iter_mut().find(|(pf, _)| *pf == f) {
                Some((_, pares)) => pares.push((a, c)),
                None => por_ficheiro.push((f.clone(), vec![(a, c)])),
            }
        }
    }
    for (f, pares) in &por_ficheiro {
        out.push(format!(
            "links {f}: {} {}",
            pares.len(),
            if aplicar { "corrigidos" } else { "a corrigir" }
        ));
        if aplicar {
            let caminho = raiz.join(f);
            if let Ok(mut dados) = fs::read(&caminho) {
                for (a, c) in pares {
                    let de = format!("[[{a}").into_bytes();
                    let para = format!("[[{c}").into_bytes();
                    substituir_todos(&mut dados, &de, &para);
                }
                let _ = fs::write(&caminho, dados);
            }
        }
    }
    if out.is_empty() {
        out.push("nada a corrigir".into());
    }
    Ok(out)
}

fn cache(repo: &Path) -> R<PathBuf> {
    Ok(wt_curator::common_dir(repo)?.join("health-hook.txt"))
}

fn refresh(repo: &Path, dias: i64) -> i32 {
    if let Ok(c) = cache(repo) {
        let _ = fs::write(c, linha(&verificar(repo, dias)));
    }
    0
}

fn lanc_refresh(repo: &Path, dias: i64) {
    if SPAWN_FALSO.with(|s| s.borrow().is_some()) {
        SPAWN_FALSO.with(|s| {
            if let Some(v) = s.borrow_mut().as_mut() {
                v.push((repo.to_path_buf(), dias));
            }
        });
        return;
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
    let args = [
        "health".to_string(),
        "--refresh".to_string(),
        "--repo".to_string(),
        repo.to_string_lossy().into_owned(),
        "--dias".to_string(),
        dias.to_string(),
    ];
    let base = || {
        let mut c = Command::new(&exe);
        c.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    #[cfg(not(windows))]
    {
        if Command::new("setsid")
            .arg(&exe)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_err()
        {
            let _ = base().spawn();
        }
    }
    #[cfg(windows)]
    {
        let _ = base().spawn();
    }
}

fn hook(repo: &Path, dias: i64) -> (String, i32) {
    let Ok(c) = cache(repo) else {
        return (String::new(), 0);
    };
    let mut out = String::new();
    if let Ok(texto) = fs::read_to_string(&c) {
        let t = texto.trim();
        if !t.is_empty() {
            out = format!("{t}\n");
        }
    }
    let velho = match fs::metadata(&c).and_then(|m| m.modified()) {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => tempo::agora() - d.as_secs() as i64 > CACHE_TTL,
            Err(_) => true,
        },
        Err(_) => true,
    };
    if velho {
        lanc_refresh(repo, dias);
    }
    (out, 0)
}

fn json_res(resultados: &[Res]) -> String {
    let arr: Vec<Value> = resultados
        .iter()
        .map(|r| {
            json!({
                "nome": r.nome,
                "nivel": r.nivel,
                "resumo": r.resumo,
                "detalhe": r.detalhe,
                "corrigivel": r.corrigivel,
            })
        })
        .collect();
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Array(arr)).unwrap_or_default()
    )
}

fn texto_res(resultados: &[Res], detalhe: bool) -> String {
    let mut saida = String::new();
    for r in resultados {
        saida.push_str(&format!("{:<5} {:<10} {}\n", r.nivel, r.nome, r.resumo));
        if detalhe {
            saida.push_str(
                &r.detalhe
                    .iter()
                    .map(|d| format!("      {d}"))
                    .collect::<Vec<String>>()
                    .join("\n"),
            );
            saida.push('\n');
        }
    }
    saida
}

pub fn executar(args: &[String]) -> (String, String, i32) {
    let dias = match cli::valor(args, "--dias") {
        Some(v) => match v.parse::<i64>() {
            Ok(d) => d,
            Err(_) => return (String::new(), format!("health: --dias inválido: {v}\n"), 2),
        },
        None => DIAS,
    };
    let repo = PathBuf::from(
        cli::valor(args, "--repo").unwrap_or_else(|| vault_root().to_string_lossy().into_owned()),
    );
    if cli::tem(args, "--hook") {
        let (out, rc) = hook(&repo, dias);
        return (out, String::new(), rc);
    }
    if cli::tem(args, "--refresh") {
        return (String::new(), String::new(), refresh(&repo, dias));
    }
    if cli::tem(args, "--fix") {
        let aplicar = cli::tem(args, "--aplicar");
        return match corrigir(&repo, aplicar) {
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
            Ok(out) => {
                let mut saida = out.join("\n");
                if !aplicar {
                    saida.push_str("\ndry-run: repetir com --aplicar para confirmar");
                }
                (format!("{saida}\n"), String::new(), 0)
            }
        };
    }
    let resultados = verificar(&repo, dias);
    let rc = if resultados.iter().any(|r| r.nivel == "falha") {
        1
    } else {
        0
    };
    if cli::tem(args, "--json") {
        (json_res(&resultados), String::new(), rc)
    } else {
        (
            texto_res(&resultados, cli::tem(args, "--detalhe")),
            String::new(),
            rc,
        )
    }
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = executar(args);
    if !out.is_empty() {
        print!("{out}");
    }
    if !err.is_empty() {
        eprint!("{err}");
    }
    rc as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn vault() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("scripts")).unwrap();
        fs::create_dir_all(d.path().join("knowledge/infra/real")).unwrap();
        fs::write(d.path().join("knowledge/infra/real/nota.md"), "# nota\n").unwrap();
        fs::write(
            d.path().join("knowledge/a.md"),
            "[[nota]] [[knowledge/infra/real/nota|alias]] `[[ignorado]]`\n```\n[[em-bloco]]\n```\n",
        )
        .unwrap();
        d
    }

    fn kf_falso(respostas: Vec<(Vec<String>, i32, String, String)>) {
        KF_FALSO.with(|f| *f.borrow_mut() = Some(respostas));
    }

    fn kf_ausente() {
        KF_AUSENTE.with(|a| *a.borrow_mut() = true);
    }

    fn git_cmd(repo: &Path, a: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(a)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {}: {}",
            a.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
    }

    fn dia_atras(dias: i64) -> String {
        tempo::iso_z(tempo::agora() - dias * 86_400)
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
    fn fix_links_dry_run_e_aplicar() {
        let v = vault();
        kf_ausente();
        let b = v.path().join("knowledge/infra/b.md");
        fs::write(&b, b"[[velho/caminho/nota]]\r\n").unwrap();
        let out = corrigir(v.path(), false).unwrap();
        assert!(out.iter().any(|l| l.contains("a corrigir")));
        assert_eq!(fs::read(&b).unwrap(), b"[[velho/caminho/nota]]\r\n");
        corrigir(v.path(), true).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"[[knowledge/infra/real/nota]]\r\n");
    }

    #[test]
    fn sem_teste_e_subprocess() {
        let v = vault();
        let s = v.path().join("scripts");
        fs::write(s.join("tem-teste.py"), "x = 1\n").unwrap();
        fs::write(s.join("test_tem_teste.py"), "").unwrap();
        fs::write(
            s.join("sem.py"),
            "import subprocess\nsubprocess.run(['x'])\n",
        )
        .unwrap();
        fs::write(
            s.join("painel_backend.py"),
            "import subprocess\nsubprocess.run(['x'])\n",
        )
        .unwrap();
        assert_eq!(
            sem_teste(v.path()).unwrap().detalhe,
            vec!["painel_backend.py".to_string(), "sem.py".to_string()]
        );
        let r = subprocess_direto(v.path()).unwrap();
        assert_eq!(r.detalhe, vec!["sem.py: 1".to_string()]);
    }

    #[test]
    fn sem_teste_conta_cobertura_indireta() {
        let v = vault();
        let s = v.path().join("scripts");
        fs::write(s.join("fachada.py"), "import base_mod\n").unwrap();
        fs::write(s.join("base_mod.py"), "x = 1\n").unwrap();
        fs::write(s.join("sp-cli.py"), "x = 1\n").unwrap();
        fs::write(s.join("orfao.py"), "x = 1\n").unwrap();
        fs::write(s.join("orfao_extra.py"), "x = 1\n").unwrap();
        fs::write(s.join("vault-reorg.py"), "x = 1\n").unwrap();
        fs::write(s.join("test_fachada.py"), "").unwrap();
        fs::write(
            s.join("test_outro.py"),
            "carregar(HERE / 'sp-cli.py')\nimport orfao_extra_x\n",
        )
        .unwrap();
        assert_eq!(
            sem_teste(v.path()).unwrap().detalhe,
            vec!["orfao.py".to_string(), "orfao_extra.py".to_string()]
        );
    }

    #[test]
    fn linha_so_com_problemas() {
        let ok = res("a", "ok", "0", vec![], 0);
        assert_eq!(linha(std::slice::from_ref(&ok)), "");
        assert!(linha(&[ok.clone(), res("b", "aviso", "2 x", vec![], 0)])
            .starts_with("health aviso: b 2 x"));
        assert!(linha(&[res("c", "falha", "9", vec![], 0)]).starts_with("health falha:"));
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
    fn hook_nunca_falha_e_le_cache() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_cmd(&repo, &["init", "-b", "main"]);
        fs::write(repo.join(".git/health-hook.txt"), "health aviso: x\n").unwrap();
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        assert_eq!(rc, 0);
        assert!(out.contains("health aviso: x"));
        let (out, _, rc) = executar(&args(&["--repo", "/nao/existe/xyz", "--hook"]));
        assert_eq!((rc, out.as_str()), (0, ""));
    }

    #[test]
    fn hook_sem_cache_lanca_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_cmd(&repo, &["init", "-b", "main"]);
        SPAWN_FALSO.with(|s| *s.borrow_mut() = Some(Vec::new()));
        let (out, _, rc) = executar(&args(&["--repo", &repo.to_string_lossy(), "--hook"]));
        let lancados = SPAWN_FALSO.with(|s| s.borrow().clone().unwrap_or_default());
        assert_eq!((rc, out.as_str()), (0, ""));
        assert!(!lancados.is_empty());
    }

    #[test]
    fn rc_falha_so_com_contexto() {
        let v = vault();
        kf_falso(vec![(
            vec!["context-budget".into()],
            0,
            "TOTAL | 20000 | limite 15360\nFALHA: AGENTS.md 9000 B\n".into(),
            "".into(),
        )]);
        let (_, _, rc) = executar(&args(&["--repo", &v.path().to_string_lossy()]));
        assert_eq!(rc, 1);
        kf_falso(vec![(
            vec!["context-budget".into()],
            0,
            "TOTAL | 100 | limite 15360\n".into(),
            "".into(),
        )]);
        let (_, _, rc) = executar(&args(&["--repo", &v.path().to_string_lossy()]));
        assert_eq!(rc, 0);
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
        let r = sps_parados(v.path(), 7).unwrap();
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
        assert_eq!(sps_parados(v.path(), 7).unwrap().nivel, "ok");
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
    fn indice_busca_niveis() {
        let v = vault();
        let knowledge = v.path().join("knowledge").to_string_lossy().into_owned();
        for (rc, saida, nivel) in [
            (3, "missing", "aviso"),
            (0, "stale 4 files", "aviso"),
            (0, "fresh 10 files", "ok"),
            (127, "", "ok"),
            (2, "", "ok"),
        ] {
            kf_falso(vec![(
                vec![
                    "search".into(),
                    "status".into(),
                    "--root".into(),
                    knowledge.clone(),
                ],
                rc,
                saida.into(),
                "".into(),
            )]);
            assert_eq!(indice_busca(v.path()).unwrap().nivel, nivel);
        }
    }

    fn settings_com(raiz: &Path, comandos: &[&str]) {
        fs::create_dir_all(raiz.join(".claude")).unwrap();
        let hooks: Vec<Value> = comandos
            .iter()
            .map(|c| json!({"type": "command", "command": c}))
            .collect();
        let doc = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": hooks}]}});
        fs::write(raiz.join(".claude/settings.json"), doc.to_string()).unwrap();
    }

    #[test]
    fn hooks_rc_classifica_conhecidos() {
        let v = vault();
        settings_com(
            v.path(),
            &[
                "KF_GUARD=shadow kf guard",
                "node \"$CLAUDE_PROJECT_DIR/.claude/hooks/guard-branch.js\"",
                "kf ask-guard",
                "kf health --hook",
            ],
        );
        let r = hooks_rc(v.path()).unwrap();
        assert_eq!(
            (r.nivel.as_str(), r.resumo.as_str()),
            ("ok", "4 hooks classificados")
        );
    }

    #[test]
    fn hooks_rc_sinaliza_hook_novo() {
        let v = vault();
        settings_com(
            v.path(),
            &["kf guard", "kf novo-bloqueio", "node .claude/hooks/novo.js"],
        );
        let r = hooks_rc(v.path()).unwrap();
        assert_eq!(r.nivel, "aviso");
        assert_eq!(
            r.detalhe,
            vec!["novo-bloqueio".to_string(), "novo.js".to_string()]
        );
    }

    #[test]
    fn hooks_rc_sem_settings_e_ok() {
        let v = vault();
        assert_eq!(hooks_rc(v.path()).unwrap().nivel, "ok");
    }

    #[test]
    fn hooks_rc_settings_invalido_vira_erro() {
        let v = vault();
        fs::create_dir_all(v.path().join(".claude")).unwrap();
        fs::write(v.path().join(".claude/settings.json"), "{x").unwrap();
        assert!(hooks_rc(v.path()).is_err());
    }

    #[test]
    fn indice_busca_sem_kf() {
        let v = vault();
        kf_ausente();
        assert_eq!(indice_busca(v.path()).unwrap().nivel, "ok");
    }

    #[test]
    fn verificar_oito_resultados_na_ordem() {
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
                "sem-teste",
                "hooks-rc",
                "subprocess",
                "indice"
            ]
        );
    }
}
