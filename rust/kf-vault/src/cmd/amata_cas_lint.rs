use crate::cmd::amata_pytext::{count_chars_before, py_strip, slice_chars, splitlines};
use fancy_regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

const PY: &str = "py";

const USAGE: &str = "Lint pré-resposta dos blocos ```cas de um ficheiro de sessão AMATA.";

struct Patterns {
    block: Regex,
    close: Regex,
    implicit: Vec<Regex>,
    arg_ok: Vec<Regex>,
    functions: Regex,
    letters: Regex,
    sqrt: Regex,
    log_call: Regex,
    jumps: Regex,
    inline_math: Regex,
    chain_split: Regex,
    cas_fence: Regex,
    answer: Regex,
    shown: Regex,
    numeric: Regex,
}

fn patterns() -> &'static Patterns {
    static CELL: OnceLock<Patterns> = OnceLock::new();
    CELL.get_or_init(|| {
        let re = |s: &str| Regex::new(s).unwrap();
        Patterns {
            block: re(r"^```cas\s*$"),
            close: re(r"^```\s*$"),
            implicit: vec![
                re(r"(?<![A-Za-z_\d.])\d+(?:\.\d+)?[A-Za-z(]"),
                re(r"\)\s*\("),
                re(r"\)\s*[A-Za-z0-9]"),
            ],
            arg_ok: vec![
                re(r"^[\d.*/()+-]+$"),
                re(r"^(?:[\d.]+\*)?[A-Za-z]\^2\+[\d.]+$"),
                re(r"^[\d.]+\+(?:[\d.]+\*)?[A-Za-z]\^2$"),
                re(r"^(?:[\d.]+\*)?(?:%e|e)\^(?:\(.*\)|[A-Za-z])\+[\d.]+$"),
                re(r"^(?:[\d.]+\*)?exp\(.*\)\+[\d.]+$"),
                re(r"^[\d.]+[+-](?:[\d.]+\*)?(?:sin|cos)\(x\)$"),
                re(r"^(?:[\d.]+\*)?(?:sin|cos)\(x\)[+-][\d.]+$"),
                re(r"^(?:[\d.]+\*)?u[+-][\d.]+$"),
                re(r"^[\d.]+\*u[+-][\d.]+$|^u[+-][\d.]+$"),
            ],
            functions: re(r"%e|pi|sin|cos|tan|exp|sqrt|log|abs|atan|asin|acos"),
            letters: re(r"[A-Za-z]"),
            sqrt: re(r"sqrt\(1-\("),
            log_call: re(r"(?<![A-Za-z_])log\("),
            jumps: re(r"(?i)\.\.\.|…|facilmente|etc\.|de cabeça|é imediato|como se vê|trivial"),
            inline_math: re(r"\$\$(.+?)\$\$|\$(.+?)\$"),
            chain_split: re(r"\\(?:Rightarrow|Leftrightarrow|implies)"),
            cas_fence: re(r"(?m)^```cas\s*$"),
            answer: re(r"(?m)^\*\*Resposta"),
            shown: re(r"[Pp]rimitiva|F\(x\)|F_\d|S_\d|S_n|\\sum|[Ss]oma|\]_\{"),
            numeric: re(r"^-?[\d.]+$"),
        }
    })
}

fn is_match(re: &Regex, text: &str) -> bool {
    re.is_match(text).unwrap_or(false)
}

fn is_constant(arg: &str) -> bool {
    let p = patterns();
    let stripped = p.functions.replace_all(arg, "");
    !is_match(&p.letters, &stripped)
}

fn argument(line: &[char], i: usize) -> (String, usize) {
    let mut depth = 0i64;
    for j in i..line.len() {
        if line[j] == '(' {
            depth += 1;
        } else if line[j] == ')' {
            depth -= 1;
            if depth == 0 {
                return (slice_chars(line, i + 1, j), j);
            }
        }
    }
    (slice_chars(line, i + 1, line.len()), line.len())
}

