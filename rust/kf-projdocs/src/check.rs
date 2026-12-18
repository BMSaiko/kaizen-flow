use crate::detect::{detect_files, list_files, Detection, ProjectKind};
use crate::featuremap::{self, IssueKind, Table};
use crate::spec::{table, DocSpec, Nivel};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

pub const SCHEMA_VERSION: u32 = 1;
const HUMAN_LINES: usize = 20;
const FEATURE_MAP_ID: &str = "feature-map";
const PENDING_MARKERS: [&str; 2] = ["a confirmar", "to confirm"];
const SKIPPED_MODULE_STEMS: [&str; 8] = [
    "lib", "main", "mod", "index", "__init__", "build", "setup", "conftest",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Missing,
    Invalid,
    Drift,
    Unmapped,
    BrokenLink,
    Pending,
    DepNoAdr,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Missing => "missing",
            Kind::Invalid => "invalid",
            Kind::Drift => "drift",
            Kind::Unmapped => "unmapped",
            Kind::BrokenLink => "broken-link",
            Kind::Pending => "pending",
            Kind::DepNoAdr => "dep-no-adr",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub kind: Kind,
    pub severity: Severity,
    pub doc: String,
    pub line: usize,
    pub evidence: String,
    pub suggestion: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub nivel: Nivel,
    pub project: &'static str,
    pub changed: Option<String>,
    pub findings: Vec<Finding>,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub nivel: Option<Nivel>,
    pub changed: Option<String>,
    pub only: Option<String>,
    pub force_doc: Option<String>,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.findings.len() - self.errors()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "v": SCHEMA_VERSION,
            "nivel": self.nivel,
            "project": self.project,
            "changed": self.changed,
            "errors": self.errors(),
            "warnings": self.warnings(),
            "findings": self.findings,
        })
    }

    pub fn human(&self) -> String {
        let head = format!(
            "docs-check {} nivel={}{}: {} errors, {} warnings\n",
            self.project,
            self.nivel.name(),
            self.changed
                .as_ref()
                .map_or(String::new(), |b| format!(" changed={b}")),
            self.errors(),
            self.warnings()
        );
        if self.findings.is_empty() {
            return head;
        }
        let room = HUMAN_LINES - 1;
        let shown = if self.findings.len() > room {
            room - 1
        } else {
            self.findings.len()
        };
        let mut out = head;
        for f in &self.findings[..shown] {
            let sev = match f.severity {
                Severity::Error => "error",
                Severity::Warn => "warn",
            };
            out.push_str(&format!(
                "{sev} {} {}:{} {} -> {}\n",
                f.kind.name(),
                f.doc,
                f.line,
                f.evidence,
                f.suggestion
            ));
        }
        if shown < self.findings.len() {
            out.push_str(&format!(
                "... +{} more (use --json)\n",
                self.findings.len() - shown
            ));
        }
        out
    }
}

fn wildcard(pat: &[u8], text: &[u8]) -> bool {
    match pat.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|i| wildcard(rest, &text[i..])),
        Some((c, rest)) => text.first() == Some(c) && wildcard(rest, &text[1..]),
    }
}

pub fn ignored(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|p| {
        let dir = p.trim_end_matches('/');
        wildcard(p.as_bytes(), path.as_bytes()) || path.starts_with(&format!("{dir}/"))
    })
}

fn tracked_files(root: &Path) -> Vec<String> {
    if let Ok(o) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
    {
        if o.status.success() {
            let set: BTreeSet<String> = String::from_utf8_lossy(&o.stdout)
                .split('\0')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            return set.into_iter().collect();
        }
    }
    list_files(root)
}

fn changed_files(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "diff",
            "--relative",
            "--name-only",
            "-z",
            "--end-of-options",
            base,
            "--",
        ])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git diff {base}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    let mut set: BTreeSet<String> = String::from_utf8_lossy(&o.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if let Ok(u) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--others", "--exclude-standard"])
        .output()
    {
        if u.status.success() {
            set.extend(
                String::from_utf8_lossy(&u.stdout)
                    .split('\0')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            );
        }
    }
    Ok(set.into_iter().collect())
}

fn touched_lines(root: &Path, base: &str, file: &str) -> Vec<(usize, usize)> {
    let Ok(o) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "diff",
            "--relative",
            "-U0",
            "--end-of-options",
            base,
            "--",
            file,
        ])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| l.starts_with("@@"))
        .filter_map(|l| {
            let plus = l.split_whitespace().find(|t| t.starts_with('+'))?;
            let spec = plus.trim_start_matches('+');
            let (start, len) = match spec.split_once(',') {
                Some((s, n)) => (s.parse::<usize>().ok()?, n.parse::<usize>().ok()?),
                None => (spec.parse::<usize>().ok()?, 1),
            };
            Some((start, start + len.max(1) - 1))
        })
        .collect()
}

