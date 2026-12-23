pub fn applies_hook_rewrites() -> bool {
    supported(
        std::env::var("CLAUDECODE").ok().as_deref(),
        std::env::var("KF_HARNESS").ok().as_deref(),
    )
}

fn supported(claude_code: Option<&str>, harness: Option<&str>) -> bool {
    claude_code == Some("1") && matches!(harness, None | Some("" | "claude"))
}

#[cfg(test)]
mod tests {
    use super::supported;

    #[test]
    fn only_claude_code_itself_applies_changed_input() {
        assert!(supported(Some("1"), None));
        assert!(!supported(Some("1"), Some("pi")));
        assert!(!supported(None, None));
    }
}