fn line_warnings(line: &str) -> Vec<String> {
    let p = patterns();
    let mut out = Vec::new();
    if line.contains("lg(") {
        out.push("`lg(` — usar `log(...)` (natural)".to_string());
    }
    if line.contains('\\') {
        out.push("barra invertida — o CAS não aceita LaTeX".to_string());
    }
    if p.implicit.iter().any(|r| is_match(r, line)) {
        out.push("falta `*` explícito (multiplicação implícita)".to_string());
    }
    if is_match(&p.sqrt, line) {
        out.push("`sqrt(1-(…)^2)` por expandir — usar o radicando expandido".to_string());
    }
    let chars: Vec<char> = line.chars().collect();
    for m in p.log_call.find_iter(line).flatten() {
        let open = count_chars_before(line, m.end()) - 1;
        let (arg, end) = argument(&chars, open);
        let tail2 = slice_chars(&chars, end + 1, end + 3);
        let tail3 = slice_chars(&chars, end + 1, end + 4);
        let squared = tail2 == "^2" || tail3 == ")^2";
        let compact = arg.replace(' ', "");
        if arg.starts_with("abs(")
            || squared
            || is_constant(&arg)
            || p.arg_ok.iter().any(|r| is_match(r, &compact))
        {
            continue;
        }
        if arg.contains("^2") && arg.contains(['+', '-']) {
            out.push(format!(
                "`log({arg})` sem `abs` — ERRO: radicando quadrático ⇒ `log(abs({arg}))` (regra 1)"
            ));
            continue;
        }
        out.push(format!(
            "`log({arg})` sem `abs` — confirmar se `{arg}` é visivelmente positivo"
        ));
    }
    out
}

fn max_equalities(line: &str) -> usize {
    let p = patterns();
    let mut best = 0;
    for caps in p.inline_math.captures_iter(line).flatten() {
        let body = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        let body = body.split("\\quad").next().unwrap_or("");
        let mut pos = 0;
        let mut segments = Vec::new();
        for m in p.chain_split.find_iter(body).flatten() {
            segments.push(&body[pos..m.start()]);
            pos = m.end();
        }
        segments.push(&body[pos..]);
        for seg in segments {
            best = best.max(seg.matches('=').count());
        }
    }
    best
}

fn step_warnings(text: &str) -> Vec<String> {
    let p = patterns();
    let mut out = Vec::new();
    let mut inside = false;
    for (idx, line) in splitlines(text).into_iter().enumerate() {
        let n = idx + 1;
        if line.starts_with("```") {
            inside = !inside;
            continue;
        }
        if inside || line.trim_start().starts_with('>') {
            continue;
        }
        if let Ok(Some(m)) = p.jumps.find(line) {
            out.push(format!("{n}: possível passo saltado («{}»)", m.as_str()));
        }
        let mx = max_equalities(line);
        if mx >= 3 {
            out.push(format!(
                "{n}: {mx} `=` na mesma cadeia — separar uma operação por igualdade"
            ));
        }
    }
    out
}

fn structure_warnings(text: &str) -> Vec<String> {
    let p = patterns();
    let mut out = Vec::new();
    if !text.contains("Fórmulas utilizadas") {
        out.push(
            "0: falta «Fórmulas utilizadas» (fórmula com nome antes de a aplicar)".to_string(),
        );
    }
    if !is_match(&p.cas_fence, text) {
        out.push("0: falta bloco ```cas (resposta em CAS por exercício)".to_string());
    }
    let expected = p.answer.find_iter(text).count().max(1);
    let found = text.matches("Verificação").count();
    if found < expected {
        out.push(format!(
            "0: {found} «Verificação» para {expected} exercício(s) — falta uma por exercício"
        ));
    }
    out
}

fn read_legacy(path: &str) -> Result<BTreeSet<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(splitlines(&text)
        .into_iter()
        .filter(|l| !py_strip(l).is_empty() && !l.starts_with('#'))
        .map(|l| py_strip(l).replace('\\', "/"))
        .collect())
}

