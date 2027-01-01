use kf_sp::sp_gates::detect_gates;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

const RUST_LINTS: [&str; 1] = ["unreachable_pub"];
const CLIPPY_LINTS: [&str; 4] = [
    "unwrap_used",
    "expect_used",
    "allow_attributes_without_reason",
    "too_many_lines",
];
const CLIPPY_KEYS: [&str; 2] = ["allow-unwrap-in-tests", "allow-expect-in-tests"];
const CLIPPY_FILES: [&str; 2] = ["clippy.toml", ".clippy.toml"];
const LINT_STEPS: [&str; 3] = ["cargo clippy", "npm run lint", "ruff check"];

#[derive(Default)]
struct Plan {
    writes: Vec<(PathBuf, String)>,
    gate: Vec<String>,
    notes: Vec<String>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.gate.is_empty()
    }

    fn targets(&self, dest: &Path) -> String {
        let mut names: Vec<String> = self
            .writes
            .iter()
            .map(|(p, _)| p.strip_prefix(dest).unwrap_or(p).display().to_string())
            .collect();
        if !self.gate.is_empty() {
            names.push("gate.full in kaizen.config.json".into());
        }
        names.join(", ")
    }
}

struct Manifest {
    path: PathBuf,
    name: String,
    text: String,
    table: Table,
}

fn parse(text: &str) -> Result<Table, toml::de::Error> {
    text.trim_start_matches('\u{feff}').parse::<Table>()
}

fn load(dir: &Path, name: &str) -> Result<Manifest, String> {
    let path = dir.join("Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
    let table = parse(&text).map_err(|_| format!("{name}: not valid TOML"))?;
    Ok(Manifest {
        path,
        name: name.to_string(),
        text,
        table,
    })
}

fn strings<'a>(table: &'a Table, key: &str) -> Vec<&'a str> {
    table
        .get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn expand(dest: &Path, pattern: &str) -> Result<Vec<PathBuf>, String> {
    let base = glob::Pattern::escape(&dest.to_string_lossy());
    let paths = glob::glob(&format!("{base}/{pattern}"))
        .map_err(|_| format!("member pattern {pattern}: not valid"))?;
    Ok(paths.flatten().filter(|p| p.is_dir()).collect())
}

fn members(dest: &Path, workspace: &Table) -> Result<Vec<Manifest>, String> {
    let mut skip = Vec::new();
    for pattern in strings(workspace, "exclude") {
        skip.extend(expand(dest, pattern)?);
    }
    let mut dirs = Vec::new();
    for pattern in strings(workspace, "members") {
        let found = expand(dest, pattern)?;
        if found.is_empty() && !pattern.contains(['*', '?', '[']) {
            return Err(format!("member {pattern}: directory not found"));
        }
        dirs.extend(found.into_iter().filter(|d| !skip.contains(d)));
    }
    dirs.sort();
    dirs.dedup();
    dirs.iter()
        .filter(|d| d.as_path() != dest)
        .map(|d| {
            let name = d.strip_prefix(dest).unwrap_or(d).join("Cargo.toml");
            load(d, &name.display().to_string())
        })
        .collect()
}

fn appended(manifest: &Manifest, block: &str) -> Result<(PathBuf, String), String> {
    let gap = if manifest.text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let text = format!("{}{gap}{block}", manifest.text);
    parse(&text).map_err(|_| format!("{}: lint tables cannot be appended", manifest.name))?;
    Ok((manifest.path.clone(), text))
}

fn lint_block(prefix: &str) -> String {
    let deny =
        |names: &[&str]| -> String { names.iter().map(|n| format!("{n} = \"deny\"\n")).collect() };
    format!(
        "[{prefix}.rust]\n{}\n[{prefix}.clippy]\n{}",
        deny(&RUST_LINTS),
        deny(&CLIPPY_LINTS)
    )
}

fn table_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a Table> {
    path.iter()
        .try_fold(table, |t, key| t.get(*key).and_then(Value::as_table))
}

