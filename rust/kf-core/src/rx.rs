pub use regex;

#[macro_export]
macro_rules! rx {
    ($pattern:literal) => {{
        static CELL: std::sync::OnceLock<$crate::rx::regex::Regex> = std::sync::OnceLock::new();
        #[allow(
            clippy::expect_used,
            reason = "the pattern is a literal and clippy::invalid_regex checks it"
        )]
        let compiled =
            CELL.get_or_init(|| $crate::rx::regex::Regex::new($pattern).expect("literal regex"));
        compiled
    }};
}

#[allow(
    clippy::expect_used,
    reason = "callers pass literals joined with regex::escape output, which always compiles"
)]
pub fn built(pattern: &str) -> regex::Regex {
    regex::Regex::new(pattern).expect("pattern built from literals and escaped text")
}

#[cfg(test)]
mod tests {
    #[test]
    fn rx_matches_and_compiles_once() {
        let compile = || crate::rx!(r"^a\d+$");
        assert!(compile().is_match("a12"));
        assert!(!compile().is_match("12"));
        assert!(std::ptr::eq(compile(), compile()));
    }
}
