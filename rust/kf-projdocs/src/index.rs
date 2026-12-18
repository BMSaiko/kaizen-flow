use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Agents,
    Scope,
    Development,
    FeatureMap,
    Adr,
    Glossary,
    Requirement,
    Doc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub source: Source,
    pub ids: Vec<String>,
    pub paths: Vec<String>,
    pub terms: Vec<String>,
    pub words: Vec<String>,
}

pub(crate) fn is_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with(".env")
        || name.starts_with("secrets.")
        || name.starts_with(".secrets")
        || name.starts_with("id_rsa")
        || [".key", ".pem", ".p12", ".pfx"]
            .iter()
            .any(|e| name.ends_with(e))
}

pub fn read(root: &Path, rel: &str) -> Option<String> {
    if is_secret(rel) {
        return None;
    }
    std::fs::read_to_string(root.join(rel)).ok()
}

pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(|w| w.to_lowercase())
        .collect();
    out.sort();
    out.dedup();
    out
}

pub(crate) fn backticked(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut parts = line.split('`');
    parts.next();
    while let Some(inner) = parts.next() {
        if !inner.is_empty() {
            out.push(inner.to_string());
        }
        if parts.next().is_none() {
            break;
        }
    }
    out
}

pub(crate) fn requirement_ids(line: &str) -> Vec<String> {
    let bytes: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0 || !bytes[i - 1].is_alphanumeric();
        if boundary {
            let mut j = i;
            if bytes[j..].starts_with(&['N', 'F', 'R']) {
                j += 3;
            } else if bytes[j..].starts_with(&['F', 'R']) {
                j += 2;
            } else {
                i += 1;
                continue;
            }
            if j < bytes.len() && bytes[j] == '-' {
                j += 1;
            }
            let digits = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > digits {
                let prefix: String = bytes[i..digits]
                    .iter()
                    .filter(|c| c.is_alphabetic())
                    .collect();
                let number: String = bytes[digits..j].iter().collect();
                out.push(format!("{prefix}-{}", number.trim_start_matches('0')));
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out.sort();
    out.dedup();
    out
}

pub(crate) fn normalize_id(raw: &str) -> Option<String> {
    requirement_ids(raw).into_iter().next()
}

pub(crate) fn table_cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.starts_with('|') {
        return None;
    }
    let inner = t.trim_start_matches('|').trim_end_matches('|');
    let cells: Vec<String> = inner.split('|').map(|c| c.trim().to_string()).collect();
    if cells
        .iter()
        .all(|c| c.chars().all(|x| x == '-' || x == ':'))
    {
        return None;
    }
    Some(cells)
}

pub(crate) fn heading_level(line: &str) -> Option<usize> {
    let n = line.chars().take_while(|c| *c == '#').count();
    (n > 0 && line[n..].starts_with(' ')).then_some(n)
}

pub fn section(text: &str, name: &str) -> Vec<(usize, String)> {
    let wanted = name.to_lowercase();
    let mut out = Vec::new();
    let mut level = 0;
    let mut inside = false;
    let mut fence = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence {
            if let Some(l) = heading_level(line) {
                if inside && l <= level {
                    break;
                }
                if !inside && line[l..].trim().to_lowercase().contains(&wanted) {
                    inside = true;
                    level = l;
                    continue;
                }
            }
        }
        if inside {
            out.push((i + 1, line.to_string()));
        }
    }
    out
}

fn whole(root: &Path, rel: &str, source: Source) -> Option<Entry> {
    let text = read(root, rel)?;
    let end = text.lines().count().max(1);
    let title = text.lines().next().unwrap_or("");
    Some(Entry {
        path: rel.to_string(),
        start: 1,
        end,
        source,
        ids: Vec::new(),
        paths: Vec::new(),
        terms: Vec::new(),
        words: words(title),
    })
}