fn inherits(manifest: &Manifest) -> bool {
    table_at(&manifest.table, &["lints"])
        .and_then(|l| l.get("workspace"))
        .and_then(Value::as_bool)
        == Some(true)
}

fn denied(lints: Option<&Table>, group: &str, name: &str) -> bool {
    let level = lints
        .and_then(|l| table_at(l, &[group]))
        .and_then(|g| g.get(name));
    let level = match level {
        Some(Value::Table(t)) => t.get("level").and_then(Value::as_str),
        other => other.and_then(Value::as_str),
    };
    matches!(level, Some("deny" | "forbid"))
}

fn missing_lints(lints: Option<&Table>) -> Vec<String> {
    let rust = RUST_LINTS.iter().map(|n| ("rust", n));
    let clippy = CLIPPY_LINTS.iter().map(|n| ("clippy", n));
    rust.chain(clippy)
        .filter(|(group, name)| !denied(lints, group, name))
        .map(|(_, name)| name.to_string())
        .collect()
}

fn plan_tables(root: &Manifest, members: &[Manifest], plan: &mut Plan) {
    let workspace = root.table.contains_key("workspace");
    let prefix = if workspace {
        "workspace.lints"
    } else {
        "lints"
    };
    let all = || std::iter::once(root).chain(members);
    let configured = table_at(&root.table, &["workspace", "lints"]).is_some()
        || all().any(|m| m.table.contains_key("lints"));
    if configured {
        let path: &[&str] = if workspace {
            &["workspace", "lints"]
        } else {
            &["lints"]
        };
        let missing = missing_lints(table_at(&root.table, path));
        if !missing.is_empty() {
            plan.notes.push(format!(
                "existing [{prefix}] kept as it is; not on deny: {}",
                missing.join(", ")
            ));
        }
        for m in all().filter(|m| workspace && m.table.contains_key("package") && !inherits(m)) {
            plan.notes.push(format!(
                "{} does not inherit the rules: needs `[lints] workspace = true`",
                m.name
            ));
        }
        return;
    }
    match table_writes(root, members, prefix) {
        Ok(writes) => plan.writes.extend(writes),
        Err(why) => plan.notes.push(format!("no manifest changed, {why}")),
    }
}

fn table_writes(
    root: &Manifest,
    members: &[Manifest],
    prefix: &str,
) -> Result<Vec<(PathBuf, String)>, String> {
    let inherit = "[lints]\nworkspace = true\n";
    let mut block = lint_block(prefix);
    if prefix != "lints" && root.table.contains_key("package") {
        block = format!("{block}\n{inherit}");
    }
    let mut writes = vec![appended(root, &block)?];
    for member in members {
        writes.push(appended(member, inherit)?);
    }
    Ok(writes)
}

fn plan_clippy_toml(dest: &Path, plan: &mut Plan) {
    let found = CLIPPY_FILES.iter().find(|f| dest.join(f).exists());
    let Some(file) = found else {
        let text = CLIPPY_KEYS
            .iter()
            .map(|k| format!("{k} = true\n"))
            .collect();
        plan.writes.push((dest.join(CLIPPY_FILES[0]), text));
        return;
    };
    let table = fs::read_to_string(dest.join(file))
        .ok()
        .and_then(|t| parse(&t).ok())
        .unwrap_or_default();
    let missing: Vec<&str> = CLIPPY_KEYS
        .into_iter()
        .filter(|k| table.get(*k).and_then(Value::as_bool) != Some(true))
        .collect();
    if !missing.is_empty() {
        plan.notes.push(format!(
            "existing {file} kept as it is; missing: {}",
            missing.join(", ")
        ));
    }
}

fn plan_cargo(dest: &Path, plan: &mut Plan) -> Result<(), String> {
    let root = load(dest, "Cargo.toml")?;
    let members = match table_at(&root.table, &["workspace"]) {
        Some(workspace) => members(dest, workspace)?,
        None => Vec::new(),
    };
    plan_tables(&root, &members, plan);
    plan_clippy_toml(dest, plan);
    Ok(())
}

