#![cfg(test)]

#[test]
fn gate_commands_do_not_inherit_the_sp_slug() {
    let repo = kf_test::scratch("gate-env-slug");
    kf_test::git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(
        repo.join("kaizen.config.json"),
        r#"{"gate":{"full":["test -z \"$KF_SLUG\""]}}"#,
    )
    .unwrap();
    kf_test::git(&repo, &["add", "."]);
    kf_test::git(&repo, &["commit", "-q", "-m", "init"]);
    std::env::set_var("KF_SLUG", "some-sp");
    let (_, err, rc) = kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        repo.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 0, "{err}");
}