fn feature_rows(root: &Path, out: &mut Vec<Entry>) {
    let rel = "docs/feature-map.md";
    let Some(text) = read(root, rel) else {
        return;
    };
    let mut header: Option<Vec<String>> = None;
    for (i, line) in text.lines().enumerate() {
        let Some(cells) = table_cells(line) else {
            continue;
        };
        let Some(h) = &header else {
            if cells.first().map(|c| c.to_lowercase()) == Some("feature".to_string()) {
                header = Some(cells);
            }
            continue;
        };
        let mut paths = Vec::new();
        let mut ids = Vec::new();
        for (idx, cell) in cells.iter().enumerate() {
            let name = h.get(idx).map(|s| s.to_lowercase()).unwrap_or_default();
            if matches!(name.as_str(), "code" | "tests" | "data" | "api") {
                for p in backticked(cell) {
                    if p.contains('/') || p.contains('.') {
                        paths.push(p.trim_end_matches('/').to_string());
                    }
                    if name == "api" {
                        ids.push(p.to_lowercase());
                    }
                }
            }
            if name == "sp" && !cell.is_empty() && cell != "none" && cell != "-" {
                ids.push(cell.trim_matches('`').to_lowercase());
            }
            if name == "events" {
                for p in backticked(cell) {
                    ids.push(p.to_lowercase());
                }
            }
        }
        ids.extend(requirement_ids(line));
        out.push(Entry {
            path: rel.to_string(),
            start: i + 1,
            end: i + 1,
            source: Source::FeatureMap,
            ids,
            paths,
            terms: Vec::new(),
            words: words(cells.first().map(String::as_str).unwrap_or("")),
        });
    }
}

fn adrs(root: &Path, out: &mut Vec<Entry>) {
    let dir = root.join("docs/adr");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".md") && n.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .collect();
    names.sort();
    for name in names {
        let rel = format!("docs/adr/{name}");
        let Some(text) = read(root, &rel) else {
            continue;
        };
        let number: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
        let mut ids = vec![format!("adr-{}", number.trim_start_matches('0'))];
        ids.push(format!("adr {}", number.trim_start_matches('0')));
        ids.push(number);
        let title = text.lines().next().unwrap_or("").to_string();
        out.push(Entry {
            path: rel,
            start: 1,
            end: text.lines().count().max(1),
            source: Source::Adr,
            ids,
            paths: Vec::new(),
            terms: Vec::new(),
            words: words(&format!("{title} {}", name.trim_end_matches(".md"))),
        });
    }
}

fn glossary(root: &Path, out: &mut Vec<Entry>) {
    let rel = "docs/glossary.md";
    let Some(text) = read(root, rel) else {
        return;
    };
    let mut seen_header = false;
    for (i, line) in text.lines().enumerate() {
        let Some(cells) = table_cells(line) else {
            continue;
        };
        if !seen_header {
            seen_header = true;
            continue;
        }
        let Some(term) = cells.first().filter(|t| !t.is_empty()) else {
            continue;
        };
        out.push(Entry {
            path: rel.to_string(),
            start: i + 1,
            end: i + 1,
            source: Source::Glossary,
            ids: Vec::new(),
            paths: Vec::new(),
            terms: vec![term.to_lowercase()],
            words: Vec::new(),
        });
    }
}

fn requirements(root: &Path, out: &mut Vec<Entry>) {
    let rel = "docs/requirements.md";
    let Some(text) = read(root, rel) else {
        return;
    };
    for (i, line) in text.lines().enumerate() {
        let ids = requirement_ids(line);
        if ids.is_empty() {
            continue;
        }
        out.push(Entry {
            path: rel.to_string(),
            start: i + 1,
            end: i + 1,
            source: Source::Requirement,
            ids,
            paths: Vec::new(),
            terms: Vec::new(),
            words: words(line),
        });
    }
}

pub(crate) fn scope_path(root: &Path) -> Option<&'static str> {
    ["docs/scope.md", "docs/mvp.md"]
        .into_iter()
        .find(|p| root.join(p).is_file())
}

fn docs(root: &Path, out: &mut Vec<Entry>) {
    let Ok(rd) = std::fs::read_dir(root.join("docs")) else {
        return;
    };
    let mut names: Vec<String> = rd
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    for name in names {
        let rel = format!("docs/{name}");
        if is_secret(&rel) || out.iter().any(|e| e.path == rel) {
            continue;
        }
        if let Some(mut e) = whole(root, &rel, Source::Doc) {
            e.words.extend(words(name.trim_end_matches(".md")));
            out.push(e);
        }
    }
}

