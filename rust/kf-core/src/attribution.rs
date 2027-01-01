pub const REASON: &str = "agent attribution (Claude-Session, Co-Authored-By, Generated with) is forbidden in commits and PRs: remove the line";

pub fn found_in(command: &str) -> bool {
    crate::rx!(
        r#"(?im)(^|["'])[ \t]*(claude-session|co-authored-by)[ \t]*:|generated with \[?claude"#
    )
    .is_match(command)
}

pub fn strip_lines(text: &str) -> String {
    crate::rx!(r"(?im)^.*(co-authored-by|claude-session|generated with).*\n?")
        .replace_all(text, "")
        .into_owned()
}