fn line_touched(ranges: &[(usize, usize)], line: usize) -> bool {
    ranges.iter().any(|(a, b)| line >= *a && line <= *b)
}

fn finding(
    kind: Kind,
    severity: Severity,
    doc: &str,
    line: usize,
    evidence: String,
    suggestion: String,
) -> Finding {
    Finding {
        kind,
        severity,
        doc: doc.to_string(),
        line,
        evidence,
        suggestion,
    }
}

fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, e)| e)
}

fn headings(text: &str) -> Vec<String> {
    let mut in_fence = false;
    let mut out = Vec::new();
    for l in text.lines() {
        if l.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && l.starts_with('#') {
            out.push(l.trim_start_matches('#').trim().to_lowercase());
        }
    }
    out
}

fn json_has_key(value: &Value, dotted: &str) -> bool {
    let mut cur = value;
    for part in dotted.split('.') {
        match cur.get(part) {
            Some(v) => cur = v,
            None => return false,
        }
    }
    true
}

fn check_sections(spec: &DocSpec, text: &str, out: &mut Vec<Finding>) {
    let mut push = |section: &str| {
        out.push(finding(
            Kind::Invalid,
            Severity::Error,
            spec.path,
            1,
            format!("missing section {section:?}"),
            format!("add {section:?} to {}", spec.path),
        ))
    };
    if spec.id == FEATURE_MAP_ID {
        return;
    }
    if extension(spec.path) == "json" {
        match serde_json::from_str::<Value>(text) {
            Ok(v) => spec
                .sections
                .iter()
                .filter(|s| !json_has_key(&v, s))
                .for_each(|s| push(s)),
            Err(e) => out.push(finding(
                Kind::Invalid,
                Severity::Error,
                spec.path,
                1,
                format!("invalid JSON: {e}"),
                "fix the JSON syntax".to_string(),
            )),
        }
        return;
    }
    let lower = text.to_lowercase();
    if extension(spec.path) == "md" {
        let heads = headings(text);
        for s in spec.sections {
            let ok = if s.starts_with('@') {
                text.contains(s)
            } else {
                let want = s.to_lowercase();
                heads.iter().any(|h| h.contains(&want))
            };
            if !ok {
                push(s);
            }
        }
        return;
    }
    for s in spec.sections {
        if !lower.contains(&s.to_lowercase()) {
            push(s);
        }
    }
}

fn check_pending(spec: &DocSpec, text: &str, out: &mut Vec<Finding>) {
    let skip_comments = extension(spec.path) == "toml";
    let mut first = 0;
    let mut count = 0;
    let mut in_comment = false;
    for (i, l) in text.lines().enumerate() {
        if skip_comments && l.trim_start().starts_with('#') {
            continue;
        }
        let mut scan = String::new();
        let mut rest = l;
        loop {
            if in_comment {
                match rest.find("-->") {
                    Some(end) => {
                        rest = &rest[end + 3..];
                        in_comment = false;
                    }
                    None => break,
                }
            } else {
                match rest.find("<!--") {
                    Some(start) => {
                        scan.push_str(&rest[..start]);
                        rest = &rest[start + 4..];
                        in_comment = true;
                    }
                    None => {
                        scan.push_str(rest);
                        break;
                    }
                }
            }
        }
        let lower = scan.to_lowercase();
        if PENDING_MARKERS.iter().any(|m| lower.contains(m)) {
            if count == 0 {
                first = i + 1;
            }
            count += 1;
        }
    }
    if count > 0 {
        out.push(finding(
            Kind::Pending,
            Severity::Warn,
            spec.path,
            first,
            format!("{count} fields still to confirm"),
            "replace the placeholders with confirmed facts".to_string(),
        ));
    }
}

fn link_target(raw: &str) -> Option<String> {
    let t = raw.trim().trim_start_matches('<');
    let t = t.split_whitespace().next().unwrap_or("");
    let t = t.trim_end_matches('>');
    let t = t.split('#').next().unwrap_or("");
    let t = t.split('?').next().unwrap_or("");
    if t.is_empty() || t.contains("://") || t.starts_with("mailto:") || t.starts_with("tel:") {
        return None;
    }
    Some(t.to_string())
}

fn check_links(root: &Path, spec: &DocSpec, text: &str, out: &mut Vec<Finding>) {
    let dir = spec.path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut in_fence = false;
    for (i, l) in text.lines().enumerate() {
        if l.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = l;
        while let Some(p) = rest.find("](") {
            let after = &rest[p + 2..];
            let Some(end) = after.find(')') else { break };
            if let Some(t) = link_target(&after[..end]) {
                let full = match t.strip_prefix('/') {
                    Some(abs) => root.join(abs),
                    None if dir.is_empty() => root.join(&t),
                    None => root.join(dir).join(&t),
                };
                if !full.exists() {
                    out.push(finding(
                        Kind::BrokenLink,
                        Severity::Error,
                        spec.path,
                        i + 1,
                        format!("{t} not found"),
                        "fix or remove the link".to_string(),
                    ));
                }
            }
            rest = &after[end..];
        }
    }
}

