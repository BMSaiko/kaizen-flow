use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const VAULT: &str = "Second-Brain";
const AMATA: &str = "knowledge/references/academic/amata/2026_27";
const FIXTURES: &str = "scripts/amata_solver/fixtures";
const TEMPLATE_NEW_README: &str = "# 🧮 {et}\n\n## 📂 Sessões\n\n| Ficheiro | Exercícios | Método | Dificuldade |\n|----------|------------|--------|-------------|\n\nFormulário: [`formulas.md`](../../../formularios/cap{cap}/{pasta}/formulas.md)\n";
pub const USAGE: &str =
    "usage: kf amata-sessao [-h] [--sem-fixture] [--titulo TITULO] [--data DATA] [--abrir] et";

fn valid_et(et: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if let Some((a, b)) = et.split_once('.') {
        return digits(a) && digits(b);
    }
    for prefix in ["pi-", "ai-"] {
        if let Some(rest) = et.strip_prefix(prefix) {
            return digits(rest);
        }
    }
    false
}

fn py_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn folder_of(et: &str) -> Result<String, String> {
    if !valid_et(et) {
        return Err(format!(
            "ET inválido: {} (esperado 3.4, pi-1 ou ai-1)",
            py_repr(et)
        ));
    }
    if et.starts_with(|c: char| c.is_ascii_digit()) {
        Ok(format!("et-{et}"))
    } else {
        Ok(et.to_string())
    }
}

fn chapter_of(et: &str) -> i64 {
    if et.starts_with(|c: char| c.is_ascii_digit()) {
        return et
            .split('.')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
    }
    match et {
        "pi-1" | "ai-1" => 1,
        "pi-2" | "ai-2" => 2,
        "pi-3" | "ai-3" => 3,
        "pi-4" | "ai-4" => 4,
        _ => et
            .split('-')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
    }
}

fn block_of(et: &str) -> String {
    if et.starts_with(|c: char| c.is_ascii_digit()) {
        format!("et-{}.x", et.split('.').next().unwrap_or(""))
    } else if et.starts_with("ai") {
        "ai".to_string()
    } else {
        "cap1-pi1".to_string()
    }
}

fn next_n(folder: &Path) -> u64 {
    let mut max = 0;
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(num) = name
                .strip_prefix("sessao-")
                .and_then(|r| r.strip_suffix(".md"))
            {
                if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(n) = num.parse::<u64>() {
                        max = max.max(n);
                    }
                }
            }
        }
    }
    max + 1
}

pub(crate) fn obsidian_uri(relative: &str) -> String {
    let stem = relative
        .strip_suffix(".md")
        .unwrap_or(relative)
        .replace('\\', "/");
    let mut quoted = String::new();
    for b in stem.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') {
            quoted.push(b as char);
        } else {
            quoted.push_str(&format!("%{b:02X}"));
        }
    }
    format!("obsidian://open?vault={VAULT}&file={quoted}&paneType=tab")
}

fn read_text(path: &Path) -> std::io::Result<String> {
    let raw = fs::read_to_string(path)?;
    Ok(raw.replace("\r\n", "\n").replace('\r', "\n"))
}

fn update_readme(folder: &Path, et: &str, n: u64, title: &str) -> Result<(), String> {
    let file = folder.join("README.md");
    if !file.exists() {
        let name = folder
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let content = TEMPLATE_NEW_README
            .replace("{et}", et)
            .replace("{pasta}", &name)
            .replace("{cap}", &chapter_of(et).to_string());
        fs::write(&file, content).map_err(|e| e.to_string())?;
    }
    let text = read_text(&file).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let row = format!("| [`sessao-{n}.md`](./sessao-{n}.md) | {title} | | 🟡 |");
    let last = lines.iter().rposition(|l| l.starts_with("| [`sessao-"));
    let pos = match last {
        Some(i) => i + 1,
        None => lines
            .iter()
            .position(|l| l.starts_with("|---"))
            .map(|i| i + 1)
            .unwrap_or(lines.len()),
    };
    lines.insert(pos, row);
    fs::write(&file, lines.join("\n")).map_err(|e| e.to_string())
}