fn verify(text: &str) -> Vec<String> {
    let p = patterns();
    let mut out = Vec::new();
    let mut inside = false;
    let mut group: Vec<(usize, String)> = Vec::new();
    let mut start = 0usize;
    let mut lines: Vec<String> = Vec::new();
    let mut snapshot = String::new();
    let mut work: Vec<String> = Vec::new();

    fn close_group(out: &mut Vec<String>, group: &[(usize, String)], snapshot: &str) {
        let p = patterns();
        let shown = is_match(&p.shown, snapshot);
        if !group.is_empty()
            && !shown
            && snapshot.contains("\\int")
            && group.iter().all(|(_, c)| is_match(&p.numeric, c))
        {
            out.push(format!(
                "{}: caixas cas só com valores numéricos — falta a primitiva/forma exata",
                group[0].0
            ));
        }
    }

    for (idx, line) in splitlines(text).into_iter().enumerate() {
        let n = idx + 1;
        if !inside {
            if line.starts_with("**Resposta") {
                close_group(&mut out, &group, &snapshot);
                group = Vec::new();
            }
            inside = is_match(&p.block, line);
            start = n;
            lines = Vec::new();
            if !inside {
                work.push(line.to_string());
            } else if group.is_empty() {
                snapshot = work.join("\n");
            }
        } else if is_match(&p.close, line) {
            inside = false;
            work = Vec::new();
            if lines.len() != 1 {
                out.push(format!(
                    "{start}: bloco cas com {} linhas — uma caixa do Moodle por bloco ```cas",
                    lines.len()
                ));
            }
            let content = lines
                .first()
                .map(|l| py_strip(l).to_string())
                .unwrap_or_default();
            group.push((start, content));
        } else {
            if !py_strip(line).is_empty() {
                lines.push(line.to_string());
            }
            for w in line_warnings(line) {
                out.push(format!("{n}: {w}"));
            }
        }
    }
    close_group(&mut out, &group, &snapshot);
    out
}

fn solver_warnings(path: &str) -> Result<Vec<String>, String> {
    let root = std::env::var("AMATA_ROOT")
        .unwrap_or_else(|_| crate::root::vault_root().to_string_lossy().into_owned());
    let script = Path::new(&root)
        .join("scripts")
        .join(format!("amata-cas-lint-solver.{PY}"));
    let output = Command::new("python")
        .arg("-I")
        .arg(&script)
        .arg(path)
        .output()
        .map_err(|e| format!("python: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect())
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn run_capture(args: &[String]) -> (String, String, i32) {
    let mut out = String::new();
    if args.is_empty() {
        out.push_str(USAGE);
        out.push('\n');
        return (out, String::new(), 2);
    }
    let steps = args.iter().any(|a| a == "--passos");
    let structure = args.iter().any(|a| a == "--estrutura");
    let solver = args.iter().any(|a| a == "--solver");
    let mut legacy = BTreeSet::new();
    for a in args {
        if let Some(path) = a.strip_prefix("--legado=") {
            match read_legacy(path) {
                Ok(set) => legacy = set,
                Err(e) => return (out, format!("{e}\n"), 1),
            }
        }
    }
    let files: Vec<&String> = args
        .iter()
        .filter(|a| {
            !matches!(a.as_str(), "--passos" | "--estrutura" | "--solver")
                && !a.starts_with("--legado=")
        })
        .collect();
    let mut total = 0;
    for path in files {
        let p = Path::new(path);
        if !p.is_file() {
            out.push_str(&format!("{path}: ficheiro não existe\n"));
            return (out, String::new(), 2);
        }
        let text = match fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => return (out, format!("{path}: {e}\n"), 1),
        };
        let mut extra = if steps {
            step_warnings(&text)
        } else {
            Vec::new()
        };
        let normalized = path.replace('\\', "/");
        if structure && !legacy.iter().any(|l| normalized.ends_with(l.as_str())) {
            extra.extend(structure_warnings(&text));
        }
        if solver {
            match solver_warnings(path) {
                Ok(w) => extra.extend(w),
                Err(e) => return (out, format!("{e}\n"), 1),
            }
        }
        let mut all = verify(&text);
        all.extend(extra);
        for w in all {
            out.push_str(&format!("{}:{w}\n", file_name(path)));
            total += 1;
        }
    }
    out.push_str(&format!("{total} aviso(s)\n"));
    (out, String::new(), if total > 0 { 1 } else { 0 })
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = run_capture(args);
    print!("{out}");
    eprint!("{err}");
    rc as u8
}