pub fn build(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    out.extend(whole(root, "AGENTS.md", Source::Agents));
    if let Some(p) = scope_path(root) {
        out.extend(whole(root, p, Source::Scope));
    }
    out.extend(whole(root, "docs/development.md", Source::Development));
    feature_rows(root, &mut out);
    adrs(root, &mut out);
    glossary(root, &mut out);
    requirements(root, &mut out);
    docs(root, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        std::fs::create_dir_all(r.join("docs/adr")).unwrap();
        std::fs::write(r.join("AGENTS.md"), "# Agents\n").unwrap();
        std::fs::write(r.join("docs/mvp.md"), "# MVP\n\n## Out of scope\n\n- TMS\n").unwrap();
        std::fs::write(
            r.join("docs/feature-map.md"),
            "# Map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n| Trust score | wip | `src/trust/` | `tests/trust.rs` | `GET /v1/trust` | none | `trust.updated` | poc-core |\n",
        )
        .unwrap();
        std::fs::write(
            r.join("docs/glossary.md"),
            "# Glossary\n\n| Term | Meaning |\n|---|---|\n| Carrier | moves goods |\n",
        )
        .unwrap();
        std::fs::write(
            r.join("docs/requirements.md"),
            "# R\n\n| FR-01 | login |\n| NFR-2 | speed |\n",
        )
        .unwrap();
        std::fs::write(r.join("docs/adr/0003-outbox.md"), "# 0003 Outbox\n").unwrap();
        std::fs::write(r.join(".env"), "A=1\n").unwrap();
        t
    }

    #[test]
    fn builds_entries_from_every_source() {
        let t = repo();
        let e = build(t.path());
        let has = |s: Source| e.iter().any(|x| x.source == s);
        assert!(has(Source::Agents));
        assert!(has(Source::Scope));
        assert!(has(Source::FeatureMap));
        assert!(has(Source::Adr));
        assert!(has(Source::Glossary));
        assert!(has(Source::Requirement));
        assert!(!has(Source::Development));
    }

    #[test]
    fn feature_row_carries_paths_and_ids() {
        let t = repo();
        let e = build(t.path());
        let row = e.iter().find(|x| x.source == Source::FeatureMap).unwrap();
        assert_eq!(row.start, 5);
        assert!(row.paths.contains(&"src/trust".to_string()));
        assert!(row.paths.contains(&"tests/trust.rs".to_string()));
        assert!(row.ids.contains(&"poc-core".to_string()));
        assert!(row.ids.contains(&"trust.updated".to_string()));
    }

    #[test]
    fn requirement_ids_are_normalized() {
        assert_eq!(
            requirement_ids("FR-01 and NFR-2, fr 3"),
            vec!["FR-1", "NFR-2"]
        );
        assert_eq!(normalize_id("nfr-007"), None);
        assert_eq!(normalize_id("NFR-007"), Some("NFR-7".to_string()));
        assert!(requirement_ids("FRAME 10").is_empty());
    }

    #[test]
    fn secrets_are_never_read() {
        let t = repo();
        assert!(read(t.path(), ".env").is_none());
        assert!(read(t.path(), "docs/x.pem").is_none());
        assert!(is_secret("a/secrets.toml"));
        assert!(is_secret("id_rsa.pub"));
        assert!(!is_secret("docs/glossary.md"));
    }

    #[test]
    fn section_stops_at_the_next_heading_of_same_level() {
        let text = "# T\n## Out of scope\n- a\n- b\n## Next\n- c\n";
        let s = section(text, "out of scope");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].0, 3);
    }

    #[test]
    fn adr_ids_cover_number_forms() {
        let t = repo();
        let e = build(t.path());
        let adr = e.iter().find(|x| x.source == Source::Adr).unwrap();
        assert!(adr.ids.contains(&"adr-3".to_string()));
        assert!(adr.ids.contains(&"0003".to_string()));
    }

    #[test]
    fn empty_repo_has_no_entries() {
        let t = tempfile::tempdir().unwrap();
        assert!(build(t.path()).is_empty());
    }
}
