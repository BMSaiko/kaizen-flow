use crate::index::{self, build, normalize_id, Entry, Source};
use serde::Serialize;
use std::path::Path;

pub const DEFAULT_BUDGET: usize = 60_000;

const SCORE_PATH_EXACT: u32 = 1000;
const SCORE_PATH_NEAR: u32 = 900;
const SCORE_ID: u32 = 500;
const SCORE_MODULE: u32 = 300;
const SCORE_TERM: u32 = 150;
const SCORE_WORD: u32 = 10;
const SCORE_GATE: u32 = 20;
const STOP: [&str; 24] = [
    "the", "and", "for", "with", "that", "this", "from", "into", "add", "fix", "use", "all", "are",
    "not", "but", "can", "has", "have", "was", "will", "when", "then", "than", "its",
];
const GATE_WORDS: [&str; 6] = ["test", "tests", "gate", "gates", "lint", "build"];

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub task: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pick {
    pub path: String,
    pub lines: [usize; 2],
    pub why: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scored {
    pub entry: Entry,
    pub score: u32,
    pub why: String,
}

fn tokens(text: &str) -> Vec<String> {
    index::words(text)
        .into_iter()
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

fn contains_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(needle) {
        let a = from + pos;
        let b = a + needle.len();
        let before = haystack[..a].chars().next_back();
        let after = haystack[b..].chars().next();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if edge(before) && edge(after) {
            return true;
        }
        from = a + needle.chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn norm_path(p: &str) -> String {
    p.trim()
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

pub fn score(
    entry: &Entry,
    query: &Query,
    lowered: &str,
    qwords: &[String],
    qids: &[String],
) -> (u32, String) {
    let mut total = 0;
    let mut why: Vec<String> = Vec::new();
    let mut best_path = 0;
    let mut best_why = String::new();
    for q in &query.paths {
        let q = norm_path(q);
        for p in &entry.paths {
            let value = if &q == p {
                SCORE_PATH_EXACT
            } else if q.starts_with(&format!("{p}/")) || p.starts_with(&format!("{q}/")) {
                SCORE_PATH_NEAR
            } else {
                0
            };
            if value > best_path {
                best_path = value;
                best_why = format!("path {p}");
            }
        }
        if entry.source != Source::FeatureMap && entry.path == q {
            best_path = best_path.max(SCORE_PATH_EXACT);
            best_why = format!("path {q}");
        }
    }
    if best_path > 0 {
        total += best_path;
        why.push(best_why);
    }
    let hit_id = entry
        .ids
        .iter()
        .find(|id| qids.contains(id) || (id.len() >= 4 && contains_phrase(lowered, id)));
    if let Some(id) = hit_id {
        total += SCORE_ID;
        why.push(format!("id {id}"));
    }
    let module = entry.paths.iter().find_map(|p| {
        p.split('/')
            .map(|c| {
                c.trim_end_matches(".rs")
                    .trim_end_matches(".ts")
                    .to_lowercase()
            })
            .find(|c| c.len() >= 3 && qwords.contains(c))
    });
    if let Some(m) = module {
        total += SCORE_MODULE;
        why.push(format!("module {m}"));
    }
    if let Some(t) = entry.terms.iter().find(|t| contains_phrase(lowered, t)) {
        total += SCORE_TERM;
        why.push(format!("term {t}"));
    }
    let overlap: Vec<&String> = entry.words.iter().filter(|w| qwords.contains(w)).collect();
    if !overlap.is_empty() {
        total += SCORE_WORD * overlap.len() as u32;
        let list: Vec<&str> = overlap.iter().take(3).map(|s| s.as_str()).collect();
        why.push(format!("words {}", list.join(",")));
    }
    if entry.source == Source::Development
        && qwords.iter().any(|w| GATE_WORDS.contains(&w.as_str()))
    {
        total += SCORE_GATE;
        why.push("gates".to_string());
    }
    (total, why.join("; "))
}

pub(crate) fn rank(entries: &[Entry], query: &Query) -> Vec<Scored> {
    let lowered = query.task.to_lowercase();
    let qwords = tokens(&query.task);
    let mut qids: Vec<String> = Vec::new();
    for w in lowered.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '.');
        if let Some(id) = normalize_id(&w.to_uppercase()) {
            qids.push(id.to_lowercase());
            qids.push(id);
        }
    }
    for pair in lowered.split_whitespace().collect::<Vec<_>>().windows(2) {
        if pair[0] == "adr" {
            let n: String = pair[1].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !n.is_empty() {
                let n = n.trim_start_matches('0');
                qids.push(format!("adr-{n}"));
                qids.push(format!("adr {n}"));
            }
        }
    }
    let mut out: Vec<Scored> = entries
        .iter()
        .filter_map(|e| {
            let (s, why) = score(e, query, &lowered, &qwords, &qids);
            (s > 0).then(|| Scored {
                entry: e.clone(),
                score: s,
                why,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.entry.path.cmp(&b.entry.path))
            .then_with(|| a.entry.start.cmp(&b.entry.start))
    });
    out
}

fn range_bytes(root: &Path, path: &str, start: usize, end: usize) -> usize {
    index::read(root, path).map_or(0, |t| {
        t.lines()
            .enumerate()
            .filter(|(i, _)| i + 1 >= start && *i < end)
            .map(|(_, l)| l.len() + 1)
            .sum()
    })
}

fn pinned(entries: &[Entry]) -> Vec<Scored> {
    let mut out = Vec::new();
    for source in [Source::Agents, Source::Scope] {
        if let Some(e) = entries.iter().find(|e| e.source == source) {
            out.push(Scored {
                entry: e.clone(),
                score: u32::MAX,
                why: "always".to_string(),
            });
        }
    }
    out
}

pub(crate) fn merge(root: &Path, mut picks: Vec<Pick>) -> Vec<Pick> {
    let mut out: Vec<Pick> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    for p in &picks {
        if !order.contains(&p.path) {
            order.push(p.path.clone());
        }
    }
    picks.sort_by(|a, b| a.path.cmp(&b.path).then(a.lines[0].cmp(&b.lines[0])));
    for p in picks {
        if let Some(last) = out.last_mut() {
            if last.path == p.path && p.lines[0] <= last.lines[1] + 1 {
                last.lines[1] = last.lines[1].max(p.lines[1]);
                last.bytes = range_bytes(root, &last.path, last.lines[0], last.lines[1]);
                if !last.why.contains(&p.why) {
                    last.why = format!("{}; {}", last.why, p.why);
                }
                continue;
            }
        }
        out.push(p);
    }
    out.sort_by_key(|p| {
        order
            .iter()
            .position(|o| *o == p.path)
            .unwrap_or(usize::MAX)
    });
    out
}

pub fn select(root: &Path, query: &Query, budget: usize) -> Vec<Pick> {
    let entries = build(root);
    let mut chosen: Vec<Pick> = Vec::new();
    let mut used = 0;
    let take = |s: &Scored, force: bool, used: &mut usize, chosen: &mut Vec<Pick>| {
        let bytes = range_bytes(root, &s.entry.path, s.entry.start, s.entry.end);
        if !force && *used + bytes > budget {
            return;
        }
        *used += bytes;
        chosen.push(Pick {
            path: s.entry.path.clone(),
            lines: [s.entry.start, s.entry.end],
            why: s.why.clone(),
            bytes,
        });
    };
    let pins = pinned(&entries);
    for s in &pins {
        take(s, true, &mut used, &mut chosen);
    }
    for s in rank(&entries, query) {
        if pins.iter().any(|p| p.entry == s.entry) {
            continue;
        }
        take(&s, false, &mut used, &mut chosen);
    }
    if chosen.len() <= pins.len() {
        return chosen;
    }
    let (head, tail) = chosen.split_at(pins.len());
    let mut out = head.to_vec();
    out.extend(merge(root, tail.to_vec()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        std::fs::create_dir_all(r.join("docs/adr")).unwrap();
        std::fs::write(r.join("AGENTS.md"), "# Agents\n- rule\n").unwrap();
        std::fs::write(r.join("docs/mvp.md"), "# MVP\n").unwrap();
        std::fs::write(
            r.join("docs/development.md"),
            "# Development guide\n## Gates\ncargo test\n",
        )
        .unwrap();
        std::fs::write(
            r.join("docs/feature-map.md"),
            "# Map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n| Trust score | wip | `src/trust/` | `tests/trust.rs` | `GET /v1/trust` | none | `trust.updated` | poc-core |\n| Matching by distance | wip | `src/matching/` | `tests/matching.rs` | none | none | none | poc-api |\n| Billing | planned | `src/billing/` | none | none | none | none | poc-pay |\n",
        )
        .unwrap();
        std::fs::write(
            r.join("docs/glossary.md"),
            "# Glossary\n\n| Term | Meaning |\n|---|---|\n| Carrier | moves goods |\n| Deadhead | empty km |\n",
        )
        .unwrap();
        std::fs::write(
            r.join("docs/requirements.md"),
            "# R\n\n| FR-01 | login |\n| NFR-2 | speed |\n",
        )
        .unwrap();
        std::fs::write(r.join("docs/adr/0003-outbox.md"), "# 0003 Outbox pattern\n").unwrap();
        t
    }

    fn q(task: &str, paths: &[&str]) -> Query {
        Query {
            task: task.to_string(),
            paths: paths.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn paths(p: &[Pick]) -> Vec<String> {
        p.iter()
            .map(|p| format!("{}:{}", p.path, p.lines[0]))
            .collect()
    }

    #[test]
    fn agents_and_scope_come_first() {
        let t = repo();
        let p = select(t.path(), &q("anything", &[]), DEFAULT_BUDGET);
        assert_eq!(p[0].path, "AGENTS.md");
        assert_eq!(p[1].path, "docs/mvp.md");
    }

    #[test]
    fn exact_path_beats_module_word() {
        let t = repo();
        let p = select(
            t.path(),
            &q("billing work", &["src/matching/mod.rs"]),
            DEFAULT_BUDGET,
        );
        let l = paths(&p);
        let m = l.iter().position(|x| x == "docs/feature-map.md:6").unwrap();
        assert_eq!(m, 2, "{l:?}");
    }

    #[test]
    fn cited_id_ranks_requirement_and_adr() {
        let t = repo();
        let p = select(
            t.path(),
            &q("implement FR-1 following ADR 3", &[]),
            DEFAULT_BUDGET,
        );
        let l = paths(&p);
        assert!(l.contains(&"docs/requirements.md:3".to_string()), "{l:?}");
        assert!(
            l.contains(&"docs/adr/0003-outbox.md:1".to_string()),
            "{l:?}"
        );
    }

    #[test]
    fn sp_id_and_module_match_feature_rows() {
        let t = repo();
        let by_sp = select(t.path(), &q("work on poc-pay", &[]), DEFAULT_BUDGET);
        assert!(paths(&by_sp).contains(&"docs/feature-map.md:7".to_string()));
        let by_module = select(
            t.path(),
            &q("tweak the trust algorithm", &[]),
            DEFAULT_BUDGET,
        );
        let w = by_module
            .iter()
            .find(|p| p.path == "docs/feature-map.md")
            .unwrap();
        assert!(w.why.contains("module trust"), "{}", w.why);
    }

    #[test]
    fn glossary_term_is_found_as_whole_word() {
        let t = repo();
        let p = select(t.path(), &q("carrier onboarding", &[]), DEFAULT_BUDGET);
        assert!(paths(&p).contains(&"docs/glossary.md:5".to_string()));
        let none = select(t.path(), &q("carriers", &[]), DEFAULT_BUDGET);
        assert!(!paths(&none).contains(&"docs/glossary.md:5".to_string()));
    }

    #[test]
    fn budget_limits_ranked_entries_but_never_pins() {
        let t = repo();
        let p = select(t.path(), &q("trust matching billing", &[]), 1);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].path, "AGENTS.md");
    }

    #[test]
    fn ties_are_stable_and_deterministic() {
        let t = repo();
        let a = select(
            t.path(),
            &q("trust matching billing score distance", &[]),
            DEFAULT_BUDGET,
        );
        let b = select(
            t.path(),
            &q("trust matching billing score distance", &[]),
            DEFAULT_BUDGET,
        );
        assert_eq!(a, b);
        let rows: Vec<usize> = a
            .iter()
            .filter(|p| p.path == "docs/feature-map.md")
            .map(|p| p.lines[0])
            .collect();
        let mut sorted = rows.clone();
        sorted.sort();
        assert_eq!(rows, sorted);
    }

    #[test]
    fn adjacent_ranges_are_merged() {
        let t = repo();
        let p = select(t.path(), &q("trust matching", &[]), DEFAULT_BUDGET);
        let fm: Vec<&Pick> = p
            .iter()
            .filter(|p| p.path == "docs/feature-map.md")
            .collect();
        assert_eq!(fm.len(), 1);
        assert_eq!(fm[0].lines, [5, 6]);
    }

    #[test]
    fn gate_words_pull_the_development_guide() {
        let t = repo();
        let p = select(t.path(), &q("run the tests", &[]), DEFAULT_BUDGET);
        assert!(p.iter().any(|p| p.path == "docs/development.md"));
    }

    #[test]
    fn bytes_are_the_range_size() {
        let t = repo();
        let p = select(t.path(), &q("x", &[]), DEFAULT_BUDGET);
        assert_eq!(p[0].bytes, "# Agents\n- rule\n".len());
    }

    #[test]
    fn merge_does_not_double_count_overlapping_ranges() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("a.md"), "aaaa\nbbbb\ncccc\ndddd\n").unwrap();
        let pick = |s: usize, e: usize, why: &str| Pick {
            path: "a.md".to_string(),
            lines: [s, e],
            why: why.to_string(),
            bytes: 0,
        };
        let out = merge(t.path(), vec![pick(1, 3, "x"), pick(2, 4, "y")]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].lines, [1, 4]);
        assert_eq!(out[0].bytes, 20);
    }
}
