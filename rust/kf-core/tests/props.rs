use kf_core::context_guard::state;
use kf_core::env_scrub::{is_sensitive, names_to_remove};
use proptest::prelude::*;

fn rank(label: &str) -> u8 {
    match label {
        "ok" => 0,
        "aviso" => 1,
        "limite" => 2,
        other => panic!("unexpected state {other}"),
    }
}

proptest! {
    #[test]
    fn state_is_monotonic_in_tokens(limit in 1i128..10_000_000, a in 0i128..20_000_000, b in 0i128..20_000_000) {
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        prop_assert!(rank(state(low, limit)) <= rank(state(high, limit)));
    }

    #[test]
    fn state_limit_dominates(limit in 1i128..10_000_000, extra in 0i128..10_000_000) {
        prop_assert_eq!(state(limit + extra, limit), "limite");
    }

    #[test]
    fn state_far_below_limit_is_ok(limit in 100i128..10_000_000) {
        prop_assert_eq!(state(0, limit), "ok");
    }

    #[test]
    fn sensitive_suffix_is_always_sensitive(prefix in "[A-Z][A-Z0-9_]{0,12}", idx in 0usize..4) {
        let suffixes = ["_API_KEY", "_TOKEN", "_SECRET", "_PASSWORD"];
        let name = format!("{prefix}{}", suffixes[idx]);
        prop_assert!(is_sensitive(&name));
        prop_assert!(is_sensitive(&name.to_ascii_lowercase()));
    }

    #[test]
    fn always_keep_names_are_never_removed(idx in 0usize..5) {
        let kept = ["SSH_AUTH_SOCK", "KF_GUARD", "KF_GUARD_CONTEXT", "KF_GUARD_LOG", "KF_ENV_KEEP"];
        let removed = names_to_remove(vec![kept[idx].to_string()], "");
        prop_assert!(removed.is_empty());
    }
}