fn update_panel(amata: &Path, et: &str, n: u64, date: &str) -> Result<(), String> {
    let file = amata.join("progresso.md");
    if !file.exists() {
        return Ok(());
    }
    let text = read_text(&file).map_err(|e| e.to_string())?;
    let marker = "## 🕒 Últimas sessões\n\n";
    if !text.contains(marker) {
        return Ok(());
    }
    let label = if et.starts_with(|c: char| c.is_ascii_digit()) {
        format!("ET {et}")
    } else {
        et.to_uppercase()
    };
    let short: String = date.chars().take(5).collect();
    let line = format!(
        "- {short} — {label} s{n}: (por preencher) → [[progresso/{}]]\n",
        block_of(et)
    );
    let replaced = text.replacen(marker, &format!("{marker}{line}"), 1);
    fs::write(&file, replaced).map_err(|e| e.to_string())
}

fn today() -> String {
    if let Ok(out) = Command::new("date")
        .arg("+%d/%m/%Y")
        .stderr(Stdio::null())
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && s.len() == 10 {
            return s;
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{day:02}/{month:02}/{year}")
}

pub fn create(root: &Path, et: &str, date: Option<&str>, title: &str) -> Result<PathBuf, String> {
    let folder_name = folder_of(et)?;
    let date = date.map(str::to_string).unwrap_or_else(today);
    let amata = root.join(AMATA);
    let folder = amata
        .join("exercicios")
        .join(format!("cap{}", chapter_of(et)))
        .join(&folder_name);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let n = next_n(&folder);
    let target = folder.join(format!("sessao-{n}.md"));
    if target.exists() {
        return Err(target.display().to_string());
    }
    let template_path = root.join("_templates").join("amata-sessao.md");
    let mut template = read_text(&template_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!(
                "[Errno 2] No such file or directory: {}",
                py_repr(&template_path.display().to_string())
            )
        } else {
            e.to_string()
        }
    })?;
    for (key, value) in [
        ("{et}", et),
        ("{n}", &n.to_string()),
        ("{titulo}", title),
        ("{data}", &date),
    ] {
        template = template.replace(key, value);
    }
    fs::write(&target, template).map_err(|e| e.to_string())?;
    update_readme(&folder, et, n, title)?;
    update_panel(&amata, et, n, &date)?;
    Ok(target)
}

fn open_in_obsidian(root: &Path, target: &Path) {
    let relative = target
        .strip_prefix(root)
        .unwrap_or(target)
        .to_string_lossy()
        .replace('\\', "/");
    let uri = obsidian_uri(&relative);
    let _ = if cfg!(windows) {
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("Start-Process '{uri}'")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    } else {
        Command::new("xdg-open")
            .arg(&uri)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    };
}

fn root_dir() -> PathBuf {
    match std::env::var("AMATA_ROOT") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => crate::root::vault_root(),
    }
}

struct Args {
    et: String,
    title: String,
    date: Option<String>,
    open: bool,
    no_fixture: bool,
}

fn parse(args: &[String]) -> Result<Option<Args>, String> {
    let mut et: Option<String> = None;
    let mut title = "(título)".to_string();
    let mut date = None;
    let mut open = false;
    let mut no_fixture = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (a, None),
        };
        match flag {
            "-h" | "--help" => return Ok(None),
            "--abrir" => open = true,
            "--sem-fixture" => no_fixture = true,
            "--titulo" | "--data" => {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("argument {flag}: expected one argument"))?
                    }
                };
                if flag == "--titulo" {
                    title = value;
                } else {
                    date = Some(value);
                }
            }
            f if f.starts_with('-') && f.len() > 1 => {
                return Err(format!("unrecognized arguments: {a}"))
            }
            _ => {
                if et.is_some() {
                    return Err(format!("unrecognized arguments: {a}"));
                }
                et = Some(a.to_string());
            }
        }
        i += 1;
    }
    let et = et.ok_or_else(|| "the following arguments are required: et".to_string())?;
    Ok(Some(Args {
        et,
        title,
        date,
        open,
        no_fixture,
    }))
}

