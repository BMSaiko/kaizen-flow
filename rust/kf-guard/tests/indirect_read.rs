fn rule(command: &str) -> Option<String> {
    kf_guard::rules::evaluate("Bash", &serde_json::json!({ "command": command })).map(|h| h.rule)
}

#[test]
fn literal_backticks_and_arithmetic_are_not_indirect_reads() {
    for ok in [
        "sed -i '3s/`kf ci-watch`, (x/`kf ci-watch` (x/' SKILL.md",
        "grep -oE '/[^ \"`]*poda\\.md' notes.md",
        "curl -s -w '%{http_code}' -d '${x}' localhost",
        "sed -n \"$((L-10)),$((L+110))p\" src/lib.rs",
        "sed -n \"1,$((end - 1))p\" a.md",
        "grep \\`x\\` a.md",
        "cat > n.md <<'EOF'\ncat $(echo a)\nEOF",
    ] {
        assert_eq!(rule(ok), None, "{ok}");
    }
}

#[test]
fn real_substitutions_are_still_flagged() {
    for bad in [
        "cat $(echo .e)nv",
        "cat \"$(echo .e)nv\"",
        "cat `echo .e`nv",
        "cat ${F}nv",
        "echo 'a' && cat $(echo .e)nv",
        "echo \"don't\"; cat $(echo .e)nv; echo \"don't\"",
        "echo a # don't\ncat $(echo .e)nv\necho 'b'",
        "cat <<'EOF'\ndon't\nEOF\ncat $(echo .e)nv\necho 'b'",
        "echo $'a\\'' ; cat $(echo .e)nv ; echo ''",
        "cat $((echo .e); true)nv",
        "bash -c 'true; cat $(echo .e)nv'",
        "echo 'unbalanced; cat $(echo .e)nv",
    ] {
        assert_eq!(rule(bad).as_deref(), Some("indirect-read"), "{bad}");
    }
}
