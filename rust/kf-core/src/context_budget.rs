//! `kf context-budget`: porte de `core/scripts/context-budget.py` (mesmo stdout e rc).
//! Raiz e MEMORY.md vêm de `KF_BUDGET_ROOT` / `KF_BUDGET_MEMORY` (defeito: cwd e derivado da raiz).

use std::fs;
use std::path::{Path, PathBuf};

pub const TOTAL_LIMIT: usize = 15 * 1024;
pub const FILE_LIMITS: [(&str, usize); 3] = [
    ("CLAUDE.md", 1024),
    ("AGENTS.md", 7 * 1024),
    ("MEMORY.md", 3584),
];

/// Bytes de um ficheiro; 0 se não existir ou não for legível.
pub fn size(path: &Path) -> usize {
    fs::read(path).map(|b| b.len()).unwrap_or(0)
}

/// Como o `read_text` do Python: UTF-8 com substituição e newlines universais.
fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(
        String::from_utf8_lossy(&bytes)
            .replace("\r\n", "\n")
            .replace('\r', "\n"),
    )
}

/// Descrição de um cabeçalho: `^description:\s*(.*)$` (o `\s*` atravessa newlines, como no Python).
fn description(head: &str) -> Option<String> {
    let mut start = 0;
    loop {
        if let Some(rest) = head[start..].strip_prefix("description:") {
            let rest = rest.trim_start();
            return Some(rest.split('\n').next().unwrap_or("").to_string());
        }
        start += head[start..].find('\n')? + 1;
    }
}

/// Bytes de `nome + descrição` de cada `*/SKILL.md` (o que a lista de skills carrega).
pub fn skill_descriptions(skills_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(skills_dir) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let skill = entry.path().join("SKILL.md");
        let Some(text) = read_text(&skill) else {
            continue;
        };
        total += entry.file_name().to_string_lossy().len();
        if let Some(d) = text.split("---").nth(1).and_then(description) {
            total += d.len();
        }
    }
    total
}

/// Raiz do checkout principal: numa worktree `.git` é um ficheiro `gitdir: <principal>/.git/worktrees/<nome>`.
pub fn main_root(root: &Path) -> PathBuf {
    let Some(text) = read_text(&root.join(".git")).filter(|_| root.join(".git").is_file()) else {
        return root.to_path_buf();
    };
    parse_gitdir(&text)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.to_path_buf())
}

/// `gitdir:\s*(.+?)[/\\]\.git[/\\]worktrees[/\\]` ancorado ao início; devolve o grupo (corte no 1.º marcador).
pub fn parse_gitdir(text: &str) -> Option<String> {
    let line = text
        .strip_prefix("gitdir:")?
        .trim_start()
        .split('\n')
        .next()?;
    let chars: Vec<char> = line.chars().collect();
    let marker: Vec<char> = ".git".chars().collect();
    let sep = |c: char| c == '/' || c == '\\';
    let tail: Vec<char> = "worktrees".chars().collect();
    for i in 1..chars.len() {
        let rest = &chars[i..];
        let need = 1 + marker.len() + 1 + tail.len() + 1;
        if rest.len() >= need
            && sep(rest[0])
            && rest[1..1 + marker.len()] == marker[..]
            && sep(rest[1 + marker.len()])
            && rest[2 + marker.len()..2 + marker.len() + tail.len()] == tail[..]
            && sep(rest[2 + marker.len() + tail.len()])
        {
            return Some(chars[..i].iter().collect());
        }
    }
    None
}

/// MEMORY.md do projeto: a memória pertence ao checkout principal, não à worktree.
pub fn memory_index(root: &Path, home: &Path) -> PathBuf {
    let project: String = main_root(root)
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    home.join(".claude")
        .join("projects")
        .join(project)
        .join("memory")
        .join("MEMORY.md")
}

pub fn collect(root: &Path, memory: &Path) -> Vec<(&'static str, usize, &'static str)> {
    vec![
        ("CLAUDE.md", size(&root.join("CLAUDE.md")), "sempre"),
        ("AGENTS.md", size(&root.join("AGENTS.md")), "sempre"),
        ("MEMORY.md", size(memory), "sempre"),
        (
            "descrições das skills",
            skill_descriptions(&root.join(".claude").join("skills")),
            "sempre",
        ),
    ]
}

/// (total, falhas): total acima do limite e cada ficheiro com limite próprio acima do seu.
pub fn check(
    rows: &[(&str, usize, &str)],
    total_limit: usize,
    file_limits: &[(&str, usize)],
) -> (usize, Vec<String>) {
    let total: usize = rows.iter().map(|r| r.1).sum();
    let mut failures = Vec::new();
    if total > total_limit {
        failures.push(format!("total {total} B > limite {total_limit} B"));
    }
    for (name, n, _) in rows {
        if let Some((_, limit)) = file_limits.iter().find(|(f, _)| f == name) {
            if n > limit {
                failures.push(format!("{name} {n} B > limite {limit} B"));
            }
        }
    }
    (total, failures)
}

/// Saída e rc de `context-budget` para uma raiz e uma memória.
pub fn report(root: &Path, memory: &Path) -> (String, i32) {
    let rows = collect(root, memory);
    let (total, failures) = check(&rows, TOTAL_LIMIT, &FILE_LIMITS);
    let mut out = String::from("fonte | bytes | carregado\n");
    for (name, n, when) in &rows {
        out.push_str(&format!("{name} | {n} | {when}\n"));
    }
    out.push_str(&format!("TOTAL | {total} | limite {TOTAL_LIMIT}\n"));
    for f in &failures {
        out.push_str(&format!("FALHA: {f}\n"));
    }
    (out, if failures.is_empty() { 0 } else { 1 })
}