fn check_doc(root: &Path, spec: &DocSpec) -> (Vec<Finding>, Option<String>) {
    let mut out = Vec::new();
    let Ok(bytes) = std::fs::read(root.join(spec.path)) else {
        out.push(finding(
            Kind::Missing,
            Severity::Error,
            spec.path,
            0,
            "file not found".to_string(),
            format!("create it with the {} generator", spec.generator),
        ));
        return (out, None);
    };
    let text = String::from_utf8_lossy(&bytes).to_string();
    if let Some(max) = spec.max_bytes {
        if bytes.len() > max {
            out.push(finding(
                Kind::Invalid,
                Severity::Error,
                spec.path,
                1,
                format!("{} bytes over the {max} limit", bytes.len()),
                format!("trim {} to at most {max} bytes", spec.path),
            ));
        }
    }
    check_sections(spec, &text, &mut out);
    check_pending(spec, &text, &mut out);
    if extension(spec.path) == "md" {
        check_links(root, spec, &text, &mut out);
    }
    (out, Some(text))
}

fn feature_map_findings(
    root: &Path,
    spec: &DocSpec,
    map: &Table,
    only_lines: Option<&[(usize, usize)]>,
    out: &mut Vec<Finding>,
) {
    for col in spec.sections {
        if !map.header.iter().any(|h| h.eq_ignore_ascii_case(col)) {
            out.push(finding(
                Kind::Invalid,
                Severity::Error,
                spec.path,
                map.header_line,
                format!("missing column {col:?}"),
                format!("add the {col} column to the feature map"),
            ));
        }
    }
    let exists = |p: &str| root.join(p.trim_end_matches('/')).exists();
    for issue in featuremap::validate(map, &exists) {
        if only_lines.is_some_and(|r| !line_touched(r, issue.line)) {
            continue;
        }
        let kind = match issue.kind {
            IssueKind::Invalid => Kind::Invalid,
            IssueKind::Drift => Kind::Drift,
        };
        out.push(finding(
            kind,
            Severity::Error,
            spec.path,
            issue.line,
            issue.evidence,
            issue.suggestion,
        ));
    }
}

fn is_source(detection: &Detection, file: &str) -> bool {
    detection
        .kind
        .source_extensions()
        .contains(&extension(file))
}

fn src_prefixes(detection: &Detection, files: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for r in &detection.code_roots {
        let prefix = if r == "." {
            String::new()
        } else {
            format!("{r}/")
        };
        let src = format!("{prefix}src/");
        if files.iter().any(|f| f.starts_with(&src)) {
            out.insert(src);
        }
    }
    out
}

#[cfg(test)]
fn module_of(detection: &Detection, files: &[String], file: &str) -> Option<String> {
    module_of_in(detection, &src_prefixes(detection, files), file)
}

pub(crate) fn modules_of(detection: &Detection, files: &[String]) -> BTreeSet<String> {
    let srcs = src_prefixes(detection, files);
    files
        .iter()
        .filter_map(|f| module_of_in(detection, &srcs, f))
        .collect()
}

fn module_of_in(detection: &Detection, srcs: &BTreeSet<String>, file: &str) -> Option<String> {
    if !is_source(detection, file) {
        return None;
    }
    let mut roots: Vec<&String> = detection.code_roots.iter().collect();
    roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
    for r in roots {
        let prefix = if r == "." {
            String::new()
        } else {
            format!("{r}/")
        };
        let Some(inside) = file.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let src = format!("{prefix}src/");
        let has_src = srcs.contains(&src);
        let (base, rel) = if has_src {
            let rel = file.strip_prefix(src.as_str())?;
            (src, rel)
        } else {
            (prefix, inside)
        };
        return match rel.split_once('/') {
            Some((first, _)) => Some(format!("{base}{first}")),
            None => {
                let stem = rel.rsplit_once('.').map_or(rel, |(s, _)| s);
                if SKIPPED_MODULE_STEMS.contains(&stem) {
                    None
                } else {
                    Some(format!("{base}{rel}"))
                }
            }
        };
    }
    None
}

fn covers(cited: &str, module: &str) -> bool {
    let c = cited.trim_end_matches('/');
    c == module || module.starts_with(&format!("{c}/")) || c.starts_with(&format!("{module}/"))
}

fn cited_rows(map: &Table, module: &str) -> Vec<usize> {
    map.rows
        .iter()
        .filter(|r| {
            r.cells
                .get(featuremap::CODE_COLUMN)
                .is_some_and(|cell| featuremap::paths(cell).iter().any(|p| covers(p, module)))
        })
        .map(|r| r.line)
        .collect()
}

const MANIFESTS: [&str; 3] = ["Cargo.toml", "package.json", "pyproject.toml"];