fn run_capture(args: &[String]) -> (String, String, i32) {
    let parsed = match parse(args) {
        Ok(Some(p)) => p,
        Ok(None) => return (format!("{USAGE}\n\nCria a próxima sessão de exercícios AMATA (`sessao-N+1.md`) a partir de `_templates/amata-sessao.md`.\n"), String::new(), 0),
        Err(e) => return (String::new(), format!("{USAGE}\nkf amata-sessao: error: {e}\n"), 2),
    };
    let root = root_dir();
    if !parsed.no_fixture {
        match folder_of(&parsed.et) {
            Err(e) => return (format!("erro: {e}\n"), String::new(), 1),
            Ok(folder) => {
                let fixture = Path::new(FIXTURES).join(format!("{folder}.jsonl"));
                if !root.join(&fixture).exists() {
                    return (
                        format!(
                            "erro: ET sem fixture do solver ({}); criar módulo + fixture (python -I scripts/amata_solver test) ou usar --sem-fixture\n",
                            fixture.display()
                        ),
                        String::new(),
                        2,
                    );
                }
            }
        }
    }
    match create(&root, &parsed.et, parsed.date.as_deref(), &parsed.title) {
        Ok(target) => {
            let out = format!("{}\n", target.display());
            if parsed.open {
                open_in_obsidian(&root, &target);
            }
            (out, String::new(), 0)
        }
        Err(e) => (format!("erro: {e}\n"), String::new(), 1),
    }
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = run_capture(args);
    print!("{out}");
    eprint!("{err}");
    rc as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_et_accepts_known_shapes() {
        assert!(valid_et("3.4") && valid_et("pi-1") && valid_et("ai-12"));
        assert!(!valid_et("3.") && !valid_et("pi-") && !valid_et("x") && !valid_et("3.4.5"));
    }

    #[test]
    fn chapter_and_block_follow_the_python_tables() {
        assert_eq!(chapter_of("5.2"), 5);
        assert_eq!(chapter_of("pi-3"), 3);
        assert_eq!(chapter_of("ai-9"), 9);
        assert_eq!(block_of("5.2"), "et-5.x");
        assert_eq!(block_of("ai-1"), "ai");
        assert_eq!(block_of("pi-1"), "cap1-pi1");
    }

    #[test]
    fn obsidian_uri_percent_encodes_the_path() {
        assert_eq!(
            obsidian_uri("a b/é.md"),
            "obsidian://open?vault=Second-Brain&file=a%20b%2F%C3%A9&paneType=tab"
        );
    }

    #[test]
    fn create_numbers_after_the_highest_session() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("_templates")).unwrap();
        fs::write(
            dir.path().join("_templates/amata-sessao.md"),
            "{et} {n} {titulo} {data}",
        )
        .unwrap();
        let folder = dir.path().join(AMATA).join("exercicios/cap3/et-3.4");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("sessao-4.md"), "x").unwrap();
        let target = create(dir.path(), "3.4", Some("03/12/2026"), "T").unwrap();
        assert!(target.ends_with("sessao-5.md"));
        assert_eq!(fs::read_to_string(target).unwrap(), "3.4 5 T 03/12/2026");
        assert!(folder.join("README.md").is_file());
    }

    #[test]
    fn create_rejects_invalid_et() {
        let dir = tempfile::tempdir().unwrap();
        assert!(create(dir.path(), "zz", Some("01/01/2026"), "T")
            .unwrap_err()
            .contains("ET inválido"));
    }
}