/// Ponto de entrada do subcomando: lê as env opcionais e devolve (stdout, rc).
pub fn run(env: impl Fn(&str) -> Option<String>) -> (String, i32) {
    let root = env("KF_BUDGET_ROOT")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let memory = match env("KF_BUDGET_MEMORY").filter(|s| !s.is_empty()) {
        Some(m) => PathBuf::from(m),
        None => {
            let home = env("HOME")
                .or_else(|| env("USERPROFILE"))
                .unwrap_or_default();
            memory_index(&root, Path::new(&home))
        }
    };
    report(&root, &memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kf-cb-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn limites_por_defeito() {
        assert_eq!(TOTAL_LIMIT, 15360);
        assert_eq!(
            FILE_LIMITS,
            [
                ("CLAUDE.md", 1024),
                ("AGENTS.md", 7168),
                ("MEMORY.md", 3584)
            ]
        );
        let rows: Vec<_> = FILE_LIMITS
            .iter()
            .map(|(n, l)| (*n, l + 1, "sempre"))
            .collect();
        assert_eq!(check(&rows, 1_000_000, &FILE_LIMITS).1.len(), 3);
    }

    #[test]
    fn check_passa_dentro_do_limite() {
        let rows = [("CLAUDE.md", 100, "sempre"), ("AGENTS.md", 200, "sempre")];
        assert_eq!(check(&rows, 300, &[]), (300, vec![]));
    }

    #[test]
    fn check_falha_total_e_ficheiro_com_a_mensagem_do_python() {
        let rows = [("CLAUDE.md", 5000, "sempre"), ("AGENTS.md", 200, "sempre")];
        let (total, f) = check(&rows, 1000, &[("CLAUDE.md", 3000)]);
        assert_eq!(total, 5200);
        assert_eq!(
            f,
            [
                "total 5200 B > limite 1000 B",
                "CLAUDE.md 5000 B > limite 3000 B"
            ]
        );
    }

    #[test]
    fn skill_conta_nome_e_descricao() {
        let d = tmp("skill");
        fs::create_dir(d.join("abc")).unwrap();
        fs::write(
            d.join("abc/SKILL.md"),
            "---\nname: abc\ndescription: \"dez bytes\"\n---\ncorpo longo ignorado\n",
        )
        .unwrap();
        assert_eq!(skill_descriptions(&d), 3 + "\"dez bytes\"".len());
    }

    #[test]
    fn skill_nao_ascii_conta_bytes_e_sem_description_so_o_nome() {
        let d = tmp("skill2");
        fs::create_dir(d.join("ação")).unwrap();
        fs::write(d.join("ação/SKILL.md"), "---\ndescription: ó\n---\n").unwrap();
        fs::create_dir(d.join("nua")).unwrap();
        fs::write(d.join("nua/SKILL.md"), "---\nname: nua\n---\n").unwrap();
        assert_eq!(skill_descriptions(&d), "ação".len() + "ó".len() + 3);
    }

    #[test]
    fn gitdir_corta_no_primeiro_marcador_com_barras_unix_e_windows() {
        assert_eq!(
            parse_gitdir("gitdir: /a/Second-Brain/.git/worktrees/wt\n").as_deref(),
            Some("/a/Second-Brain")
        );
        assert_eq!(
            parse_gitdir("gitdir:C:\\a\\SB\\.git\\worktrees\\wt").as_deref(),
            Some("C:\\a\\SB")
        );
        assert_eq!(
            parse_gitdir("gitdir: /x/.git/worktrees/a/.git/worktrees/b").as_deref(),
            Some("/x")
        );
        assert_eq!(parse_gitdir("gitdir: /x/.git\n"), None);
        assert_eq!(parse_gitdir("outra coisa"), None);
    }

    #[test]
    fn main_root_sem_worktree_e_numa_worktree() {
        let d = tmp("root");
        fs::create_dir(d.join(".git")).unwrap();
        assert_eq!(main_root(&d), d);
        let wt = tmp("wt");
        fs::write(
            wt.join(".git"),
            "gitdir: /p/Second-Brain/.git/worktrees/wt\n",
        )
        .unwrap();
        assert_eq!(main_root(&wt), PathBuf::from("/p/Second-Brain"));
        let home = Path::new("/h");
        assert_eq!(
            memory_index(&wt, home),
            home.join(".claude/projects/-p-Second-Brain/memory/MEMORY.md")
        );
    }

    #[test]
    fn report_raiz_vazia_e_rc() {
        let d = tmp("vazia");
        let (out, rc) = report(&d, &d.join("nao-existe"));
        assert_eq!(rc, 0);
        assert_eq!(out, "fonte | bytes | carregado\nCLAUDE.md | 0 | sempre\nAGENTS.md | 0 | sempre\nMEMORY.md | 0 | sempre\ndescrições das skills | 0 | sempre\nTOTAL | 0 | limite 15360\n");
        fs::write(d.join("CLAUDE.md"), vec![b'x'; 2000]).unwrap();
        let (out, rc) = report(&d, &d.join("nao-existe"));
        assert_eq!(rc, 1);
        assert!(out.ends_with("FALHA: CLAUDE.md 2000 B > limite 1024 B\n"));
    }
}