fn manifest_name(path: &str) -> Option<&'static str> {
    let base = path.rsplit('/').next().unwrap_or(path);
    MANIFESTS.iter().copied().find(|m| *m == base)
}

fn cargo_deps(text: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_deps = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let sec = t.trim_start_matches('[').trim_end_matches(']');
            in_deps = sec.contains("dependencies");
            continue;
        }
        if t.is_empty() || t.starts_with('#') || !in_deps {
            continue;
        }
        if let Some((k, _)) = t.split_once('=') {
            let k = k.trim().trim_matches('"');
            if !k.is_empty() {
                deps.insert(k.to_string());
            }
        }
    }
    deps
}

fn quoted_keys(block: &str, deps: &mut BTreeSet<String>) {
    let parts: Vec<&str> = block.split('"').collect();
    for (i, part) in parts.iter().enumerate() {
        if i % 2 == 1
            && parts
                .get(i + 1)
                .is_some_and(|n| n.trim_start().starts_with(':'))
            && !part.is_empty()
        {
            deps.insert(part.to_string());
        }
    }
}

fn json_deps(text: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    for key in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        let needle = format!("\"{key}\"");
        let mut rest = text;
        while let Some(i) = rest.find(&needle) {
            let after = &rest[i + needle.len()..];
            let Some(brace) = after.find('{') else { break };
            let after = &after[brace..];
            let Some(end) = after.find('}') else { break };
            quoted_keys(&after[..end], &mut deps);
            rest = &after[end..];
        }
    }
    deps
}

fn collect_py(s: &str, deps: &mut BTreeSet<String>) {
    for (i, part) in s.split('"').enumerate() {
        if i % 2 != 1 {
            continue;
        }
        let name: String = part
            .chars()
            .take_while(|c| {
                !matches!(
                    c,
                    '[' | ']' | '=' | '!' | '<' | '>' | '~' | ';' | ' ' | '(' | ')' | ','
                )
            })
            .collect();
        if !name.is_empty() {
            deps.insert(name);
        }
    }
}

fn python_deps(text: &str) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    let mut in_deps = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        if !in_deps {
            if t.starts_with('[') && t.contains("dependencies") {
                in_deps = true;
            } else if (t.starts_with("dependencies") || t.starts_with("optional-dependencies"))
                && t.contains('=')
            {
                in_deps = true;
                if let Some(arr) = t.split_once('[').map(|x| x.1) {
                    let body = arr.split_once(']').map(|x| x.0).unwrap_or(arr);
                    collect_py(body, &mut deps);
                    if arr.contains(']') {
                        in_deps = false;
                    }
                }
            }
            continue;
        }
        if t.starts_with('[') || t.starts_with(']') {
            in_deps = false;
            continue;
        }
        collect_py(t, &mut deps);
    }
    deps
}

fn deps_of(manifest: &str, text: &str) -> BTreeSet<String> {
    match manifest {
        "Cargo.toml" => cargo_deps(text),
        "package.json" => json_deps(text),
        _ => python_deps(text),
    }
}

fn adr_mentions(root: &Path, dep: &str) -> bool {
    let dir = root.join("docs").join("adr");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return false;
    };
    let dep = dep.to_lowercase();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_file() {
            if let Ok(t) = std::fs::read_to_string(&p) {
                if t.to_lowercase().contains(&dep) {
                    return true;
                }
            }
        }
    }
    false
}

