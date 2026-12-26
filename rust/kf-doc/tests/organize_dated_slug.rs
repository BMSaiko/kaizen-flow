use std::fs;

#[test]
fn a_slug_that_already_ends_in_a_date_keeps_its_name() {
    let root = std::env::temp_dir().join(format!("kf-organize-dated-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join("demo/sp/TODO");
    fs::create_dir_all(&dir).unwrap();
    let sp = |name: &str, slug: &str, date: &str| {
        let text = format!(
            "---\nphase: SP\nslug: {slug}\ndate: {date}\nstatus: TODO\nproject: demo\n---\n"
        );
        fs::write(dir.join(name), text).unwrap();
    };
    sp("demo-a-2026-12-15.md", "demo-a-2026-12-15", "2026-12-15");
    sp("demo-b-2026-12-15.md", "demo-b-2026-12-15", "2026-12-16");
    sp("demo-c.md", "demo-c", "2026-12-15");

    let actions = kf_doc::organize::plan(&root, None);
    let targets: Vec<String> = actions
        .iter()
        .map(|a| a.target.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    fs::remove_dir_all(&root).unwrap();

    assert_eq!(targets, vec!["demo-c-2026-12-15.md".to_string()]);
}
