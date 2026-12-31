//! `kf ask-guard`: bloqueia uma vez o fim de turno sem `AskUserQuestion`.
//! Referência: `scripts/ask-guard.py`. rc 0 sempre (o bloqueio vai no JSON do stdout).

use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{self, Json};
use crate::loops;

const REASON: &str =
    "Pergunta sim/não em texto: refaz com AskUserQuestion com as opções Sim e Não \
                      (recomendada primeiro) e resposta livre («Other»), sem repetir a resposta.";
const FOLLOWUP: &str =
    "Fim de turno sem follow-up: acrescenta um AskUserQuestion com 2-4 próximos passos \
                        (recomendado primeiro, resposta livre «Other»), sem repetir a resposta.";
const CONJUNTO: &str =
    "Pergunta de confirmação sobre um conjunto sem lista: refaz o AskUserQuestion com os itens \
                       nomeados no corpo (um por linha ou entre backticks), um timeout nunca autoriza apagar.";
const SUBSTANTIVOS_CONJUNTO: &[&str] = &[
    "branches",
    "worktrees",
    "sps",
    "ficheiros",
    "pastas",
    "commits",
    "prs",
    "skills",
    "tarefas",
    "itens",
    "memórias",
    "painéis",
    "sessões",
    "ramos",
];
const DETERMINANTES_CONJUNTO: &[&str] = &[
    "as",
    "os",
    "estas",
    "estes",
    "essas",
    "esses",
    "todas",
    "todos",
    "todas as",
    "todos os",
    "demais",
    "restantes",
];
const EDIT_TOOLS: &[&str] = &["Edit", "Write", "NotebookEdit", "MultiEdit"];
const SHELLS: &[&str] = &["Bash", "PowerShell"];
const LEITURA: &[&str] = &[
    "ls",
    "cat",
    "head",
    "tail",
    "grep",
    "rg",
    "egrep",
    "fgrep",
    "find",
    "wc",
    "echo",
    "pwd",
    "stat",
    "file",
    "diff",
    "cmp",
    "sort",
    "uniq",
    "cut",
    "tr",
    "which",
    "type",
    "whoami",
    "date",
    "env",
    "printenv",
    "id",
    "uname",
    "df",
    "du",
    "ps",
    "tree",
    "realpath",
    "basename",
    "dirname",
    "test",
    "true",
    "false",
    "printf",
    "get-childitem",
    "get-content",
    "select-string",
    "get-location",
    "get-item",
    "test-path",
    "get-command",
    "measure-object",
    "where-object",
    "dir",
    "type-file",
    "gci",
    "gc",
    "sls",
];
const GIT_LEITURA: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "rev-parse",
    "ls-files",
    "blame",
    "describe",
    "grep",
    "shortlog",
    "rev-list",
    "cat-file",
];
const STARTERS: &[&str] = &[
    "queres",
    "quer",
    "posso",
    "podemos",
    "devo",
    "devemos",
    "podes",
    "pode",
    "confirmas",
    "confirma",
    "concordas",
    "avanço",
    "avançamos",
    "avancemos",
    "faço",
    "fazemos",
    "começo",
    "continuo",
    "prossigo",
    "executo",
    "aplico",
    "gero",
    "crio",
    "apago",
    "sigo",
    "corro",
    "merge",
    "ok",
    "certo",
];
const TAIL_SIZES: &[Option<usize>] = &[Some(256 * 1024), Some(4 * 1024 * 1024), None];

fn log_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    Path::new(&home).join(".claude").join("kf-ask-guard.log")
}

/// `re.sub(r"```.*?```", "", t, flags=re.S)`.
fn sem_fences(t: &str) -> String {
    let mut out = String::new();
    let mut resto = t;
    while let Some(i) = resto.find("```") {
        out.push_str(&resto[..i]);
        let depois = &resto[i + 3..];
        match depois.find("```") {
            Some(j) => resto = &depois[j + 3..],
            None => break, // fence por fechar: o Python não casa e mantém o texto
        }
    }
    out.push_str(resto);
    out
}

/// `MARKUP.sub("", line)`: `^[\s*_#\-•]+` e `[*_\s]+$`.
fn sem_markup(line: &str) -> String {
    let mut s = line.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '*' | '_' | '#' | '-' | '•')
    });
    while s.ends_with(|c: char| c == '*' || c == '_' || c.is_whitespace()) {
        let mut rest = s.chars();
        rest.next_back();
        s = rest.as_str();
    }
    s.to_string()
}

