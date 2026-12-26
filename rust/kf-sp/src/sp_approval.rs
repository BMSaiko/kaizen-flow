use jiff::Timestamp;
use regex::Regex;
use std::fs;
use std::path::Path;

pub const SINCE: &str = "2026-11-13";
pub const MIN_ROUNDS: i64 = 1;

pub fn pending(date: &str, approved: &str, origin: &str) -> bool {
    if date.is_empty() || date < SINCE {
        return false;
    }
    approved.is_empty() && origin.is_empty()
}

pub fn eight_sections(text: &str) -> bool {
    let re = Regex::new(r"(?m)^## (\d)\.").expect("valid regex");
    let marks: Vec<(usize, usize, String)> = re
        .captures_iter(text)
        .map(|c| {
            let m = c.get(0).expect("match");
            (m.start(), m.end(), c[1].to_string())
        })
        .collect();
    let mut bodies = std::collections::HashMap::new();
    for (i, (_, end, n)) in marks.iter().enumerate() {
        let stop = marks.get(i + 1).map_or(text.len(), |m| m.0);
        bodies.insert(n.clone(), &text[*end..stop]);
    }
    (1..=8).all(|n| {
        bodies.get(&n.to_string()).is_some_and(|b| {
            let rest = b.split_once('\n').map_or(*b, |(_, r)| r);
            !rest.trim().is_empty()
        })
    })
}

pub fn now() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn split_keep(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_string).collect()
}

pub fn write_fields(path: &Path, fields: &[(&str, String)]) -> Result<bool, String> {
    let original = fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(original.clone()).map_err(|e| e.to_string())?;
    let mut lines = split_keep(&text);
    let mut end = (1..lines.len())
        .find(|&i| lines[i].trim() == "---")
        .ok_or_else(|| "frontmatter sem fecho".to_string())?;
    let first = &lines[0];
    let eol = {
        let tail = &first[first.trim_end_matches(['\r', '\n']).len()..];
        if tail.is_empty() {
            "\n".to_string()
        } else {
            tail.to_string()
        }
    };
    for (key, value) in fields {
        let new = format!("{key}: {value}{eol}");
        let prefix = format!("{key}:");
        match (1..end).find(|&i| lines[i].starts_with(&prefix)) {
            Some(i) => lines[i] = new,
            None => {
                lines.insert(end, new);
                end += 1;
            }
        }
    }
    if lines.concat().as_bytes() == original.as_slice() {
        return Ok(false);
    }
    if let Some(i) = (1..end).find(|&i| lines[i].starts_with("updated:")) {
        lines[i] = format!("updated: {}{eol}", now());
    }
    fs::write(path, lines.concat().as_bytes()).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_rules() {
        assert!(pending("2026-11-13", "", ""));
        assert!(!pending("2026-11-12", "", ""));
        assert!(!pending("2026-11-13", "x", ""));
        assert!(!pending("2026-11-13", "", "auditar:x"));
        assert!(!pending("", "", ""));
    }

    #[test]
    fn eight_sections_needs_all_bodies() {
        let full: String = (1..=8)
            .map(|n| format!("## {n}. S\ntexto {n}\n"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(eight_sections(&full));
        assert!(!eight_sections(&full.replace("texto 5", "")));
        assert!(!eight_sections("# corpo\n"));
    }

    #[test]
    fn write_fields_keeps_crlf_and_is_idempotent() {
        let dir = kf_test::scratch(&format!("kf-aprov-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.md");
        fs::write(
            &p,
            "---\r\nslug: a\r\nupdated: 2026-01-01T00:00:00Z\r\n---\r\ncorpo\r\n",
        )
        .unwrap();
        assert!(write_fields(&p, &[("grill", "2".to_string())]).unwrap());
        let raw = fs::read_to_string(&p).unwrap();
        assert!(raw.contains("grill: 2\r\n") && !raw.contains("updated: 2026-01-01"));
        assert!(raw.replace("\r\n", "").find('\n').is_none());
        let before = fs::read(&p).unwrap();
        assert!(!write_fields(&p, &[("grill", "2".to_string())]).unwrap());
        assert_eq!(before, fs::read(&p).unwrap());
        fs::remove_dir_all(&dir).ok();
    }
}
