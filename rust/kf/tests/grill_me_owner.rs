use std::path::PathBuf;

fn skill_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/skills/grill-me")
}

fn skill() -> String {
    std::fs::read_to_string(skill_dir().join("SKILL.md")).unwrap()
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(heading)
        .unwrap_or_else(|| panic!("missing {heading}"));
    let rest = &text[start + heading.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn stop_section_requires_owner_and_reason_per_criterion() {
    let text = skill();
    let stop = section(&text, "## 4. Paragem");
    assert!(stop.contains("dono e porquê"));
    assert!(stop.contains("e se não existisse?"));
    assert!(stop.contains("apagar"));
}

#[test]
fn rounds_section_limits_challenge_to_one_per_round() {
    let text = skill();
    let rounds = section(&text, "## 3. Rondas");
    assert!(rounds.contains("1 pergunta de contestação por ronda"));
    assert!(rounds.contains("critérios de sucesso e limites"));
}

#[test]
fn skip_grill_has_no_challenge_and_defers_to_assumptions() {
    let text = skill();
    let stop = section(&text, "## 4. Paragem");
    assert!(stop.contains("`skip grill`: sem contestação"));
    assert!(stop.contains("`Assunções`"));
}

#[test]
fn cases_file_has_owner_challenge_case() {
    let cases = std::fs::read_to_string(skill_dir().join("references/casos.md")).unwrap();
    assert!(cases.contains("critério sem dono"));
}