fn linhas_uteis(texto: &str) -> Vec<String> {
    sem_fences(texto)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn ultima_linha(texto: &str) -> String {
    linhas_uteis(texto).pop().unwrap_or_default()
}

/// `\b` do Python (ASCII): o caractere anterior/seguinte não é `[A-Za-z0-9_]`.
pub(crate) fn fronteira(s: &str, i: usize, fim: usize) -> bool {
    let antes = s[..i]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    let depois = s[fim..]
        .chars()
        .next()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    antes && depois
}

/// Procura `alts` (já em minúsculas) com fronteiras de palavra, sem distinguir maiúsculas.
fn tem_palavra(s: &str, alts: &[&str]) -> bool {
    let s = s.to_lowercase();
    for alt in alts {
        let mut de = 0;
        while let Some(i) = s[de..].find(alt) {
            let i = de + i;
            if fronteira(&s, i, i + alt.len()) {
                return true;
            }
            de = i + alt.len().max(1);
        }
    }
    false
}

/// `(?:\(\s*s\s*/\s*n\s*\)|sim\s*(?:ou|/)\s*não\s*\??)\s*$`.
fn ends_with_backtick(s: &str) -> bool {
    let t = s.trim_end();
    if t.ends_with(')') {
        let inner: String = t[t.rfind('(').map(|i| i + 1).unwrap_or(t.len())..t.len() - 1]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if inner == "s/n" {
            return true;
        }
    }
    let min = t.to_lowercase();
    let corpos = [
        "sim não",
        "simnão",
        "sim ou não",
        "sim/não",
        "sim ou nao",
        "sim nao",
        "simnao",
        "sim/nao",
    ];
    corpos.iter().any(|c| {
        min.ends_with(c) && {
            let fim = min.len() - c.len();
            fronteira(&min, fim.wrapping_sub(1), fim) || fim == 0
        }
    }) || corpos
        .iter()
        .any(|c| min.strip_suffix('?').is_some_and(|m| m.ends_with(c)))
}

/// `STARTERS.match(sentence)` com o `^(?:e\s+)?` opcional.
fn starts_with_starter(sentence: &str) -> bool {
    let s = sentence
        .trim()
        .trim_matches(|c| matches!(c, '«' | '»' | '"' | '\'' | ' '))
        .to_lowercase();
    let s = match s.strip_prefix("e") {
        Some(r) if r.starts_with(char::is_whitespace) => r.trim_start(),
        _ => &s,
    };
    STARTERS.iter().any(|alt| {
        s.starts_with(alt)
            && s[alt.len()..]
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

fn e_pergunta_sim_nao(texto: &str) -> bool {
    let linha = ultima_linha(texto);
    if linha.is_empty() || linha.starts_with('>') {
        return false;
    }
    // `re.sub(r"^TLDR:\s*", "", MARKUP.sub("", line), flags=re.I)`
    let linha = sem_markup(&linha);
    let linha = match linha.get(..5) {
        Some(p) if p.eq_ignore_ascii_case("TLDR:") => linha[5..].trim_start().to_string(),
        _ => linha,
    };
    if ends_with_backtick(&linha) {
        return true;
    }
    if !linha.ends_with('?') {
        return false;
    }
    let sentence = ultima_frase(&linha);
    starts_with_starter(&sentence)
}

/// `re.split(r"(?<=[.!:;])\s+", line)[-1]`.
fn ultima_frase(line: &str) -> String {
    let mut inicio = 0;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if matches!(bytes[i], b'.' | b'!' | b':' | b';') {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j > i + 1 {
                inicio = j;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    line[inicio..].to_string()
}

fn segmento_com_efeito(seg: &str) -> bool {
    let mut toks: Vec<&str> = seg.split_whitespace().collect();
    while let Some(t) = toks.first() {
        let Some((k, v)) = t.split_once('=') else {
            break;
        };
        if !k.is_empty() && !v.is_empty() && !k.contains(char::is_whitespace) {
            toks.remove(0);
        } else {
            break;
        }
    }
    if toks.is_empty() {
        return false;
    }
    let cmd = toks[0].rsplit('/').next().unwrap_or("").to_lowercase();
    if flags_leitura(seg) {
        return false;
    }
    if matches!(cmd.as_str(), "sudo" | "env" | "time" | "command" | "nohup") && toks.len() > 1 {
        return segmento_com_efeito(&toks[1..].join(" "));
    }
    if cmd == "git" {
        let mut args: Vec<&str> = Vec::new();
        let mut i = 1;
        while i < toks.len() {
            if toks[i] == "-C" {
                i += 1;
            } else if !toks[i].starts_with('-') {
                args.push(toks[i]);
            }
            i += 1;
        }
        return !(args.first().is_some_and(|a| GIT_LEITURA.contains(a)));
    }
    if cmd == "sed" {
        return toks[1..]
            .iter()
            .any(|t| *t == "-i" || t.starts_with("-i") || *t == "--in-place")
            || !toks[1..].contains(&"-n");
    }
    if cmd.starts_with("python") || matches!(cmd.as_str(), "py" | "pytest" | "ruff" | "mypy") {
        return !(matches!(cmd.as_str(), "pytest" | "ruff" | "mypy")
            || tem_palavra(seg, &["pytest"])
            || toks.contains(&"ruff"));
    }
    !LEITURA.contains(&cmd.as_str())
}

/// `(?:^|\s)(?:--dry-run|--help|-h|--listar|--verificar|--status|--check|--version)(?:\s|$)`.
fn flags_leitura(seg: &str) -> bool {
    let s = format!(" {seg} ");
    let alts = [
        "--dry-run",
        "--help",
        "-h",
        "--listar",
        "--verificar",
        "--status",
        "--check",
        "--version",
    ];
    let low = s.to_lowercase();
    for alt in alts {
        let mut de = 0;
        while let Some(i) = low[de..].find(alt) {
            let i = de + i;
            let antes = low[..i]
                .chars()
                .next_back()
                .is_none_or(|c| c.is_whitespace());
            let depois = low[i + alt.len()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace());
            if antes && depois {
                return true;
            }
            de = i + alt.len();
        }
    }
    false
}

/// `\d*>&\d|\d*>>?\s*/dev/null|\d*>>?\s*NUL\b` → "" (o `REDIR_NEUTRO.sub`).
fn sem_redir_neutro(cmd: &str) -> String {
    let b: Vec<char> = cmd.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let mut casa = 0;
        // \d*>&\d
        let mut j = i;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j + 2 < b.len() && b[j] == '>' && b[j + 1] == '&' && b[j + 2].is_ascii_digit() {
            casa = j + 3 - i;
        }
        // \d*>>?\s*(/dev/null|NUL\b)
        if casa == 0 {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j < b.len() && b[j] == '>' {
                j += 1;
                if j < b.len() && b[j] == '>' {
                    j += 1;
                }
                let mut k = j;
                while k < b.len() && b[k].is_whitespace() {
                    k += 1;
                }
                let resto: String = b[k..].iter().collect();
                if resto.starts_with("/dev/null") {
                    casa = k + "/dev/null".len() - i;
                } else if let Some(depois) = resto.strip_prefix("NUL") {
                    let fim = k + 3;
                    let limite = depois
                        .chars()
                        .next()
                        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
                    if limite {
                        casa = fim - i;
                    }
                }
            }
        }
        if casa > 0 {
            i += casa;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// `SEGMENTOS.split`: `&&`, `||`, `;`, `|`, newline.
fn segmentos(cmd: &str) -> Vec<String> {
    let b: Vec<char> = cmd.chars().collect();
    let mut out = Vec::new();
    let mut atual = String::new();
    let mut i = 0;
    while i < b.len() {
        let dois = i + 1 < b.len()
            && ((b[i] == '&' && b[i + 1] == '&') || (b[i] == '|' && b[i + 1] == '|'));
        if dois || b[i] == ';' || b[i] == '|' || b[i] == '\n' {
            out.push(std::mem::take(&mut atual));
            i += if dois { 2 } else { 1 };
            continue;
        }
        atual.push(b[i]);
        i += 1;
    }
    out.push(atual);
    out
}

fn bash_com_efeito(cmd: &str) -> bool {
    if cmd.trim().is_empty() {
        return false;
    }
    if sem_redir_neutro(cmd).contains('>') {
        return true;
    }
    segmentos(cmd)
        .iter()
        .any(|s| !s.trim().is_empty() && segmento_com_efeito(s.trim()))
}

fn isento_followup(texto: &str, sinais: Option<&Json>) -> Option<&'static str> {
    // `if not sinais`: sem transcript (ou objecto vazio) = isento.
    let sinais = match sinais {
        Some(s) if !matches!(s, Json::Obj(p) if p.is_empty()) => s,
        _ => return Some("sem-transcript"),
    };
    if !sinais
        .get("efeito")
        .is_some_and(|b| matches!(b, Json::Bool(true)))
    {
        return Some("sem-efeito");
    }
    if linhas_uteis(texto).len() <= 3 {
        return Some("curta");
    }
    let ultima = ultima_linha(texto);
    if tem_palavra(
        &ultima,
        &[
            "bloqueado",
            "bloqueada",
            "bloqueados",
            "bloqueadas",
            "falhou",
            "falhada",
            "falhado",
            "falhadas",
            "erro",
            "erros",
            "não consigo",
            "disco cheio",
            "recusou",
        ],
    ) {
        return Some("bloqueio");
    }
    if tem_palavra(
        texto,
        &[
            "loop fechado",
            "loop fechada",
            "manutenção fechado",
            "manutenção fechada",
            "manutencao fechado",
            "manutencao fechada",
            "ronda fechado",
            "ronda fechada",
        ],
    ) {
        return Some("fecho-loop");
    }
    None
}

fn passos_sugeridos(sinais: Option<&Json>) -> Vec<&'static str> {
    let mut passos: Vec<&'static str> = Vec::new();
    let vazio = Json::Obj(Vec::new());
    let sinais = sinais.unwrap_or(&vazio);
    let paths: Vec<String> = sinais
        .get("paths")
        .and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(Json::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let cwds: Vec<String> = sinais
        .get("cwds")
        .and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(Json::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let commit = sinais
        .get("commit")
        .is_some_and(|b| matches!(b, Json::Bool(true)));
    let pytest = sinais
        .get("pytest")
        .is_some_and(|b| matches!(b, Json::Bool(true)));
    if !paths.is_empty() && !commit {
        passos.push("commit pendente");
    }
    if paths
        .iter()
        .any(|p| p.replace('\\', "/").contains("scripts/"))
        && !pytest
    {
        passos.push("correr os testes");
    }
    if commit
        && paths
            .iter()
            .chain(cwds.iter())
            .any(|p| p.contains("-wt/") || p.contains("code-wt"))
    {
        passos.push("merge para master");
    }
    for extra in ["rever o diff", "próximo passo do SP"] {
        if passos.len() >= 2 {
            break;
        }
        passos.push(extra);
    }
    passos.truncate(3);
    passos
}

/// `AUTO`: o prompt que abre o turno vem de um loop ou de um evento automático.
fn automatico(blocks: &[Json]) -> bool {
    blocks.iter().any(|b| {
        b.get("type").and_then(Json::as_str) == Some("text")
            && abre_loop(b.get("text").and_then(Json::as_str).unwrap_or(""))
    })
}

fn abre_loop(texto: &str) -> bool {
    let t = texto.trim_start();
    for p in ["/loop", "/ronda", "/manutencao"] {
        if let Some(r) = t.strip_prefix(p) {
            if r.chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
            {
                return true;
            }
        }
    }
    for p in [
        "<command-name>/loop",
        "<command-name>/ronda",
        "<command-name>/manutencao",
        "<command-name>loop",
        "<command-name>ronda",
        "<command-name>manutencao",
    ] {
        if t.starts_with(p) {
            return true;
        }
    }
    t.starts_with("<<autonomous-loop")
        || t.starts_with("<task-notification>")
        || t.starts_with("[SYSTEM NOTIFICATION")
}

/// `LAUNCH`: Bash do turno com `kf sp-handoff/kf handoff --launch` (ou os `.py`) (e sem `--dry-run`).
fn lancado(block: &Json) -> bool {
    let cmd = block
        .get("input")
        .and_then(|i| i.get("command"))
        .and_then(Json::as_str)
        .unwrap_or("");
    let shell = block
        .get("name")
        .and_then(Json::as_str)
        .is_some_and(|n| SHELLS.contains(&n));
    shell && tem_launch(cmd)
}

const LAUNCH_NEEDLES: [&str; 3] = ["handoff.py", "kf handoff", "kf sp-handoff"];
const SPAWN_NEEDLES: [&str; 2] = ["kf sp-handoff", "kf loop-handoff"];

fn tem_launch(cmd: &str) -> bool {
    let low = cmd.to_lowercase();
    LAUNCH_NEEDLES
        .iter()
        .any(|needle| tem_launch_de(&low, needle))
        || SPAWN_NEEDLES
            .iter()
            .any(|needle| tem_spawn_de(&low, needle))
}

fn tem_spawn_de(low: &str, needle: &str) -> bool {
    let mut de = 0;
    while let Some(i) = low[de..].find(needle) {
        let i = de + i;
        let resto = &low[i + needle.len()..];
        let flag = if needle.ends_with("loop-handoff") {
            ""
        } else {
            "--spawn"
        };
        let limite = resto
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-'));
        let tem_flag = flag.is_empty() || resto.split_whitespace().any(|w| w == flag);
        if limite && tem_flag && !resto.contains("--dry-run") {
            return true;
        }
        de = i + 1;
    }
    false
}

fn tem_launch_de(low: &str, needle: &str) -> bool {
    let mut de = 0;
    while let Some(i) = low[de..].find(needle) {
        let i = de + i;
        let depois = &low[i + needle.len()..];
        let k = depois
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
        if depois[k..].starts_with("--launch") {
            let resto = &depois[k + "--launch".len()..];
            let limite = resto
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if limite && !resto.contains("--dry-run") {
                return true;
            }
        }
        de = i + 1;
    }
    false
}

/// `BANG`: comando `! <cmd>` entregue ao BMS.
fn tem_bang(texto: &str) -> bool {
    for linha in texto.split('\n') {
        let t = linha.trim_start_matches([' ', '\t']);
        if let Some(r) = t.strip_prefix('!') {
            if r.starts_with(|c: char| c.is_whitespace()) && r.trim_start().chars().next().is_some()
            {
                return true;
            }
        }
    }
    false
}

/// `(linhas do fim do ficheiro, janela cobre o ficheiro inteiro)`.
fn tail_lines(path: &Path, size: Option<usize>) -> std::io::Result<(Vec<Vec<u8>>, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let total = std::fs::metadata(path)?.len();
    let start = size.map(|s| total.saturating_sub(s as u64)).unwrap_or(0);
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(start))?;
    let mut data = Vec::new();
    f.read_to_end(&mut data)?;
    let mut lines: Vec<Vec<u8>> = data.split(|b| *b == b'\n').map(|l| l.to_vec()).collect();
    if start > 0 {
        lines.remove(0);
    }
    Ok((lines, start == 0))
}

fn sinal(sinais: &mut Json, block: &Json) {
    if block.get("type").and_then(Json::as_str) != Some("tool_use") {
        return;
    }
    let Some(name) = block.get("name").and_then(Json::as_str) else {
        return;
    };
    let campos = match sinais {
        Json::Obj(p) => p,
        _ => return,
    };
    fn campo<'a>(campos: &'a mut Vec<(String, Json)>, k: &str) -> &'a mut Json {
        let at = match campos.iter().position(|(ch, _)| ch == k) {
            Some(at) => at,
            None => {
                campos.push((k.to_string(), Json::Arr(Vec::new())));
                campos.len() - 1
            }
        };
        &mut campos[at].1
    }
    if let Json::Arr(tools) = campo(campos, "tools") {
        tools.insert(0, Json::Str(name.to_string()));
    }
    let inp = block.get("input");
    if EDIT_TOOLS.contains(&name) {
        campos.retain(|(k, _)| k != "efeito");
        campos.push(("efeito".to_string(), Json::Bool(true)));
        let caminho = inp
            .and_then(|i| i.get("file_path"))
            .and_then(Json::as_str)
            .unwrap_or("");
        if let Json::Arr(paths) = campo(campos, "paths") {
            paths.push(Json::Str(caminho.to_string()));
        }
        return;
    }
    if SHELLS.contains(&name) {
        let cmd = inp.and_then(|i| i.get("command")).and_then(Json::as_str);
        if let Some(cmd) = cmd {
            if bash_com_efeito(cmd) {
                campos.retain(|(k, _)| k != "efeito");
                campos.push(("efeito".to_string(), Json::Bool(true)));
            }
            if com_git_commit(cmd) {
                campos.retain(|(k, _)| k != "commit");
                campos.push(("commit".to_string(), Json::Bool(true)));
            }
            if tem_palavra(cmd, &["pytest"]) {
                campos.retain(|(k, _)| k != "pytest");
                campos.push(("pytest".to_string(), Json::Bool(true)));
            }
            for m in occorrencias(cmd, "code-wt") {
                if let Json::Arr(cwds) = campo(campos, "cwds") {
                    cwds.push(Json::Str(m));
                }
            }
        }
    }
}

/// `\bgit\s+(?:-C\s+\S+\s+)?commit\b`.
fn com_git_commit(cmd: &str) -> bool {
    let low = cmd.to_lowercase();
    let mut de = 0;
    while let Some(i) = low[de..].find("git") {
        let i = de + i;
        if !fronteira(&low, i, i + 3) {
            de = i + 3;
            continue;
        }
        let mut j = i + 3;
        let esp = low[j..].chars().take_while(|c| c.is_whitespace()).count();
        if esp == 0 {
            de = j;
            continue;
        }
        j += esp;
        if low[j..].starts_with("-c") {
            let after = &low[j + 2..];
            let sp = after.chars().take_while(|c| c.is_whitespace()).count();
            if sp > 0 {
                let tok: String = after[sp..]
                    .chars()
                    .take_while(|c| !c.is_whitespace())
                    .collect();
                j = j + 2 + sp + tok.len();
                let sp2 = low[j..].chars().take_while(|c| c.is_whitespace()).count();
                if sp2 == 0 {
                    de = j;
                    continue;
                }
                j += sp2;
            }
        }
        if low[j..].starts_with("commit") && fronteira(&low, j, j + 6) {
            return true;
        }
        de = i + 3;
    }
    false
}

/// Ocorrências de `pedaco` com o token `\S*` que o contém (o `re.findall(r"\S*code-wt\S*")`).
fn occorrencias(cmd: &str, pedaco: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tok in cmd.split_whitespace() {
        if tok.contains(pedaco) {
            out.push(tok.to_string());
        }
    }
    out
}

struct Turno {
    texto: Option<String>,
    perguntas: String,
    perguntou: bool,
    completa: bool,
    sinais: Json,
}

fn scan_turno(lines: &[Vec<u8>]) -> Turno {
    let mut texto: Option<String> = None;
    let mut asked = false;
    let mut perguntas = String::new();
    let mut sinais = Json::Obj(vec![
        ("tools".into(), Json::Arr(Vec::new())),
        ("efeito".into(), Json::Bool(false)),
        ("paths".into(), Json::Arr(Vec::new())),
        ("commit".into(), Json::Bool(false)),
        ("pytest".into(), Json::Bool(false)),
        ("cwds".into(), Json::Arr(Vec::new())),
    ]);
    for raw in lines.iter().rev() {
        let Ok(v) = json::parse(&String::from_utf8_lossy(raw)) else {
            continue;
        };
        let msg = v.get("message").cloned().unwrap_or(Json::Obj(Vec::new()));
        let content = msg.get("content").cloned().unwrap_or(Json::Null);
        let blocos: Vec<Json> = match &content {
            Json::Arr(b) => b.clone(),
            Json::Null => vec![Json::Obj(vec![
                ("type".into(), Json::Str("text".into())),
                ("text".into(), Json::Null),
            ])],
            _ => vec![Json::Obj(vec![
                ("type".into(), Json::Str("text".into())),
                ("text".into(), content.clone()),
            ])],
        };
        if msg.get("role").and_then(Json::as_str) == Some("user") {
            if blocos
                .iter()
                .any(|b| b.get("type").and_then(Json::as_str) == Some("tool_result"))
            {
                continue;
            }
            return Turno {
                texto,
                perguntas,
                perguntou: asked || automatico(&blocos),
                completa: true,
                sinais,
            };
        }
        if msg.get("role").and_then(Json::as_str) == Some("assistant") {
            asked = asked
                || blocos.iter().any(|b| {
                    b.get("name").and_then(Json::as_str) == Some("AskUserQuestion") || lancado(b)
                });
            for b in blocos.iter().rev() {
                sinal(&mut sinais, b);
                if b.get("name").and_then(Json::as_str) == Some("AskUserQuestion") {
                    perguntas.push_str(&texto_perguntas(b));
                }
            }
            if texto.is_none() {
                let partes: Vec<String> = blocos
                    .iter()
                    .filter(|b| b.get("type").and_then(Json::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(Json::as_str).map(String::from))
                    .collect();
                texto = if partes.is_empty() {
                    None
                } else {
                    Some(partes.join("\n"))
                };
            }
        }
    }
    Turno {
        texto,
        perguntas,
        perguntou: asked,
        completa: false,
        sinais,
    }
}

fn texto_perguntas(bloco: &Json) -> String {
    let mut out = String::new();
    let qs = bloco
        .get("input")
        .and_then(|i| i.get("questions"))
        .and_then(Json::as_arr)
        .unwrap_or(&[]);
    for q in qs {
        for k in ["question", "header"] {
            if let Some(t) = q.get(k).and_then(Json::as_str) {
                out.push_str(t);
                out.push('\n');
            }
        }
        for o in q.get("options").and_then(Json::as_arr).unwrap_or(&[]) {
            for k in ["label", "description"] {
                if let Some(t) = o.get(k).and_then(Json::as_str) {
                    out.push_str(t);
                    out.push('\n');
                }
            }
        }
        out.push('\u{1}');
    }
    out
}

fn palavras_minusculas(texto: &str) -> Vec<String> {
    texto
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

fn refere_conjunto(texto: &str) -> bool {
    let p = palavras_minusculas(texto);
    p.iter().enumerate().any(|(i, w)| {
        SUBSTANTIVOS_CONJUNTO.contains(&w.as_str())
            && i > 0
            && (DETERMINANTES_CONJUNTO.contains(&p[i - 1].as_str())
                || p[i - 1].chars().all(|c| c.is_ascii_digit())
                || (i > 1 && DETERMINANTES_CONJUNTO.contains(&p[i - 2].as_str())))
    })
}

fn itens_enumerados(texto: &str) -> usize {
    let backticks = texto.matches('`').count() / 2;
    let bullets = texto
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            t.starts_with("- ") || t.starts_with("* ") || t.starts_with("• ")
        })
        .count();
    let virgulas = texto
        .split(':')
        .skip(1)
        .map(|r| r.matches(',').count() + 1)
        .max()
        .unwrap_or(0);
    let virgulas = if virgulas >= 3 { virgulas } else { 0 };
    backticks.max(bullets).max(virgulas)
}

fn pergunta_conjunto_sem_lista(bloco: &str) -> bool {
    bloco
        .split('\u{1}')
        .filter(|q| !q.trim().is_empty())
        .any(|q| refere_conjunto(q) && itens_enumerados(q) < 2)
}

fn from_transcript(path: &Path) -> std::io::Result<(Option<String>, bool, Json, String)> {
    let mut last = Turno {
        texto: None,
        perguntas: String::new(),
        perguntou: false,
        completa: false,
        sinais: Json::Null,
    };
    for size in TAIL_SIZES {
        let (lines, whole) = tail_lines(path, *size)?;
        last = scan_turno(&lines);
        if last.completa || whole {
            break;
        }
    }
    Ok((last.texto, last.perguntou, last.sinais, last.perguntas))
}

fn escrever_log(path: &Path, texto: &str, motivo: &str, sinais: Option<&Json>) {
    let vazio = Json::Obj(Vec::new());
    let sinais = sinais.unwrap_or(&vazio);
    let tools: Vec<String> = sinais
        .get("tools")
        .and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(Json::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let efeito = sinais
        .get("efeito")
        .is_some_and(|b| matches!(b, Json::Bool(true)));
    let extra = format!(
        " motivo={motivo} tools={} efeito={} linhas={}",
        tools.join(","),
        i32::from(efeito),
        linhas_uteis(texto).len()
    );
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let linha = format!(
        "{}{} | {}\n",
        crate::time::iso_z(agora as i64),
        extra,
        ultima_linha(texto).chars().take(200).collect::<String>()
    );
    if let Some(pai) = path.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(linha.as_bytes());
    }
}

fn hook(payload: &Json) -> Option<Json> {
    if payload
        .get("stop_hook_active")
        .is_some_and(|b| matches!(b, Json::Bool(true)))
    {
        return None;
    }
    let sid = payload.get("session_id").and_then(Json::as_str);
    if !loops::ativos(None, sid).is_empty() {
        return None;
    }
    decidir(payload)
}

fn decidir(payload: &Json) -> Option<Json> {
    let mut texto = payload
        .get("last_assistant_message")
        .and_then(Json::as_str)
        .map(String::from);
    let mut perguntou = false;
    let mut perguntas = String::new();
    let mut sinais: Option<Json> = None;
    if let Some(t) = payload.get("transcript_path").and_then(Json::as_str) {
        if let Ok((t_texto, asked, s, q)) = from_transcript(Path::new(t)) {
            if texto.is_none() {
                texto = t_texto;
            }
            perguntou = asked;
            perguntas = q;
            sinais = Some(s);
        }
    }
    let texto = texto.unwrap_or_default();
    if perguntou && pergunta_conjunto_sem_lista(&perguntas) {
        escrever_log(&log_path(), &texto, "conjunto-sem-lista", sinais.as_ref());
        return Some(crate::json::obj(vec![
            ("decision", Json::Str("block".into())),
            ("reason", Json::Str(CONJUNTO.into())),
        ]));
    }
    if perguntou || tem_bang(&texto) {
        return None;
    }
    if e_pergunta_sim_nao(&texto) {
        escrever_log(&log_path(), &texto, "sim-nao", sinais.as_ref());
        return Some(crate::json::obj(vec![
            ("decision", Json::Str("block".into())),
            ("reason", Json::Str(REASON.into())),
        ]));
    }
    if isento_followup(&texto, sinais.as_ref()).is_some() {
        return None;
    }
    escrever_log(&log_path(), &texto, "followup", sinais.as_ref());
    let passos = passos_sugeridos(sinais.as_ref()).join("; ");
    Some(crate::json::obj(vec![
        ("decision", Json::Str("block".into())),
        (
            "reason",
            Json::Str(format!("{FOLLOWUP} Sugestões: {passos}.")),
        ),
    ]))
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

/// Modo agente: decide sobre uma mensagem direta; rc 0 ok, 1 bloqueio.
fn decidir_message(texto: &str) -> kf_core::agent_out::AgentOut {
    if e_pergunta_sim_nao(texto) {
        kf_core::agent_out::AgentOut::new(
            false,
            REASON,
            "refaz com AskUserQuestion: Sim/Não (recomendada primeiro) + resposta livre «Other»",
        )
    } else {
        kf_core::agent_out::AgentOut::new(true, "sem pergunta sim/nao em texto", "continua")
    }
}

/// Modo agente sobre um transcript: mesma lógica do hook sem loops nem `stop_hook_active`.
fn decidir_transcript(
    texto: Option<&str>,
    perguntou: bool,
    perguntas: &str,
    sinais: &Json,
) -> kf_core::agent_out::AgentOut {
    let texto = texto.unwrap_or("");
    if perguntou && pergunta_conjunto_sem_lista(perguntas) {
        return kf_core::agent_out::AgentOut::new(
            false,
            CONJUNTO,
            "refaz o AskUserQuestion com os itens nomeados no corpo",
        );
    }
    if perguntou {
        return kf_core::agent_out::AgentOut::new(true, "turno ja tem AskUserQuestion", "continua");
    }
    if e_pergunta_sim_nao(texto) {
        return kf_core::agent_out::AgentOut::new(
            false,
            REASON,
            "refaz com AskUserQuestion: Sim/Não (recomendada primeiro) + resposta livre «Other»",
        );
    }
    if isento_followup(texto, Some(sinais)).is_some() {
        return kf_core::agent_out::AgentOut::new(true, "follow-up isento", "continua");
    }
    let passos = passos_sugeridos(Some(sinais)).join("; ");
    kf_core::agent_out::AgentOut::new(
        false,
        format!("{FOLLOWUP} Sugestões: {passos}."),
        "acrescenta AskUserQuestion com 2-4 próximos passos",
    )
}

fn run_direct(args: &[String]) -> u8 {
    let json = args.iter().any(|a| a == "--json");
    let emit = |saida: &kf_core::agent_out::AgentOut| {
        if json {
            println!("{}", saida.json());
        } else {
            print!("{}", saida.text());
        }
    };
    if let Some(m) = arg_value(args, "--message") {
        let saida = decidir_message(&m);
        emit(&saida);
        return u8::from(!saida.ok);
    }
    if let Some(t) = arg_value(args, "--transcript") {
        return match from_transcript(Path::new(&t)) {
            Ok((texto, perguntou, sinais, perguntas)) => {
                let saida = decidir_transcript(texto.as_deref(), perguntou, &perguntas, &sinais);
                emit(&saida);
                u8::from(!saida.ok)
            }
            Err(e) => {
                eprintln!("erro: {e}\n");
                2
            }
        };
    }
    eprintln!("uso: kf ask-guard (--message TEXT | --transcript PATH) [--json]\n");
    2
}

pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("uso: kf ask-guard (--message TEXT | --transcript PATH) [--json]\n");
        return 0;
    }
    if args
        .iter()
        .any(|a| a == "--message" || a == "--transcript" || a == "--json")
    {
        return run_direct(args);
    }
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    let texto = String::from_utf8_lossy(&bytes).into_owned();
    let payload = json::parse(if texto.trim().is_empty() {
        "{}"
    } else {
        &texto
    })
    .unwrap_or(Json::Obj(Vec::new()));
    if let Some(v) = hook(&payload) {
        let _ = writeln!(std::io::stdout(), "{}", json::dumps(&v, false));
    }
    0
}

#[cfg(test)]
mod launch_tests {
    use super::tem_launch;

    #[test]
    fn spawn_counts_as_launch() {
        assert!(tem_launch("kf sp-handoff --spawn a b --max 2"));
    }

    #[test]
    fn spawn_dry_run_is_not_launch() {
        assert!(!tem_launch("kf sp-handoff --spawn a --dry-run"));
    }

    #[test]
    fn loop_handoff_counts_as_launch() {
        assert!(tem_launch("kf loop-handoff --loop ronda --slug x"));
    }

    #[test]
    fn loop_handoff_dry_run_is_not_launch() {
        assert!(!tem_launch("kf loop-handoff --loop ronda --dry-run"));
    }

    #[test]
    fn resolve_is_not_launch() {
        assert!(!tem_launch("kf sp-handoff --resolve x"));
    }

    #[test]
    fn plain_launch_still_works() {
        assert!(tem_launch("kf sp-handoff --launch /tmp/h.md"));
    }
}

#[cfg(test)]
mod direct_tests {
    use super::decidir_message;

    #[test]
    fn mensagem_com_pergunta_sim_nao_bloqueia() {
        let saida = decidir_message("queres que eu faca X?");
        assert!(!saida.ok);
        assert!(saida.next.lines().count() <= 1, "{}", saida.next);
        assert!(!saida.reason.is_empty());
    }

    #[test]
    fn mensagem_sem_pergunta_da_ok() {
        let saida = decidir_message("corri os testes e passaram todos");
        assert!(saida.ok);
        assert!(saida.next.lines().count() <= 1);
    }

    #[test]
    fn pergunta_em_outra_linha_da_ok() {
        let saida = decidir_message("relatorio feito\nsem pergunta");
        assert!(saida.ok);
    }

    #[test]
    fn transcript_com_pergunta_de_conjunto_sem_lista_bloqueia() {
        let sinais = crate::json::obj(Vec::new());
        let saida = super::decidir_transcript(
            Some("limpa"),
            true,
            "Apago as branches integradas?",
            &sinais,
        );
        assert!(!saida.ok);
        assert!(saida.reason.contains("conjunto"), "{}", saida.reason);
    }

    #[test]
    fn transcript_com_pergunta_de_conjunto_com_lista_da_ok() {
        let sinais = crate::json::obj(Vec::new());
        let saida = super::decidir_transcript(
            Some("limpa"),
            true,
            "Apago as branches: `agent/a`, `agent/b`?",
            &sinais,
        );
        assert!(saida.ok);
    }
}

#[cfg(test)]
mod conjunto_tests {
    use super::{decidir, pergunta_conjunto_sem_lista, scan_turno};
    use crate::json;

    #[test]
    fn set_question_without_items_is_flagged() {
        assert!(pergunta_conjunto_sem_lista(
            "Apago as branches integradas?\nSim\nNão\n\u{1}"
        ));
        assert!(pergunta_conjunto_sem_lista(
            "Limpar estas worktrees?\n\u{1}"
        ));
        assert!(pergunta_conjunto_sem_lista("Remover 12 ficheiros?\n\u{1}"));
    }

    #[test]
    fn set_question_with_listed_items_passes() {
        assert!(!pergunta_conjunto_sem_lista(
            "Apago as branches integradas?\n- agent/a\n- agent/b\n\u{1}"
        ));
        assert!(!pergunta_conjunto_sem_lista(
            "Limpar estas worktrees: `wt-a`, `wt-b`?\n\u{1}"
        ));
        assert!(!pergunta_conjunto_sem_lista(
            "Apagar as branches: a, b, c?\n\u{1}"
        ));
    }

    #[test]
    fn question_without_a_set_passes() {
        assert!(!pergunta_conjunto_sem_lista(
            "Apago a branch `agent/a`?\n\u{1}"
        ));
        assert!(!pergunta_conjunto_sem_lista(
            "Fazer merge agora?\nSim\nNão\n\u{1}"
        ));
        assert!(!pergunta_conjunto_sem_lista(""));
    }

    fn transcript(question: &str) -> String {
        let user = r#"{"message":{"role":"user","content":"limpa"}}"#;
        let ask = format!(
            r#"{{"message":{{"role":"assistant","content":[{{"type":"tool_use","name":"AskUserQuestion","input":{{"questions":[{{"question":"{question}","header":"Limpeza","options":[{{"label":"Sim","description":"apagar"}},{{"label":"Não","description":"manter"}}]}}]}}}}]}}}}"#
        );
        format!("{user}\n{ask}\n")
    }

    fn run_hook(question: &str) -> Option<json::Json> {
        let dir = std::env::temp_dir().join(format!(
            "ask-guard-conjunto-{}-{}",
            std::process::id(),
            question.len()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.jsonl");
        std::fs::write(&path, transcript(question)).unwrap();
        let payload = json::parse(&format!(
            r#"{{"session_id":"conjunto-test","transcript_path":"{}","last_assistant_message":"ok"}}"#,
            path.display()
        ))
        .unwrap();
        let out = decidir(&payload);
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    #[test]
    fn turn_collects_the_ask_user_question_input() {
        let t = transcript("Apago as branches integradas?");
        let lines: Vec<Vec<u8>> = t.lines().map(|l| l.as_bytes().to_vec()).collect();
        let turno = scan_turno(&lines);
        assert!(turno.perguntou);
        assert!(turno.perguntas.contains("Apago as branches integradas?"));
    }

    #[test]
    fn hook_blocks_a_set_question_without_list() {
        let out = run_hook("Apago as branches integradas?").expect("blocked");
        assert_eq!(
            out.get("decision").and_then(json::Json::as_str),
            Some("block")
        );
        assert!(out
            .get("reason")
            .and_then(json::Json::as_str)
            .unwrap()
            .contains("conjunto"));
    }

    #[test]
    fn hook_lets_a_listed_question_through() {
        assert!(run_hook("Apago as branches `agent/a`, `agent/b`?").is_none());
    }
}