fn git_show(root: &Path, base: &str, file: &str) -> Option<String> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", &format!("{base}:{file}")])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub fn check(root: &Path, opts: &Options) -> Result<Report, String> {
    let config = kf_config::ler(root);
    let settings = kf_config::docs_settings(&config)?;
    let nivel = match opts.nivel {
        Some(n) => n,
        None => settings["nivel"]
            .as_str()
            .and_then(Nivel::parse)
            .unwrap_or(Nivel::Padrao),
    };
    let ignorar: Vec<String> = settings["ignorar"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let files = tracked_files(root);
    let detection = detect_files(&files);
    let srcs = src_prefixes(&detection, &files);
    let touched = match &opts.changed {
        Some(base) => Some(changed_files(root, base)?),
        None => None,
    };
    let mut specs = table(nivel);
    if let Some(id) = &opts.force_doc {
        if !specs.iter().any(|s| s.id == id) {
            if let Some(s) = crate::spec::TABLE.iter().find(|s| s.id == id) {
                specs.push(s);
            }
        }
    }
    let specs: Vec<&DocSpec> = specs
        .into_iter()
        .filter(|s| !ignored(&ignorar, s.path))
        .filter(|s| opts.only.as_deref().is_none_or(|o| o == s.id))
        .filter(|s| s.id != "deny" || detection.kind == ProjectKind::Rust)
        .filter(|s| {
            s.id != "design"
                || opts.force_doc.as_deref() == Some("design")
                || crate::facts::has_ui(root, &files)
                || root.join(s.path).exists()
        })
        .collect();
    let mut findings = Vec::new();
    let mut map_spec: Option<&DocSpec> = None;
    let mut map: Option<Table> = None;
    for spec in &specs {
        if spec.id == FEATURE_MAP_ID {
            map_spec = Some(spec);
        }
        if let Some(t) = &touched {
            if !t.iter().any(|f| f == spec.path) {
                continue;
            }
        }
        let (mut found, text) = check_doc(root, spec);
        findings.append(&mut found);
        if spec.id == FEATURE_MAP_ID {
            if let Some(text) = text {
                match featuremap::parse(&text) {
                    Some(t) => {
                        let ranges = opts
                            .changed
                            .as_ref()
                            .map(|b| touched_lines(root, b, spec.path));
                        feature_map_findings(root, spec, &t, ranges.as_deref(), &mut findings);
                        map = Some(t);
                    }
                    None => findings.push(finding(
                        Kind::Invalid,
                        Severity::Error,
                        spec.path,
                        1,
                        "no feature table found".to_string(),
                        "add a table whose first column is Feature".to_string(),
                    )),
                }
            }
        }
    }
    if let Some(spec) = map_spec {
        if map.is_none() {
            if let Ok(text) = std::fs::read_to_string(root.join(spec.path)) {
                map = featuremap::parse(&text);
            }
        }
        if let Some(map) = &map {
            let severity = if nivel == Nivel::Completo {
                Severity::Error
            } else {
                Severity::Warn
            };
            match (&touched, &opts.changed) {
                (Some(t), Some(base)) => {
                    let ranges = if t.iter().any(|f| f == spec.path) {
                        touched_lines(root, base, spec.path)
                    } else {
                        Vec::new()
                    };
                    let modules: BTreeSet<String> = t
                        .iter()
                        .filter_map(|f| module_of_in(&detection, &srcs, f))
                        .filter(|m| !ignored(&ignorar, m))
                        .collect();
                    for m in modules {
                        let rows = cited_rows(map, &m);
                        if rows.is_empty() {
                            findings.push(finding(
                                Kind::Drift,
                                severity,
                                spec.path,
                                map.header_line,
                                format!("module {m} changed and has no feature-map row"),
                                format!("add a row citing `{m}`"),
                            ));
                        } else if !rows.iter().any(|l| line_touched(&ranges, *l)) {
                            findings.push(finding(
                                Kind::Drift,
                                severity,
                                spec.path,
                                rows[0],
                                format!("module {m} changed but its row was not touched"),
                                "update the row status, paths or tests".to_string(),
                            ));
                        }
                    }
                }
                _ => {
                    let modules: BTreeSet<String> = files
                        .iter()
                        .filter_map(|f| module_of_in(&detection, &srcs, f))
                        .filter(|m| !ignored(&ignorar, m))
                        .collect();
                    for m in modules {
                        if cited_rows(map, &m).is_empty() {
                            findings.push(finding(
                                Kind::Unmapped,
                                severity,
                                spec.path,
                                map.header_line,
                                format!("module {m} has no feature-map row"),
                                format!("add a row citing `{m}`"),
                            ));
                        }
                    }
                }
            }
        }
    }
    if nivel == Nivel::Completo && specs.iter().any(|s| s.id == "adr") {
        if let (Some(t), Some(base)) = (&touched, opts.changed.as_deref()) {
            for f in &files {
                let Some(m) = manifest_name(f) else {
                    continue;
                };
                if !t.iter().any(|x| x == f) {
                    continue;
                }
                let Ok(cur) = std::fs::read_to_string(root.join(f)) else {
                    continue;
                };
                let Some(base_text) = git_show(root, base, f) else {
                    continue;
                };
                let new: BTreeSet<String> = deps_of(m, &cur)
                    .difference(&deps_of(m, &base_text))
                    .cloned()
                    .collect();
                for dep in new {
                    if !adr_mentions(root, &dep) {
                        findings.push(finding(
                            Kind::DepNoAdr,
                            Severity::Warn,
                            "docs/adr/README.md",
                            1,
                            format!("new dependency {dep} has no ADR"),
                            format!("add an ADR citing `{dep}`"),
                        ));
                    }
                }
            }
        }
    }
    findings.sort_by(|a, b| {
        (a.severity == Severity::Warn, &a.doc, a.line, a.kind.name()).cmp(&(
            b.severity == Severity::Warn,
            &b.doc,
            b.line,
            b.kind.name(),
        ))
    });
    Ok(Report {
        nivel,
        project: detection.kind.name(),
        changed: opts.changed.clone(),
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const MAP_HEAD: &str = "# Feature map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n";

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }

    fn rust_repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(r, "src/lib.rs", "");
        write(r, "src/login.rs", "");
        write(r, "src/export/mod.rs", "");
        write(r, "tests/login.rs", "");
        t
    }

    fn opts(nivel: Nivel) -> Options {
        Options {
            nivel: Some(nivel),
            ..Options::default()
        }
    }

    fn kinds(rep: &Report) -> Vec<(&'static str, String)> {
        rep.findings
            .iter()
            .map(|f| (f.kind.name(), f.doc.clone()))
            .collect()
    }

    fn git(root: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn empty_repo_reports_every_minimum_doc_missing() {
        let t = tempfile::tempdir().unwrap();
        let rep = check(t.path(), &opts(Nivel::Minimo)).unwrap();
        assert_eq!(rep.findings.len(), table(Nivel::Minimo).len());
        assert!(rep.findings.iter().all(|f| f.kind == Kind::Missing));
        assert_eq!(rep.errors(), rep.findings.len());
    }

    #[test]
    fn invalid_sections_size_and_json_keys_are_reported() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "AGENTS.md", "# Read order\n");
        write(r, "CLAUDE.md", &"x".repeat(2000));
        write(r, "kaizen.config.json", "{\"test\":{\"cmd\":\"x\"}}");
        write(
            r,
            ".github/pull_request_template.md",
            "## Done\n## Decisions\n## To do\n## Proof\n## Checklist\n",
        );
        let rep = check(r, &opts(Nivel::Minimo)).unwrap();
        let ev: Vec<&str> = rep.findings.iter().map(|f| f.evidence.as_str()).collect();
        assert!(ev.iter().any(|e| e.contains("\"Hard rules\"")), "{ev:?}");
        assert!(ev.iter().any(|e| e.contains("\"Commands\"")));
        assert!(ev.iter().any(|e| e.contains("over the 1024 limit")));
        assert!(ev.iter().any(|e| e.contains("\"@AGENTS.md\"")));
        assert!(ev.iter().any(|e| e.contains("\"docs\"")));
        assert!(!ev.iter().any(|e| e.contains("\"test.cmd\"")));
        assert!(rep
            .findings
            .iter()
            .all(|f| f.doc != ".github/pull_request_template.md"));
    }

    #[test]
    fn pending_ignores_html_comments() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(
            r,
            "AGENTS.md",
            "<!-- generated by kf docs-init; fill the \"to confirm\" placeholders -->\n# Read order\nx\n# Hard rules\ny\n# Commands\nz\n",
        );
        let rep = check(r, &opts(Nivel::Minimo)).unwrap();
        let p: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Pending)
            .collect();
        assert!(p.is_empty(), "{:?}", rep.findings);
    }

    #[test]
    fn pending_fields_are_a_single_warning_per_doc() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(
            r,
            "AGENTS.md",
            "# Read order\na confirmar\n# Hard rules\nA CONFIRMAR\n# Commands\n",
        );
        let rep = check(r, &opts(Nivel::Minimo)).unwrap();
        let p: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Pending)
            .collect();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].line, 2);
        assert_eq!(p[0].severity, Severity::Warn);
        assert!(p[0].evidence.contains('2'));
    }

    #[test]
    fn pending_ignores_toml_comment_lines() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(
            r,
            "deny.toml",
            "# generated by kf docs-init; fill the \"to confirm\" placeholders\n[licenses]\nallow = [\"MIT\"]\n",
        );
        let rep = check(r, &opts(Nivel::Completo)).unwrap();
        let p: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Pending && f.doc == "deny.toml")
            .collect();
        assert!(p.is_empty(), "{:?}", rep.findings);
    }

    #[test]
    fn broken_links_are_found_outside_code_fences() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(r, "docs/real.md", "x");
        write(
            r,
            "AGENTS.md",
            "# Read order\n[ok](docs/real.md) [bad](docs/none.md) [web](https://x.dev) [a](#anchor)\n```\n[fenced](nope.md)\n```\n# Hard rules\n# Commands\n",
        );
        let rep = check(r, &opts(Nivel::Minimo)).unwrap();
        let links: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::BrokenLink)
            .collect();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].line, 2);
        assert!(links[0].evidence.contains("docs/none.md"));
    }

    #[test]
    fn feature_map_drift_and_unmapped_modules() {
        let t = rust_repo();
        let r = t.path();
        let body = format!(
            "{MAP_HEAD}| Login | done | `src/login.rs` | `tests/login.rs` | - | - | - | a |\n| Ghost | done | `src/ghost.rs` | - | - | - | - | b |\n"
        );
        write(r, "docs/feature-map.md", &body);
        let rep = check(r, &opts(Nivel::Padrao)).unwrap();
        let drift: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Drift)
            .collect();
        assert_eq!(drift.len(), 1);
        assert_eq!(drift[0].line, 6);
        assert!(drift[0].evidence.contains("src/ghost.rs"));
        let unmapped: Vec<&Finding> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Unmapped)
            .collect();
        assert_eq!(unmapped.len(), 1);
        assert!(unmapped[0].evidence.contains("src/export"));
        assert_eq!(unmapped[0].severity, Severity::Warn);
    }

    #[test]
    fn unmapped_is_an_error_at_the_full_level() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "docs/feature-map.md",
            &format!("{MAP_HEAD}| Login | wip | `src/login.rs` | - | - | - | - | a |\n"),
        );
        let rep = check(r, &opts(Nivel::Completo)).unwrap();
        let u = rep
            .findings
            .iter()
            .find(|f| f.kind == Kind::Unmapped)
            .unwrap();
        assert_eq!(u.severity, Severity::Error);
    }

    #[test]
    fn feature_map_columns_and_status_are_validated() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "docs/feature-map.md",
            "| Feature | Status | Code |\n|---|---|---|\n| A | maybe | - |\n",
        );
        let rep = check(
            r,
            &Options {
                only: Some("feature-map".into()),
                ..opts(Nivel::Padrao)
            },
        )
        .unwrap();
        let ev: Vec<&str> = rep.findings.iter().map(|f| f.evidence.as_str()).collect();
        assert!(
            ev.iter().any(|e| e.contains("missing column \"Tests\"")),
            "{ev:?}"
        );
        assert!(ev.iter().any(|e| e.contains("maybe")));
    }

    #[test]
    fn ignorar_skips_docs_and_modules() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "kaizen.config.json",
            "{\"test\":{\"cmd\":\"x\"},\"docs\":{\"ignorar\":[\"docs/*\",\"src/export\"]}}",
        );
        let rep = check(r, &opts(Nivel::Padrao)).unwrap();
        assert!(rep.findings.iter().all(|f| !f.doc.starts_with("docs/")));
        assert!(ignored(&["src/export".to_string()], "src/export/mod.rs"));
        assert!(ignored(&["docs/*".to_string()], "docs/a/b.md"));
        assert!(!ignored(&["docs/x".to_string()], "docs/y"));
    }

    #[test]
    fn config_level_applies_when_no_flag_is_given() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "kaizen.config.json",
            "{\"docs\":{\"nivel\":\"minimo\"}}",
        );
        let rep = check(t.path(), &Options::default()).unwrap();
        assert_eq!(rep.nivel, Nivel::Minimo);
        write(
            t.path(),
            "kaizen.config.json",
            "{\"docs\":{\"nivel\":\"x\"}}",
        );
        assert!(check(t.path(), &Options::default()).is_err());
    }

    #[test]
    fn nested_levels_only_add_findings() {
        let t = tempfile::tempdir().unwrap();
        let a = check(t.path(), &opts(Nivel::Minimo))
            .unwrap()
            .findings
            .len();
        let b = check(t.path(), &opts(Nivel::Padrao))
            .unwrap()
            .findings
            .len();
        let c = check(t.path(), &opts(Nivel::Completo))
            .unwrap()
            .findings
            .len();
        assert!(a < b && b < c);
    }

    #[test]
    fn human_output_is_capped_and_json_is_versioned() {
        let t = tempfile::tempdir().unwrap();
        let mut rep = check(t.path(), &opts(Nivel::Completo)).unwrap();
        let extra = rep.findings[0].clone();
        while rep.findings.len() <= HUMAN_LINES + 5 {
            rep.findings.push(extra.clone());
        }
        assert!(rep.human().lines().count() <= HUMAN_LINES);
        assert!(rep.human().contains("more (use --json)"));
        let v = rep.to_json();
        assert_eq!(v["v"], 1);
        assert_eq!(v["findings"].as_array().unwrap().len(), rep.findings.len());
        assert_eq!(v["findings"][0]["kind"], "missing");
        let clean = Report {
            nivel: Nivel::Minimo,
            project: "other",
            changed: None,
            findings: Vec::new(),
        };
        assert_eq!(clean.human().lines().count(), 1);
    }

    #[test]
    fn changed_reports_module_drift_only_for_touched_files() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "docs/feature-map.md",
            &format!("{MAP_HEAD}| Login | done | `src/login.rs` | `tests/login.rs` | - | - | - | a |\n| Export | wip | `src/export/` | - | - | - | - | b |\n"),
        );
        git(r, &["init", "-q"]);
        git(r, &["add", "-A"]);
        git(r, &["commit", "-q", "-m", "base"]);
        write(r, "src/login.rs", "fn a() {}");
        write(r, "src/newmod.rs", "fn b() {}");
        git(r, &["add", "-A"]);
        let o = Options {
            changed: Some("HEAD".into()),
            ..opts(Nivel::Completo)
        };
        let rep = check(r, &o).unwrap();
        let drift: Vec<&str> = rep
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Drift)
            .map(|f| f.evidence.as_str())
            .collect();
        assert_eq!(drift.len(), 2, "{drift:?}");
        assert!(drift
            .iter()
            .any(|e| e.contains("src/login.rs") && e.contains("not touched")));
        assert!(drift
            .iter()
            .any(|e| e.contains("src/newmod.rs") && e.contains("no feature-map row")));
        assert!(rep.findings.iter().all(|f| f.severity == Severity::Error));
        let warn = check(
            r,
            &Options {
                changed: Some("HEAD".into()),
                ..opts(Nivel::Padrao)
            },
        )
        .unwrap();
        assert!(warn
            .findings
            .iter()
            .filter(|f| f.kind == Kind::Drift)
            .all(|f| f.severity == Severity::Warn));
        assert_eq!(warn.errors(), 0);
    }

    #[test]
    fn files_inside_a_subfolder_of_a_git_repo_respect_gitignore() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        git(r, &["init", "-q"]);
        write(r, ".gitignore", "sub/skip.rs\n");
        write(r, "sub/Cargo.toml", "[package]\nname=\"x\"\n");
        write(r, "sub/src/lib.rs", "fn a() {}");
        write(r, "sub/skip.rs", "fn b() {}");
        let files = tracked_files(&r.join("sub"));
        assert!(files.iter().any(|f| f == "src/lib.rs"), "{files:?}");
        assert!(!files.iter().any(|f| f == "skip.rs"), "{files:?}");
    }

    #[test]
    fn changed_includes_untracked_new_modules() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "docs/feature-map.md",
            &format!(
                "{MAP_HEAD}| Login | done | `src/login.rs` | `tests/login.rs` | - | - | - | a |\n"
            ),
        );
        git(r, &["init", "-q"]);
        git(r, &["add", "-A"]);
        git(r, &["commit", "-q", "-m", "base"]);
        write(r, "src/novo.rs", "fn n() {}");
        let o = Options {
            changed: Some("HEAD".into()),
            ..opts(Nivel::Completo)
        };
        let rep = check(r, &o).unwrap();
        assert!(rep
            .findings
            .iter()
            .any(|f| f.kind == Kind::Drift && f.evidence.contains("src/novo.rs")));
    }

    #[test]
    fn changed_is_clean_when_the_row_is_touched_too() {
        let t = rust_repo();
        let r = t.path();
        write(
            r,
            "docs/feature-map.md",
            &format!("{MAP_HEAD}| Login | wip | `src/login.rs` | - | - | - | - | a |\n| Export | wip | `src/export/` | - | - | - | - | b |\n"),
        );
        git(r, &["init", "-q"]);
        git(r, &["add", "-A"]);
        git(r, &["commit", "-q", "-m", "base"]);
        write(r, "src/login.rs", "fn a() {}");
        write(
            r,
            "docs/feature-map.md",
            &format!("{MAP_HEAD}| Login | done | `src/login.rs` | - | - | - | - | a |\n| Export | wip | `src/export/` | - | - | - | - | b |\n"),
        );
        git(r, &["add", "-A"]);
        let o = Options {
            changed: Some("HEAD".into()),
            ..opts(Nivel::Completo)
        };
        let rep = check(r, &o).unwrap();
        assert!(
            rep.findings.iter().all(|f| f.kind != Kind::Drift),
            "{:?}",
            kinds(&rep)
        );
    }

    #[test]
    fn changed_with_a_bad_base_is_an_error() {
        let t = rust_repo();
        git(t.path(), &["init", "-q"]);
        let o = Options {
            changed: Some("no-such-ref".into()),
            ..opts(Nivel::Padrao)
        };
        assert!(check(t.path(), &o).is_err());
    }

    #[test]
    fn modules_are_derived_per_project_kind() {
        let files: Vec<String> = [
            "Cargo.toml",
            "src/lib.rs",
            "src/a.rs",
            "src/b/mod.rs",
            "tests/t.rs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let d = detect_files(&files);
        assert_eq!(
            module_of(&d, &files, "src/a.rs").as_deref(),
            Some("src/a.rs")
        );
        assert_eq!(
            module_of(&d, &files, "src/b/mod.rs").as_deref(),
            Some("src/b")
        );
        assert_eq!(module_of(&d, &files, "src/lib.rs"), None);
        assert_eq!(module_of(&d, &files, "tests/t.rs"), None);
        let ws: Vec<String> = [
            "rust/Cargo.toml",
            "rust/x/Cargo.toml",
            "rust/x/src/lib.rs",
            "rust/y/src/a.rs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let d = detect_files(&ws);
        assert_eq!(
            module_of(&d, &ws, "rust/x/src/lib.rs").as_deref(),
            Some("rust/x")
        );
        let node: Vec<String> = ["package.json", "src/app/index.ts", "src/util.ts"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let d = detect_files(&node);
        assert_eq!(
            module_of(&d, &node, "src/app/index.ts").as_deref(),
            Some("src/app")
        );
        assert_eq!(
            module_of(&d, &node, "src/util.ts").as_deref(),
            Some("src/util.ts")
        );
    }

    #[test]
    fn other_projects_have_no_modules() {
        let files = vec!["README.md".to_string(), "a/b.txt".to_string()];
        let d = detect_files(&files);
        assert_eq!(module_of(&d, &files, "a/b.txt"), None);
    }
}
