use kf_guard::mutate::{marker_path, weak_marker};

#[test]
fn weak_marker_blocks_only_when_weak() {
    let slug = format!("kf-marker-test-{}", std::process::id());
    assert!(weak_marker(&slug).is_none());
    std::fs::create_dir_all(marker_path(&slug).parent().unwrap()).unwrap();
    std::fs::write(
        marker_path(&slug),
        r#"{"weak":true,"survivors":[{"file":"a"}]}"#,
    )
    .unwrap();
    assert!(weak_marker(&slug).unwrap().contains("1 mutante"));
    std::fs::write(marker_path(&slug), r#"{"weak":false,"survivors":[]}"#).unwrap();
    assert!(weak_marker(&slug).is_none());
    std::fs::remove_file(marker_path(&slug)).unwrap();
}
