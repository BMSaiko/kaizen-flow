fn rule(command: &str) -> Option<String> {
    kf_guard::rules::evaluate("Bash", &serde_json::json!({ "command": command })).map(|h| h.rule)
}

#[test]
fn everyday_commands_pass() {
    for ok in [
        "set -e; ls",
        "set -euo pipefail\nls",
        "set -a; set +a",
        "grep -E 'a|env' src/main.rs",
        "grep -n '.env_remove(\"X\")' src/main.rs",
        "cat > t.rs <<'EOF'\ncmd.env(\"HOME\", h).env_remove(\"KF_ROOT\");\nEOF",
        "cat \"${DIR}/notes.md\"",
        "head -5 ${FILE}",
        "cat \"$(find . -name x.md)\"",
        "cat $(git ls-files | head -1)",
        "sed -n 1p \"$(kf sp-path x)\"",
        "cat $(pwd)/a.md",
        "cat \"$(command -v tool)\"",
        "cp a $D/$(basename $P).orig",
        "cp $f .claude/${f#core/}",
    ] {
        assert_eq!(rule(ok), None, "{ok}");
    }
}

#[test]
fn risky_commands_stay_flagged() {
    for (bad, expected) in [
        ("set", "env-dump"),
        ("env | sort", "env-dump"),
        ("export -p", "env-dump"),
        ("cat .env", "dotenv"),
        ("cat .env.local", "dotenv"),
        ("cat .envrc", "dotenv"),
        ("cat .env*", "dotenv"),
        ("cat ${DIR}/.env", "dotenv"),
        ("cat ${F}nv", "indirect-read"),
        ("cat .e${F}", "indirect-read"),
        ("cat ${F:-x}", "indirect-read"),
        ("cat $(echo .e)nv", "indirect-read"),
        ("cat $(printf x)", "indirect-read"),
        ("cat .e$(ls x)", "indirect-read"),
        ("cat $(ls x)nv", "indirect-read"),
    ] {
        assert_eq!(rule(bad).as_deref(), Some(expected), "{bad}");
    }
}
