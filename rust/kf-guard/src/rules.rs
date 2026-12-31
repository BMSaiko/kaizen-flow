use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct PathRule {
    name: String,
    markers: Vec<String>,
}

#[derive(Deserialize)]
struct Readers {
    programs: Vec<String>,
}

#[derive(Deserialize)]
struct EnvDump {
    always: Vec<String>,
    bare: Vec<String>,
}

#[derive(Deserialize)]
struct DockerRule {
    name: String,
    markers: Vec<String>,
}

#[derive(Deserialize)]
struct Rules {
    #[serde(default)]
    docker_rule: Vec<DockerRule>,
    allow: Vec<String>,
    path_rule: Vec<PathRule>,
    readers: Readers,
    env_dump: EnvDump,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub rule: String,
}

#[allow(
    clippy::expect_used,
    reason = "the rules file is embedded at build time and every rule test parses it"
)]
fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| toml::from_str(include_str!("../guard-rules.toml")).expect("guard rules"))
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect::<String>()
        .replace("$HOME", "~")
        .replace("${HOME}", "~")
}

fn dotfile_matches(part: &str, prefix: &str) -> bool {
    part.strip_prefix(prefix).is_some_and(|rest| {
        rest.starts_with("rc") || !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}

fn marker_matches(marker: &str, token: &str) -> bool {
    match marker.strip_prefix('^') {
        Some(prefix) => token.split('/').any(|part| dotfile_matches(part, prefix)),
        None => token.contains(marker),
    }
}

fn path_hit(text: &str) -> Option<String> {
    let r = rules();
    let cleaned = clean(text).replace(".env(", "(");
    let candidates: Vec<&str> = cleaned
        .split(|c: char| {
            c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | '<' | '>' | '=' | '@')
        })
        .filter(|t| !t.is_empty())
        .collect();
    for token in candidates {
        if r.allow.iter().any(|a| token.ends_with(a.as_str())) {
            continue;
        }
        for rule in &r.path_rule {
            if rule.markers.iter().any(|m| marker_matches(m, token)) {
                return Some(rule.name.clone());
            }
        }
    }
    None
}

fn base_name(token: &str) -> &str {
    token.rsplit('/').next().unwrap_or(token)
}

fn segments(command: &str) -> Vec<Vec<String>> {
    let spaced = command
        .replace("&&", " ; ")
        .replace("||", " ; ")
        .replace(['|', '\n'], " ; ");
    spaced
        .split(';')
        .map(|s| s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|s: &Vec<String>| !s.is_empty())
        .collect()
}

fn env_dump_hit(command: &str) -> bool {
    let r = rules();
    segments(&clean(&super::literals::blank(command)))
        .iter()
        .any(|seg| {
            let program = base_name(&seg[0]);
            if r.env_dump.always.iter().any(|p| p == program) {
                return true;
            }
            if program == "set" {
                return seg.len() == 1;
            }
            r.env_dump.bare.iter().any(|p| p == program)
                && seg[1..].iter().all(|a| a.starts_with('-') || a == "-p")
        })
}

const PATH_PRODUCERS: [&str; 13] = [
    "find", "fd", "ls", "git", "kf", "pwd", "date", "mktemp", "realpath", "command", "which",
    "basename", "dirname",
];

fn starts_word(before: &str) -> bool {
    before.is_empty() || before.ends_with([' ', '"', '\'', '/', '=', '<', '>'])
}

fn ends_word(after: &str) -> bool {
    after.is_empty() || after.starts_with([' ', '"', '\'', '/', '.', ')', '<', '>'])
}

fn plain_variable(rest: &str) -> bool {
    rest.split_once('}').is_some_and(|(name, after)| {
        let base = name.split(['#', '%']).next().unwrap_or_default();
        base.chars().all(|c| c.is_alphanumeric() || c == '_') && ends_word(after)
    })
}

fn path_substitution(rest: &str) -> bool {
    let program = rest.split([' ', ')']).next().unwrap_or_default();
    if !PATH_PRODUCERS.contains(&program) {
        return false;
    }
    let mut depth = 1;
    for (at, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return ends_word(&rest[at + 1..]);
        }
    }
    true
}

fn synthesizes_name(args: &str) -> bool {
    args.contains('`')
        || args
            .match_indices("${")
            .any(|(at, _)| !(starts_word(&args[..at]) && plain_variable(&args[at + 2..])))
        || args
            .match_indices("$(")
            .any(|(at, _)| !(starts_word(&args[..at]) && path_substitution(&args[at + 2..])))
}

fn indirect_read(command: &str) -> bool {
    let r = rules();
    let text = super::literals::blank(command);
    segments(&text).iter().any(|seg| {
        let program = base_name(&seg[0]);
        r.readers.programs.iter().any(|p| p == program) && synthesizes_name(&seg[1..].join(" "))
    })
}

fn decoded_hit(command: &str) -> Option<String> {
    let lower = command.to_lowercase();
    if (lower.contains("base64 -d") || lower.contains("base64 --decode"))
        && (lower.contains("| sh")
            || lower.contains("| bash")
            || lower.contains("|sh")
            || lower.contains("|bash"))
    {
        return Some("encoded-exec".to_string());
    }
    None
}

fn docker_hit(command: &str) -> Option<String> {
    let r = rules();
    let cleaned = clean(command);
    for seg in segments(&cleaned) {
        if base_name(&seg[0]) != "docker" && base_name(&seg[0]) != "podman" {
            continue;
        }
        let joined = seg.join(" ");
        for rule in &r.docker_rule {
            if rule.markers.iter().any(|m| joined.contains(m.as_str())) {
                return Some(rule.name.clone());
            }
        }
    }
    None
}

fn bash_hit(command: &str) -> Option<Hit> {
    if let Some(rule) = docker_hit(command) {
        return Some(Hit { rule });
    }
    if let Some(rule) = path_hit(command) {
        return Some(Hit { rule });
    }
    if env_dump_hit(command) {
        return Some(Hit {
            rule: "env-dump".into(),
        });
    }
    if let Some(rule) = decoded_hit(command) {
        return Some(Hit { rule });
    }
    if indirect_read(command) {
        return Some(Hit {
            rule: "indirect-read".into(),
        });
    }
    None
}

pub fn evaluate(tool: &str, input: &Value) -> Option<Hit> {
    match tool {
        "Bash" => {
            let command = input.get("command").and_then(Value::as_str)?;
            bash_hit(command)
        }
        "Read" | "Grep" | "Glob" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            ["file_path", "notebook_path", "path", "pattern", "glob"]
                .iter()
                .filter_map(|k| input.get(k).and_then(Value::as_str))
                .find_map(path_hit)
                .map(|rule| Hit { rule })
        }
        _ => None,
    }
}
