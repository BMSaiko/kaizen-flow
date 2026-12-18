use std::path::{Path, PathBuf};

fn default_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_default();
            Path::new(&home).join("AppData").join("Local")
        });
    base.join("SafeExamBrowser").join("Logs")
}

fn trim_ws(line: &[u8]) -> &[u8] {
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c);
    let start = line.iter().position(|b| !is_ws(*b)).unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|b| !is_ws(*b))
        .map_or(start, |i| i + 1);
    &line[start..end]
}

fn split_lines_keepends(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    let mut start = 0;
    let mut i = 0;
    while i < data.len() {
        match data[i] {
            b'\n' | 0x0b | 0x0c | 0x1c | 0x1d | 0x1e => {
                out.push(data[start..=i].to_vec());
                i += 1;
                start = i;
            }
            b'\r' => {
                if i + 1 < data.len() && data[i + 1] == b'\n' {
                    out.push(data[start..=i + 1].to_vec());
                    i += 2;
                } else {
                    out.push(data[start..=i].to_vec());
                    i += 1;
                }
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < data.len() {
        out.push(data[start..].to_vec());
    }
    out
}

fn digits_at(line: &[u8], pos: usize, n: usize) -> Option<usize> {
    if pos + n > line.len() {
        return None;
    }
    for k in 0..n {
        if !line[pos + k].is_ascii_digit() {
            return None;
        }
    }
    Some(pos + n)
}

fn date_time_open(line: &[u8]) -> Option<usize> {
    let mut p = digits_at(line, 0, 4)?;
    if line.get(p) != Some(&b'-') {
        return None;
    }
    p = digits_at(line, p + 1, 2)?;
    if line.get(p) != Some(&b'-') {
        return None;
    }
    p = digits_at(line, p + 1, 2)?;
    if line.get(p) != Some(&b' ') {
        return None;
    }
    p += 1;
    let mut count = 0;
    while let Some(&b) = line.get(p) {
        if b.is_ascii_digit() || b == b'.' || b == b':' {
            count += 1;
            p += 1;
        } else {
            break;
        }
    }
    if count == 0 || line.get(p) != Some(&b' ') || line.get(p + 1) != Some(&b'[') {
        return None;
    }
    Some(p + 2)
}

fn word_at(line: &[u8], pos: usize) -> Option<usize> {
    let mut p = pos;
    let mut count = 0;
    while let Some(&b) = line.get(p) {
        if b.is_ascii_alphanumeric() || b == b'_' {
            count += 1;
            p += 1;
        } else {
            break;
        }
    }
    if count == 0 {
        None
    } else {
        Some(p)
    }
}

fn variant_at(line: &[u8], pos: usize) -> Option<usize> {
    for v in ["ERROR", "WARNING", "WARN"] {
        if line[pos..].starts_with(v.as_bytes()) && line.get(pos + v.len()) == Some(&b':') {
            return Some(pos + v.len() + 1);
        }
    }
    None
}

fn is_bad(line: &[u8]) -> bool {
    for i in 0..line.len() {
        if line[i] != b':' {
            continue;
        }
        for v in ["ERROR", "WARNING", "WARN"] {
            let after = i + 1;
            if line[after..].starts_with(v.as_bytes()) {
                let end = after + v.len();
                if line.get(end) == Some(&b':') || line.get(end) == Some(&b']') {
                    return true;
                }
            }
        }
    }
    if let Some(p) = date_time_open(line) {
        if let Some(w) = word_at(line, p) {
            if line.get(w) == Some(&b']')
                && line[w + 1..].starts_with(b" - ")
                && variant_at(line, w + 4).is_some()
            {
                return true;
            }
        }
    }
    false
}

fn is_header(line: &[u8]) -> bool {
    if line.first() == Some(&b'[') {
        let mut p = 1;
        let mut ok = true;
        let mut d = 0;
        while let Some(&b) = line.get(p) {
            if b.is_ascii_digit() {
                d += 1;
                p += 1;
            } else {
                break;
            }
        }
        if d == 0 || line.get(p) != Some(&b':') {
            ok = false;
        } else {
            p += 1;
            let mut d2 = 0;
            while let Some(&b) = line.get(p) {
                if b.is_ascii_digit() {
                    d2 += 1;
                    p += 1;
                } else {
                    break;
                }
            }
            if d2 == 0 || line.get(p) != Some(&b':') {
                ok = false;
            }
        }
        if ok {
            return true;
        }
    }
    date_time_open(line).is_some()
}

pub(crate) fn clean_lines(lines: &[Vec<u8>]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut kept: Vec<Vec<u8>> = vec![];
    let mut removed: Vec<Vec<u8>> = vec![];
    let mut dropping = false;
    let mut in_trace = false;
    for line in lines {
        let text = trim_ws(line);
        if is_bad(line) {
            dropping = true;
            in_trace = false;
        } else if is_header(line) || text.starts_with(b"#") || text.starts_with(b"/*") {
            dropping = false;
        } else if text.is_empty() {
            if dropping && in_trace {
                dropping = false;
                in_trace = false;
                removed.push(line.clone());
                continue;
            }
            dropping = false;
        } else if dropping {
            in_trace = true;
        }
        if dropping {
            removed.push(line.clone());
        } else {
            kept.push(line.clone());
        }
    }
    (kept, removed)
}

pub fn run(args: &[String]) -> u8 {
    let dir = crate::cli::valor(args, "--dir")
        .map(PathBuf::from)
        .unwrap_or_else(default_dir);
    let mut total = 0usize;
    let mut logs: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "log"))
            .collect(),
        Err(_) => {
            println!("total: 0");
            return 0;
        }
    };
    logs.sort();
    for path in &logs {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match std::fs::read(path) {
            Ok(data) => {
                let lines = split_lines_keepends(&data);
                let (kept, removed) = clean_lines(&lines);
                if !removed.is_empty() {
                    let mut out: Vec<u8> = vec![];
                    for k in &kept {
                        out.extend_from_slice(k);
                    }
                    if let Err(e) = std::fs::write(path, out) {
                        println!("AVISO {name}: ignorado ({e})");
                        continue;
                    }
                }
                total += removed.len();
                println!("{name}: {}", removed.len());
            }
            Err(e) => {
                println!("AVISO {name}: ignorado ({e})");
                continue;
            }
        }
    }
    println!("total: {total}");
    0
}

