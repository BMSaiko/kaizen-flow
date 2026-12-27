use kf_guard::risk::{approved, assess, Risk};

fn gh<'a>(
    config: Result<&'a str, &'a str>,
    files: &'a str,
    changed: u64,
) -> impl Fn(&[&str]) -> Result<String, String> + 'a {
    move |args: &[&str]| match args {
        ["pr", "view", ..] => Ok(format!(
            r#"{{"number":7,"headRefOid":"abcdef1234","baseRefName":"main","changedFiles":{changed},"url":"https://github.com/o/r/pull/7"}}"#
        )),
        ["api", path, ..] if path.contains("contents") => {
            config.map(String::from).map_err(String::from)
        }
        _ => Ok(files.to_string()),
    }
}

const CONFIG: &str = r#"{"riskPaths":["guard/**"]}"#;

#[test]
fn flags_new_and_old_paths_only_when_listed() {
    let hit = assess(
        &gh(Ok(CONFIG), "docs/a.md\tguard/a.rs\n", 1),
        Some("7"),
        None,
    );
    assert_eq!(hit.unwrap().unwrap().files, ["guard/a.rs"]);
    let clean = assess(&gh(Ok(CONFIG), "docs/a.md\t\n", 1), Some("7"), None);
    assert_eq!(clean.unwrap(), None);
}

#[test]
fn repo_without_the_key_or_config_is_unchanged() {
    for config in [Ok("{}"), Err("gh: Not Found (HTTP 404)")] {
        let got = assess(&gh(config, "guard/a.rs\t\n", 1), Some("7"), None);
        assert_eq!(got.unwrap(), None);
    }
}

#[test]
fn unknown_file_list_is_an_error() {
    assert!(assess(&gh(Ok(CONFIG), "docs/a.md\t\n", 2), Some("7"), None).is_err());
    assert!(assess(&gh(Err("HTTP 500"), "", 0), Some("7"), None).is_err());
}

#[test]
fn only_a_yes_to_this_pr_and_commit_approves() {
    let risk = Risk {
        number: 7,
        head: "abcdef1234".into(),
        files: vec![],
    };
    let row = |kind: &str, q: &str, a: &str| {
        format!(r#"{{"type":"{kind}","toolUseResult":{{"answers":{{"{q}":"{a}"}}}}}}"#)
    };
    assert!(approved(
        &row("user", "Merge #7 at abcdef1?", "Sim (Recommended)"),
        &risk
    ));
    for (kind, q, a) in [
        ("user", "Merge #7 at abcdef1?", "Não"),
        ("user", "Merge #7 at abcdef1?", "Simplesmente não"),
        ("user", "Merge #77 at abcdef1?", "Sim"),
        ("user", "Merge #7 at 0000000?", "Sim"),
        ("assistant", "Merge #7 at abcdef1?", "Sim"),
    ] {
        assert!(!approved(&row(kind, q, a), &risk), "{kind} {q} {a}");
    }
}
