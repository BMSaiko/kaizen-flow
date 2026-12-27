use kf_sp::plan_cuts::plan_dirs_for;

#[test]
fn plan_dirs_include_the_vault_named_by_reports_root() {
    let t = tempfile::tempdir().unwrap();
    let data = t.path().join("data");
    let vault = t.path().join("vault");
    let repo = t.path().join("repo");
    let plans = vault.join("knowledge/projects/p/plans/_approved");
    std::fs::create_dir_all(vault.join("knowledge/infra/reports")).unwrap();
    std::fs::create_dir_all(&plans).unwrap();
    std::fs::create_dir_all(data.join("sps")).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    std::env::set_var("KF_SP_ROOT", data.join("sps"));
    let config = data.join("kaizen.config.json");

    assert!(!plan_dirs_for(&repo, "slug-x").contains(&plans));

    std::fs::write(
        &config,
        format!("{{\"reportsRoot\":{:?}}}", t.path().join("nope")),
    )
    .unwrap();
    assert!(!plan_dirs_for(&repo, "slug-x").contains(&plans));

    std::fs::write(&config, format!("{{\"reportsRoot\":{vault:?}}}")).unwrap();
    assert!(plan_dirs_for(&repo, "slug-x").contains(&plans));
    let from_vault = plan_dirs_for(&vault, "slug-x");
    assert_eq!(from_vault.iter().filter(|d| **d == plans).count(), 1);
}