#[cfg(test)]
mod testes {
    use super::*;

    fn l(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    fn txt(v: &[Vec<u8>]) -> Vec<String> {
        v.iter()
            .map(|x| String::from_utf8_lossy(x).to_string())
            .collect()
    }

    const INFO: &str =
        "2026-10-10 17:08:48.834 [08] - INFO: Switching from log severity 'DEBUG' to 'ERROR'\n";
    const ERR: &str = "2026-10-10 17:12:17.121 [14] - ERROR: Lost connection\n";
    const TRACE: &str = "   at Foo.Bar()\n   at Baz()\n";
    const CHROMIUM: &str = "[1:2:1010/170908.956:ERROR:google_update_settings.cc(265)] Failed\n";
    const WARN: &str =
        "2026-10-10 17:08:42.253 [08] - WARNING: Application integrity is compromised!\n";

    #[test]
    fn remove_erro_aviso_e_stack_trace_mantem_resto() {
        let lines: Vec<Vec<u8>> = [INFO, ERR, TRACE, INFO, CHROMIUM, WARN]
            .iter()
            .map(|s| l(s))
            .collect();
        let (kept, removed) = clean_lines(&lines);
        assert_eq!(txt(&kept), vec![INFO, INFO]);
        assert_eq!(txt(&removed), vec![ERR, TRACE, CHROMIUM, WARN]);
    }

    #[test]
    fn estrutura_preservada() {
        let head = [
            "/* Safe Exam Browser, Version 3.9.0 */\n",
            "# Application started at 2026-10-22\n",
            "# Runtime-ID 1\n",
            "\n",
        ];
        let tail = [
            "\n",
            "### Session Terminated ###\n",
            "\n",
            "# Application terminated at 2026-10-22\n",
        ];
        let mid = [INFO, "\n", ERR, TRACE, "\n", INFO];
        let mut all: Vec<Vec<u8>> = vec![];
        for s in head.iter().chain(mid.iter()).chain(tail.iter()) {
            all.push(l(s));
        }
        let (kept, removed) = clean_lines(&all);
        let mut expect_kept: Vec<Vec<u8>> = vec![];
        for s in head
            .iter()
            .chain([INFO, "\n", INFO].iter())
            .chain(tail.iter())
        {
            expect_kept.push(l(s));
        }
        assert_eq!(txt(&kept), txt(&expect_kept));
        assert_eq!(txt(&removed), vec![ERR, TRACE, "\n"]);
    }

    #[test]
    fn erro_sem_trace_nao_remove_branco() {
        let lines: Vec<Vec<u8>> = [ERR, "\n", "# Application terminated at x\n"]
            .iter()
            .map(|s| l(s))
            .collect();
        let (kept, removed) = clean_lines(&lines);
        assert_eq!(txt(&kept), vec!["\n", "# Application terminated at x\n"]);
        assert_eq!(txt(&removed), vec![ERR]);
    }

    #[test]
    fn vazio() {
        let (kept, removed) = clean_lines(&[]);
        assert!(kept.is_empty() && removed.is_empty());
    }

    #[test]
    fn splitlines_rn_e_n() {
        let data = b"a\r\nb\nc\r\n".to_vec();
        assert_eq!(
            split_lines_keepends(&data),
            vec![l("a\r\n"), l("b\n"), l("c\r\n")]
        );
        assert!(split_lines_keepends(b"").is_empty());
        assert_eq!(split_lines_keepends(b"sem fim"), vec![l("sem fim")]);
    }

    #[test]
    fn main_idempotente() {
        let dir = std::env::temp_dir().join(format!("selog-clean-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a_Client.log");
        let content: String = [INFO, ERR, TRACE, INFO].concat().replace('\n', "\r\n");
        std::fs::write(&f, content.as_bytes()).unwrap();
        let args = vec!["--dir".to_string(), dir.to_string_lossy().to_string()];
        assert_eq!(run(&args), 0);
        assert_eq!(
            std::fs::read(&f).unwrap(),
            [INFO, INFO].concat().replace('\n', "\r\n").into_bytes()
        );
        assert_eq!(run(&args), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
