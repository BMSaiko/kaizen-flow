pub const STATUSES: [&str; 3] = ["planned", "wip", "done"];
pub const STATUS_COLUMN: usize = 1;
pub const PATH_COLUMNS: [usize; 2] = [2, 3];
pub const CODE_COLUMN: usize = 2;

const PATH_EXTENSIONS: [&str; 24] = [
    "rs", "ts", "tsx", "js", "jsx", "mjs", "py", "java", "kt", "go", "md", "json", "toml", "yml",
    "yaml", "sql", "html", "css", "sh", "rb", "c", "h", "cpp", "lua",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    pub header_line: usize,
    pub header: Vec<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowIssue {
    pub line: usize,
    pub kind: IssueKind,
    pub evidence: String,
    pub suggestion: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IssueKind {
    Invalid,
    Drift,
}

fn split_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|c| {
            let t = c.trim_matches(':');
            !t.is_empty() && t.chars().all(|ch| ch == '-')
        })
}

pub(crate) fn parse(text: &str) -> Option<Table> {
    let lines: Vec<&str> = text.lines().collect();
    let mut in_fence = false;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && l.trim_start().starts_with('|') && i + 1 < lines.len() {
            let header = split_row(l);
            let next = lines[i + 1].trim_start();
            if next.starts_with('|')
                && is_separator(&split_row(next))
                && header
                    .first()
                    .is_some_and(|h| h.eq_ignore_ascii_case("feature"))
            {
                let mut rows = Vec::new();
                let mut j = i + 2;
                while j < lines.len() && lines[j].trim_start().starts_with('|') {
                    rows.push(Row {
                        line: j + 1,
                        cells: split_row(lines[j]),
                    });
                    j += 1;
                }
                return Some(Table {
                    header_line: i + 1,
                    header,
                    rows,
                });
            }
        }
        i += 1;
    }
    None
}

fn looks_like_path(token: &str) -> bool {
    if token.is_empty()
        || token.contains(char::is_whitespace)
        || token.contains("://")
        || token.starts_with('/')
        || token.contains(['(', ')', '<', '>', '{', '}', '=', ',', ';', '*', '$', ':'])
    {
        return false;
    }
    if token.contains('/') {
        return true;
    }
    token
        .rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && PATH_EXTENSIONS.contains(&ext))
}

pub fn paths(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(|t| t.trim().trim_start_matches("./"))
        .filter(|t| looks_like_path(t))
        .map(str::to_string)
        .collect()
}

pub(crate) fn validate(table: &Table, exists: &dyn Fn(&str) -> bool) -> Vec<RowIssue> {
    let width = table.header.len();
    let mut out = Vec::new();
    for row in &table.rows {
        if row.cells.len() != width {
            out.push(RowIssue {
                line: row.line,
                kind: IssueKind::Invalid,
                evidence: format!("{} columns, expected {width}", row.cells.len()),
                suggestion: format!("make the row {width} columns wide like the header"),
            });
            continue;
        }
        let status = row.cells.get(STATUS_COLUMN).map_or("", String::as_str);
        if !STATUSES.contains(&status) {
            out.push(RowIssue {
                line: row.line,
                kind: IssueKind::Invalid,
                evidence: format!("status {status:?}"),
                suggestion: format!("use one of {}", STATUSES.join("|")),
            });
            continue;
        }
        if status == "done" {
            for col in PATH_COLUMNS {
                for p in paths(row.cells.get(col).map_or("", String::as_str)) {
                    if !exists(&p) {
                        out.push(RowIssue {
                            line: row.line,
                            kind: IssueKind::Drift,
                            evidence: format!("`{p}` not found for {}", row.cells[0]),
                            suggestion: "fix the path or set the status to planned or wip"
                                .to_string(),
                        });
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "# Map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n| Login | done | `src/login.rs` | `tests/login.rs` | - | - | - | sp-a |\n| Export | planned | `src/export.rs` | - | - | - | - | sp-b |\n| Sync | wip | `lib/sync.ts` | - | - | - | - | sp-c |\n";

    fn all_exist(_: &str) -> bool {
        true
    }

    #[test]
    fn parses_header_and_rows_with_line_numbers() {
        let t = parse(MAP).unwrap();
        assert_eq!(t.header.len(), 8);
        assert_eq!(t.header_line, 3);
        assert_eq!(t.rows.len(), 3);
        assert_eq!(t.rows[0].line, 5);
        assert_eq!(t.rows[0].cells[0], "Login");
    }

    #[test]
    fn ignores_tables_that_are_not_feature_maps() {
        assert!(parse("| A | B |\n|---|---|\n| 1 | 2 |\n").is_none());
        assert!(parse("no table at all").is_none());
    }

    #[test]
    fn ignores_tables_inside_code_fences() {
        let fenced = format!("```\n{MAP}```\n");
        assert!(parse(&fenced).is_none());
    }

    #[test]
    fn paths_accept_any_prefix_and_skip_prose() {
        assert_eq!(
            paths("`src/a.rs`, `lib/b.ts` and `app/c/`"),
            vec!["src/a.rs", "lib/b.ts", "app/c/"]
        );
        assert_eq!(
            paths("`GET /api/x` `v1.2` `foo()` `cargo test`"),
            Vec::<String>::new()
        );
        assert_eq!(paths("`kaizen.config.json`"), vec!["kaizen.config.json"]);
        assert_eq!(paths("`./src/a.rs`"), vec!["src/a.rs"]);
        assert!(paths("`https://x.dev/a/b`").is_empty());
    }

    #[test]
    fn valid_map_has_no_issues() {
        assert!(validate(&parse(MAP).unwrap(), &all_exist).is_empty());
    }

    #[test]
    fn done_row_with_missing_path_is_drift() {
        let t = parse(MAP).unwrap();
        let issues = validate(&t, &|p| p != "src/login.rs");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::Drift);
        assert_eq!(issues[0].line, 5);
        assert!(issues[0].evidence.contains("src/login.rs"));
    }

    #[test]
    fn planned_and_wip_tolerate_missing_paths() {
        let t = parse(MAP).unwrap();
        let issues = validate(&t, &|p| p == "src/login.rs" || p == "tests/login.rs");
        assert!(issues.is_empty());
    }

    #[test]
    fn bad_status_and_bad_width_are_invalid() {
        let text = "| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n| A | finished | - | - | - | - | - | s |\n| B | done | - |\n";
        let issues = validate(&parse(text).unwrap(), &all_exist);
        assert_eq!(issues.len(), 2);
        assert!(issues.iter().all(|i| i.kind == IssueKind::Invalid));
        assert!(issues[0].evidence.contains("finished"));
        assert!(issues[1].evidence.contains("columns"));
    }

    #[test]
    fn paths_outside_src_prefix_are_checked() {
        let text = "| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n| A | done | `app/x/main.go` | `spec/x_test.go` | - | - | - | s |\n";
        let issues = validate(&parse(text).unwrap(), &|_| false);
        assert_eq!(issues.len(), 2);
    }
}
