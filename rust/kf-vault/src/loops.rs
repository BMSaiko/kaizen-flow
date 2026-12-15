//! Estado dos loops (`loop_estado.py`): só o que os hooks usam — `ativos` e o dono.
//! Ficheiro por loop em `~/.claude/loops/<skill>.json` (ou `$SB_LOOPS_DIR`).

use std::path::{Path, PathBuf};

use crate::json::{self, Json};

/// `Path(base or os.environ.get("SB_LOOPS_DIR") or Path.home()/".claude"/"loops")`.
pub fn base_dir(base: Option<&Path>) -> PathBuf {
    if let Some(b) = base {
        return PathBuf::from(b);
    }
    if let Ok(v) = std::env::var("SB_LOOPS_DIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    Path::new(&home).join(".claude").join("loops")
}

/// `SKILL_RE`: `^[a-z0-9][a-z0-9-]*$`.
pub fn nome_valido(skill: &str) -> bool {
    let mut c = skill.chars();
    match c.next() {
        Some(a) if a.is_ascii_lowercase() || a.is_ascii_digit() => {}
        _ => return false,
    }
    c.all(|a| a.is_ascii_lowercase() || a.is_ascii_digit() || a == '-')
}

/// `get_estado`: estado ativo (Json) ou `None` se não existe, está corrompido ou o `fim` já passou.
pub fn get_estado(skill: &str, base: Option<&Path>, now: i64) -> Option<Json> {
    let path = base_dir(base).join(format!("{skill}.json"));
    let texto = std::fs::read_to_string(path).ok()?;
    let dados = json::parse(&texto).ok()?;
    let fim = dados.get("fim").and_then(Json::as_i64)?;
    (fim > now).then_some(dados)
}

/// PIDs do processo atual e dos ancestrais (`/proc`, Linux); fora de Linux só o próprio e o pai.
pub fn pids_ancestrais(pid: Option<i32>) -> Vec<i32> {
    let mut pids = Vec::new();
    let mut atual = pid.unwrap_or_else(|| std::process::id() as i32);
    for _ in 0..64 {
        pids.push(atual);
        match ppid_de(atual) {
            Some(p) => atual = p,
            None => {
                if pids.len() == 1 {
                    pids.push(std::process::id() as i32);
                }
                break;
            }
        }
        if atual <= 1 {
            break;
        }
    }
    pids
}

/// Campo 4 (`ppid`) de `/proc/<pid>/stat`, depois do `)` que fecha o nome do processo.
fn ppid_de(pid: i32) -> Option<i32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let resto = stat.rsplit_once(')')?.1;
    resto.split_whitespace().nth(1)?.parse().ok()
}

/// Session id do ambiente: claude (`CLAUDE_CODE_SESSION_ID`) ou pi (`PI_SESSION_ID`).
pub fn session_id() -> Option<String> {
    ["CLAUDE_CODE_SESSION_ID", "PI_SESSION_ID"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
}

/// `sem_dono`: True quando o guard não tem dono (`sessao` ausente/vazia e `pid` ausente ou <= 1).
pub fn sem_dono(dados: &Json) -> bool {
    let sem_sessao = dados
        .get("sessao")
        .and_then(Json::as_str)
        .map(str::is_empty)
        .unwrap_or(true);
    sem_sessao && dados.get("pid").and_then(Json::as_i64).unwrap_or(0) <= 1
}

/// `e_dono`: True se a `session_id` ou um processo ancestral é dono do loop.
pub fn e_dono(dados: &Json, session_id: Option<&str>, pids: Option<&[i32]>) -> bool {
    if let (Some(dono), Some(sid)) = (dados.get("sessao").and_then(Json::as_str), session_id) {
        if dono == sid {
            return true;
        }
    }
    let pid = dados.get("pid").and_then(Json::as_i64).unwrap_or(0);
    if pid <= 1 {
        return false;
    }
    let pid = pid as i32;
    match pids {
        Some(p) => p.contains(&pid),
        None => pids_ancestrais(None).contains(&pid),
    }
}

/// Nomes (`skill`) dos loops ativos de que a sessão é dona. Nunca levanta.
pub fn ativos(base: Option<&Path>, session_id: Option<&str>) -> Vec<String> {
    let pasta = base_dir(base);
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(&pasta) else {
        return found;
    };
    let mut nomes: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .map(|f| f.strip_suffix(".json").map(str::to_string).unwrap_or(f))
        .collect();
    nomes.sort();
    let pids = pids_ancestrais(None);
    for nome in nomes {
        if !nome_valido(&nome) {
            continue;
        }
        if let Some(d) = get_estado(&nome, base, crate::tempo::agora()) {
            if e_dono(&d, session_id, Some(&pids)) {
                found.push(nome);
            }
        }
    }
    found
}

/// `ativos` com o `session_id` do ambiente (o `TODOS` do Python não é usado pelos hooks).
#[allow(dead_code)]
pub fn ativos_da_sessao(base: Option<&Path>) -> Vec<String> {
    let sid = session_id();
    ativos(base, sid.as_deref())
}