fn workflows_run_clippy(dest: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dest.join(".github/workflows")) else {
        return false;
    };
    entries
        .flatten()
        .any(|e| fs::read_to_string(e.path()).is_ok_and(|t| t.contains("clippy")))
}

fn plan_gate(dest: &Path, plan: &mut Plan) {
    let config = match fs::read_to_string(dest.join("kaizen.config.json")) {
        Ok(text) => {
            serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok()
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Some(serde_json::json!({})),
        Err(_) => None,
    };
    let Some(config) = config.filter(serde_json::Value::is_object) else {
        plan.notes
            .push("gate not written: kaizen.config.json is unreadable".into());
        return;
    };
    let commands = detect_gates(dest);
    if !commands
        .iter()
        .any(|c| LINT_STEPS.iter().any(|step| c.contains(step)))
    {
        return;
    }
    match config.get("gate") {
        None => {
            plan.gate = commands;
            if dest.join("Cargo.toml").exists() {
                plan.gate.push("kf guard diff --comments".into());
            }
        }
        Some(gate) if !gate.to_string().contains("clippy") && dest.join("Cargo.toml").exists() => {
            plan.notes
                .push("existing gate kept as it is; it does not run clippy".into());
        }
        Some(_) => {}
    }
}

fn build(dest: &Path) -> Plan {
    let mut plan = Plan::default();
    let cargo = dest.join("Cargo.toml").exists();
    if cargo {
        if let Err(why) = plan_cargo(dest, &mut plan) {
            plan.notes.push(format!("nothing changed, {why}"));
            return plan;
        }
    }
    plan_gate(dest, &mut plan);
    if !cargo {
        let covered = !plan.gate.is_empty()
            || fs::read_to_string(dest.join("kaizen.config.json"))
                .is_ok_and(|t| LINT_STEPS.iter().any(|step| t.contains(step)));
        if !covered {
            plan.notes.push(
                "lint rules are not covered for this project: add a linter to gate.full by hand"
                    .into(),
            );
        }
    } else if !workflows_run_clippy(dest) {
        plan.notes
            .push("no CI workflow runs clippy: `kf docs-init --only ci` writes one".into());
    }
    plan
}

fn is_new(dest: &Path) -> bool {
    kf_git::stdout_in(dest, &["rev-parse", "--is-inside-work-tree"])
        .is_some_and(|s| s.trim() == "true")
        && kf_git::stdout_in(dest, &["rev-list", "-n", "1", "--all"])
            .is_some_and(|s| s.trim().is_empty())
}

pub(crate) fn run(
    dest: &Path,
    accept: bool,
    command: &str,
    write_gate: impl Fn(&Path, &[String]) -> Result<(), String>,
) -> Result<String, String> {
    let manifests = ["Cargo.toml", "package.json", "pyproject.toml", "go.mod"];
    let extra = ["pytest.ini", "setup.cfg"];
    if !manifests
        .iter()
        .chain(&extra)
        .any(|f| dest.join(f).exists())
    {
        return Ok(String::new());
    }
    let plan = build(dest);
    let mut out = String::new();
    if !plan.is_empty() {
        if accept || is_new(dest) {
            for (path, text) in &plan.writes {
                fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            if !plan.gate.is_empty() {
                write_gate(dest, &plan.gate)?;
            }
            out += &format!("lint: wrote {}\n", plan.targets(dest));
            if !plan.gate.is_empty() {
                out +=
                    "lint: run `kf gate --full` before each push; the push guard now asks for it\n";
            }
        } else {
            out += &format!(
                "lint: nothing changed; `{command}` would write {}\n",
                plan.targets(dest)
            );
        }
    }
    for note in &plan.notes {
        out += &format!("lint: {note}\n");
    }
    Ok(out)
}
