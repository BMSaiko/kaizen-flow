#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn test_data_and_compile_time_includes_are_not_findings() {
    let root = std::env::temp_dir().join(format!("kf-auditar-noise-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    put(&root, "scripts/fixtures/bad/config.json", "{\n\"a\":\n");
    put(
        &root,
        "scripts/fixtures/path.json",
        "{\"v\": \"../escape\"}\n",
    );
    put(
        &root,
        "src/lib.rs",
        "const T: &str = include_str!(\"../data.txt\");\nconst B: &[u8] = include_bytes!(\"../data.bin\");\n",
    );
    let header = ["-----BEGIN PRIVATE", "KEY-----\n"].join(" ");
    put(&root, "scripts/fixtures/key.txt", &header);
    put(
        &root,
        "src/tested.rs",
        "#[cfg(test)]\nmod tests {\n    const P: &str = \"../x\";\n}\n",
    );
    put(
        &root,
        "src/lone.rs",
        "#[cfg(test)]\nuse std::fs;\nconst P: &str = \"../live\";\n",
    );
    put(&root, "src/real.json", "{\n\"a\":\n");
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);

    let repo = root.to_string_lossy().into_owned();
    let args: Vec<String> = ["--repo", &repo, "--modo", "total", "--no-baseline"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (out, err, rc) = kf_quality::auditar::run(&args);
    fs::remove_dir_all(&root).unwrap();

    assert_eq!(rc, 1, "{out}{err}");
    assert!(out.contains("src/real.json"), "{out}");
    assert!(out.contains("scripts/fixtures/key.txt"), "{out}");
    assert!(!out.contains("config.json"), "{out}");
    assert!(!out.contains("path.json"), "{out}");
    assert!(!out.contains("src/lib.rs"), "{out}");
    assert!(!out.contains("src/tested.rs"), "{out}");
    assert!(out.contains("src/lone.rs"), "{out}");
}
