#![cfg(test)]
use kf_sp::sp_gates::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn tmp(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-sp-gates-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn gate(cmd: &str, cwd: &Path, inputs: &[&str]) -> RunGate {
    let mut g = RunGate::new(cmd, &cwd.to_string_lossy(), 30);
    g.inputs = inputs.iter().map(|s| s.to_string()).collect();
    g
}

#[test]
fn sp_gates_parse_reads_attributes() {
    let text = "---\ngates:\n  - cmd: echo a\n    cwd: '~/x'\n    timeout: 5\n    inputs: a/*.py, 'b.md'\n  - cmd: echo b\nother: 1\n  - cmd: out\n---\n";
    let gates = parse_run_gates(text);
    assert_eq!(gates.len(), 2);
    assert_eq!(gates[0].timeout, 5);
    assert!(gates[0].timeout_declared);
    assert_eq!(gates[0].inputs, vec!["a/*.py", "b.md"]);
    assert!(gates[0].cwd.ends_with("/x") && !gates[0].cwd.starts_with('~'));
    assert_eq!(gates[1].timeout, DEFAULT_TIMEOUT);
    assert_eq!(gates[1].cwd, ".");
}

#[test]
fn sp_gates_warns_only_for_full_suite_without_timeout() {
    let g = |cmd: &str, declared: bool| {
        let mut g = RunGate::new(cmd, ".", 300);
        g.timeout_declared = declared;
        g
    };
    assert_eq!(warnings(&[g("pytest scripts -q", false)]).len(), 1);
    assert!(warnings(&[g("pytest scripts -q", true)]).is_empty());
    assert!(warnings(&[g("pytest scripts/x -q", false)]).is_empty());
}

#[test]
fn sp_gates_stops_at_first_blocking_red_and_table_marks_rest() {
    let d = tmp("stop");
    let gates = vec![
        gate("echo a", &d, &[]),
        gate("echo b; exit 3", &d, &[]),
        gate("echo c", &d, &[]),
    ];
    let results = run_gates(&gates, None);
    assert_eq!(results.len(), 2);
    assert!(!succeeded(&results, &gates));
    let t = table(&results, 3);
    assert!(t.contains("| 2 | `echo b; exit 3` | 3 | VERMELHO |"));
    assert!(t.ends_with("| 3 | — | — | não correu |"));
    assert!(summary(&results).contains("    b"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_tail_keeps_last_ten_lines() {
    let d = tmp("tail");
    let results = run_gates(&[gate("seq 1 30", &d, &[])], None);
    assert_eq!(results[0].tail.lines().count(), 10);
    assert!(results[0].tail.starts_with("21\n") && results[0].tail.ends_with("30"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_timeout_kills_the_group_with_rc_124() {
    let d = tmp("timeout");
    let mut g = gate("echo start; sleep 20", &d, &[]);
    g.timeout = 1;
    let start = Instant::now();
    let results = run_gates(&[g], None);
    assert!(start.elapsed().as_secs() < 10);
    assert_eq!((results[0].rc, results[0].timeout), (124, true));
    assert_eq!(results[0].tail, "start");
    assert!(table(&results, 1).contains("TIMEOUT"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_cache_hash_is_stable_and_follows_content() {
    let d = tmp("hash");
    std::fs::create_dir_all(d.join("s")).unwrap();
    std::fs::write(d.join("s/a.txt"), "1").unwrap();
    std::fs::write(d.join(".hid.txt"), "h").unwrap();
    let g = gate("echo x", &d, &["s/*.txt", "*.txt"]);
    let h1 = input_hash(&g).unwrap();
    assert_eq!(h1, input_hash(&g).unwrap());
    assert_eq!(h1.len(), 64);
    std::fs::write(d.join("s/a.txt"), "2").unwrap();
    assert_ne!(h1, input_hash(&g).unwrap());
    assert!(input_hash(&gate("echo x", &d, &[])).is_none());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_cache_skips_green_gate_and_reruns_after_change() {
    let d = tmp("cache");
    std::fs::write(d.join("a.txt"), "1").unwrap();
    let cache = d.join("cache.json");
    let g = gate("echo c", &d, &["*.txt"]);
    assert!(!run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
    let again = run_gates(std::slice::from_ref(&g), Some(&cache));
    assert!(again[0].cached && summary(&again).contains("(cache)"));
    assert!(table(&again, 1).contains("| cache |"));
    std::fs::write(d.join("a.txt"), "2").unwrap();
    assert!(!run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
    let text = std::fs::read_to_string(&cache).unwrap();
    assert!(text.starts_with("{\n \"") && text.ends_with("\"\n}"));
    let red = gate("exit 1", &d, &["*.txt"]);
    run_gates(&[red], Some(&cache));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_cache_file_escapes_non_ascii_like_python() {
    let d = tmp("ascii");
    let sub = d.join("ação");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("a.txt"), "1").unwrap();
    let cache = d.join("cache.json");
    run_gates(&[gate("echo é", &sub, &["*.txt"])], Some(&cache));
    let text = std::fs::read_to_string(&cache).unwrap();
    assert!(text.contains("\\u00e7") && text.contains("\\u00e3") && text.contains("\\u00e9"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_modos_merge_profile_orders_and_dedupes() {
    let profile = serde_json::json!({"bloqueantes": ["b1", "own"], "consultivos": ["c1", "b1"]});
    let own = vec![RunGate::new("own", ".", 300)];
    let merged = merge_profile(&own, Some(&profile), "/r");
    let cmds: Vec<_> = merged.iter().map(|g| (g.cmd.as_str(), g.mode)).collect();
    assert_eq!(
        cmds,
        vec![
            ("own", Mode::Blocking),
            ("b1", Mode::Blocking),
            ("c1", Mode::Advisory)
        ]
    );
    assert_eq!(merged[1].cwd, "/r");
    assert_eq!(merge_profile(&own, None, "").len(), 1);
}

#[test]
fn sp_gates_modos_attempts_count_consecutive_failures() {
    let t = "## Testes\n- tentativa 1: `a` rc=1 VERMELHO\n- tentativa 2: `a` rc=0 verde\n- tentativa 3: `a` rc=2 x\n- tentativa 4: `a` rc=124 x\n";
    assert_eq!(attempts(t), 2);
    assert_eq!(attempts("nada"), 0);
}

#[test]
fn sp_gates_modos_register_inserts_before_next_section_and_keeps_crlf() {
    let d = tmp("reg");
    let sp = d.join("sp.md");
    let ok = Outcome {
        cmd: "c".into(),
        rc: 0,
        timeout: false,
        secs: 1.5,
        tail: String::new(),
        cached: false,
        mode: Mode::Blocking,
    };
    std::fs::write(
        &sp,
        "a\r\n## Testes\r\n- tentativa 1: `c` rc=1\r\n\r\n## Fim\r\n",
    )
    .unwrap();
    assert_eq!(
        register(&sp, std::slice::from_ref(&ok), None, "S").unwrap(),
        2
    );
    assert_eq!(
        std::fs::read_to_string(&sp).unwrap(),
        "a\r\n## Testes\r\n- tentativa 1: `c` rc=1\r\n- tentativa 2: `c` rc=0 verde (1.5 s) — S\r\n\r\n## Fim\r\n"
    );
    std::fs::write(&sp, "a\n").unwrap();
    register(&sp, &[], Some("w"), "S").unwrap();
    assert_eq!(
        std::fs::read_to_string(&sp).unwrap(),
        "a\n\n## Testes\n- aviso: w — S\n"
    );
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_modos_cli_resolves_slug_and_reports_errors() {
    let central = kf_test::env_guard::CentralRoot::new("gates-cli");
    let d = tmp("cli");
    let sp_dir = central.join("p/Doing");
    std::fs::create_dir_all(&sp_dir).unwrap();
    std::fs::write(
        sp_dir.join("my-slug.md"),
        "---\nstatus: Doing\nslug: my-slug\nproject: p\ngates:\n  - cmd: echo hi\n---\nx\n",
    )
    .unwrap();
    let cache = d.join("c.json");
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (out, _, rc) = run_in(
        &args(&["my-slug", "--full"]),
        std::slice::from_ref(&d),
        &cache,
    );
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("| 1 | `echo hi` | 0 | verde |"));
    let (_, err, rc) = run_in(&args(&["nope"]), std::slice::from_ref(&d), &cache);
    assert_eq!(rc, 2);
    assert_eq!(err, "nope: erro de leitura (FileNotFoundError)\n");
    let (_, err, rc) = run_in(&[], std::slice::from_ref(&d), &cache);
    assert!(rc == 2 && err.contains("falta o caminho do SP"));
    let (_, err, rc) = run_in(
        &args(&["--testes", d.to_str().unwrap()]),
        std::slice::from_ref(&d),
        &cache,
    );
    assert_eq!(rc, NO_COMMAND_RC);
    assert!(err.starts_with("sem test.cmd em "));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_resolves_worktree_for_slug_before_main_checkout() {
    let central = kf_test::env_guard::CentralRoot::new("gates-wt");
    let d = tmp("wt");
    let code = d.join("code");
    let repo = code.join("p");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            ok.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&ok.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@t"]);
    git(&["config", "user.name", "t"]);
    std::fs::write(repo.join("a.txt"), "1").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "init"]);
    let wt = code.join("code-wt").join("p-my-slug");
    std::fs::create_dir_all(wt.parent().unwrap()).unwrap();
    git(&[
        "worktree",
        "add",
        "-b",
        "agent/my-slug",
        wt.to_str().unwrap(),
        "HEAD",
    ]);

    let sp_dir = central.join("p/Doing");
    std::fs::create_dir_all(&sp_dir).unwrap();
    let where_wt = d.join("where-wt.txt");
    let where_main = d.join("where-main.txt");
    let sp_md = |slug: &str, cmd: &str| {
        format!("---\nstatus: Doing\nslug: {slug}\nproject: p\ngates:\n  - cmd: {cmd}\n---\nx\n")
    };
    std::fs::write(
        sp_dir.join("my-slug.md"),
        sp_md("my-slug", &format!("pwd > {}", where_wt.display())),
    )
    .unwrap();
    std::fs::write(
        sp_dir.join("other-slug.md"),
        sp_md("other-slug", &format!("pwd > {}", where_main.display())),
    )
    .unwrap();

    let prev_code = std::env::var_os("SB_CODE_ROOT");
    std::env::set_var("SB_CODE_ROOT", &code);
    let cache = d.join("c.json");
    let roots = [d.clone()];
    let run = |slug: &str| {
        let args = vec![slug.to_string(), "--full".to_string()];
        let (out, _, rc) = run_in(&args, &roots, &cache);
        assert_eq!(rc, 0, "{out}");
    };
    run("my-slug");
    run("other-slug");
    match prev_code {
        Some(v) => std::env::set_var("SB_CODE_ROOT", v),
        None => std::env::remove_var("SB_CODE_ROOT"),
    }
    let got_wt = std::fs::read_to_string(&where_wt).unwrap();
    assert_eq!(got_wt.trim(), wt.to_string_lossy().trim_end());
    let got_main = std::fs::read_to_string(&where_main).unwrap();
    assert_eq!(got_main.trim(), repo.to_string_lossy().trim_end());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_parse_json_lists_cmds_and_problems() {
    let d = tmp("parsejson");
    let f = d.join("sp.md");
    std::fs::write(
        &f,
        "---\ngates:\n  - cmd: echo a\n  - cmd: echo a\n  - cmd: git reset --hard\n---\n",
    )
    .unwrap();
    let (out, _, rc) = parse_json(&[f.display().to_string()]);
    assert_eq!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["cmds"].as_array().unwrap().len(), 3);
    assert_eq!(v["problems"].as_array().unwrap().len(), 2);
    assert_eq!(parse_json(&[]).2, 2);
    assert_eq!(parse_json(&["/nonexistent/x.md".to_string()]).2, 2);
}

#[test]
fn ec_008_hanging_test_phase_is_recorded_as_failed_timeout_attempt() {
    let d = tmp("ec008");
    std::fs::write(
        d.join("kaizen.config.json"),
        r#"{"test": {"cmd": "echo start; sleep 20"}}"#,
    )
    .unwrap();
    let sp = d.join("sp.md");
    std::fs::write(&sp, "# SP\n\n## Testes\n- tentativa 1: `a` rc=1 VERMELHO\n").unwrap();
    let start = Instant::now();
    let (rc, results) = tests_phase(&d, 1);
    assert!(start.elapsed().as_secs() < 10);
    assert_eq!(rc, 1);
    assert_eq!((results[0].rc, results[0].timeout), (124, true));
    let total = register(&sp, &results, None, "2026-12-10 12:00").unwrap();
    assert_eq!(total, 2);
    let text = std::fs::read_to_string(&sp).unwrap();
    assert!(text.contains("- tentativa 2: `echo start; sleep 20` rc=124 TIMEOUT"));
    assert_eq!(attempts(&text), 2);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn ec_053_failing_advisory_gate_warns_and_sp_gates_succeeds() {
    let d = tmp("ec053");
    let mut advisory = gate("echo lint-warning; exit 3", &d, &[]);
    advisory.mode = Mode::Advisory;
    let gates = vec![gate("true", &d, &[]), advisory, gate("true", &d, &[])];
    let results = run_gates(&gates, None);
    assert_eq!(results.len(), 3);
    assert_eq!(results[1].rc, 3);
    assert!(table(&results, 3).contains("consultivo aviso"));
    assert!(summary(&results).contains("[consultivo] rc=3"));
    assert!(succeeded(&results, &gates));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_do_not_inherit_redirect_env() {
    let _lock = kf_test::env_guard::lock();
    let d = tmp("redirect");
    let prev_root = std::env::var_os("KF_ROOT");
    let prev_redirect = std::env::var_os(kf_wt::redirect::REDIRECTED);
    std::env::set_var("KF_ROOT", &d);
    std::env::set_var(kf_wt::redirect::REDIRECTED, "1");
    let out = run_gates(
        &[gate("printf '%s' \"$KF_ROOT$KF_WT_REDIRECT\"", &d, &[])],
        None,
    );
    match prev_root {
        Some(v) => std::env::set_var("KF_ROOT", v),
        None => std::env::remove_var("KF_ROOT"),
    }
    match prev_redirect {
        Some(v) => std::env::set_var(kf_wt::redirect::REDIRECTED, v),
        None => std::env::remove_var(kf_wt::redirect::REDIRECTED),
    }
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].rc, 0);
    assert!(out[0].tail.trim().is_empty());
    let _ = std::fs::remove_dir_all(d);
}

fn git(d: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(d)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .status()
        .unwrap()
        .success();
    assert!(ok);
}

#[test]
fn sp_gates_tree_hash_is_default_without_inputs_and_follows_changes() {
    let d = tmp("tree");
    git(&d, &["init", "-q"]);
    std::fs::write(d.join("a.txt"), "1").unwrap();
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "x"]);
    let g = gate("echo t", &d, &[]);
    let h1 = input_hash(&g).unwrap();
    assert_eq!(h1, input_hash(&g).unwrap());
    std::fs::write(d.join("a.txt"), "2").unwrap();
    let h2 = input_hash(&g).unwrap();
    assert_ne!(h1, h2);
    std::fs::write(d.join("new.txt"), "n").unwrap();
    assert_ne!(h2, input_hash(&g).unwrap());
    let out = tmp("tree-cache");
    let cache = out.join("cache.json");
    assert!(!run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
    assert!(run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(out);
}

#[test]
fn sp_gates_cache_opt_out_and_impure_commands_never_cache() {
    let d = tmp("optout");
    git(&d, &["init", "-q"]);
    std::fs::write(d.join("a.txt"), "1").unwrap();
    let mut off = gate("echo t", &d, &[]);
    off.cache = false;
    assert!(input_hash(&off).is_none());
    assert!(input_hash(&gate("kf ci-watch 1", &d, &[])).is_none());
    assert!(input_hash(&gate("gh pr checks 1", &d, &[])).is_none());
    let parsed =
        parse_run_gates("---\ngates:\n  - cmd: echo a\n    cache: false\n  - cmd: echo b\n---\n");
    assert!(!parsed[0].cache && parsed[1].cache);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn forced_red_run_drops_the_earlier_green() {
    let d = kf_test::scratch("sp-gates-forced-red");
    let repo = d.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    for args in [
        "init -q",
        "config core.hooksPath /dev/null",
        "-c user.name=t -c user.email=t@t commit -qm i --allow-empty",
    ] {
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args.split(' '))
            .status()
            .unwrap()
            .success());
    }
    let flag = d.join("flag");
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new(
        &format!("test ! -e {}", flag.display()),
        repo.to_str().unwrap(),
        30,
    );
    let gates = std::slice::from_ref(&g);
    assert_eq!(run_gates(gates, Some(&cache))[0].rc, 0);
    std::fs::write(&flag, "").unwrap();
    assert!(run_gates(gates, Some(&cache))[0].cached);
    assert_eq!(kf_sp::sp_gates::rerun_gates(gates, Some(&cache))[0].rc, 1);
    let after = run_gates(gates, Some(&cache));
    assert!(!after[0].cached && after[0].rc == 1);
}

#[test]
fn untracked_files_anywhere_invalidate_a_gate_run_from_a_subdirectory() {
    let d = kf_test::scratch("sp-gates-subdir-untracked");
    let repo = d.join("repo");
    let sub = repo.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    for args in [
        "init -q",
        "config core.hooksPath /dev/null",
        "-c user.name=t -c user.email=t@t commit -qm i --allow-empty",
    ] {
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args.split(' '))
            .status()
            .unwrap()
            .success());
    }
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new("true", sub.to_str().unwrap(), 30);
    let cached = || run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached;
    std::fs::write(sub.join("in.txt"), "1").unwrap();
    assert!(!cached());
    assert!(cached());
    std::fs::write(sub.join("in.txt"), "2").unwrap();
    assert!(!cached());
    std::fs::write(repo.join("out.txt"), "1").unwrap();
    assert!(!cached());
}

#[test]
fn a_nested_untracked_repo_is_never_cached() {
    let d = kf_test::scratch("sp-gates-nested-repo");
    let repo = d.join("repo");
    let nested = repo.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    for dir in [&repo, &nested] {
        for args in [
            "init -q",
            "config core.hooksPath /dev/null",
            "-c user.name=t -c user.email=t@t commit -qm i --allow-empty",
        ] {
            assert!(std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args.split(' '))
                .status()
                .unwrap()
                .success());
        }
    }
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new("true", repo.to_str().unwrap(), 30);
    for _ in 0..2 {
        assert!(!run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
    }
}

fn git_in(dir: &std::path::Path, args: &str) {
    assert!(std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "protocol.file.allow=always",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args.split(' '))
        .status()
        .unwrap()
        .success());
}

fn new_repo(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    git_in(dir, "init -q");
    git_in(dir, "config core.hooksPath /dev/null");
    std::fs::write(dir.join("f"), "1").unwrap();
    git_in(dir, "add f");
    git_in(dir, "commit -qm i");
}

#[test]
fn submodule_changes_are_never_reused_whatever_the_git_config() {
    let d = kf_test::scratch("sp-gates-submodule");
    let (repo, lib) = (d.join("repo"), d.join("lib"));
    new_repo(&lib);
    new_repo(&repo);
    git_in(&repo, &format!("submodule add -q {} s", lib.display()));
    git_in(&repo, "commit -qm s");
    git_in(&repo, "config diff.submodule log");
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new("true", repo.to_str().unwrap(), 30);
    let cached = || run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached;
    assert!(!cached());
    assert!(cached());
    std::fs::write(repo.join("s/new"), "1").unwrap();
    assert!(!cached());
    assert!(!cached());
    std::fs::write(repo.join("s/f"), "2").unwrap();
    assert!(!cached());
    assert!(!cached());
}

#[test]
fn untracked_mode_and_link_target_are_part_of_the_hash() {
    use std::os::unix::fs::PermissionsExt;
    let d = kf_test::scratch("sp-gates-mode-link");
    let repo = d.join("repo");
    new_repo(&repo);
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new("true", repo.to_str().unwrap(), 30);
    let cached = || run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached;
    let script = repo.join("run.sh");
    std::fs::write(&script, "x").unwrap();
    std::os::unix::fs::symlink("/tmp", repo.join("link")).unwrap();
    assert!(!cached());
    assert!(cached());
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!cached());
    std::fs::remove_file(repo.join("link")).unwrap();
    std::os::unix::fs::symlink("/usr", repo.join("link")).unwrap();
    assert!(!cached());
}

#[test]
fn a_tree_edited_while_the_gate_runs_is_not_recorded() {
    let d = kf_test::scratch("sp-gates-midrun");
    let repo = d.join("repo");
    new_repo(&repo);
    let cache = d.join("cache.json");
    let g = kf_sp::sp_gates::RunGate::new("echo 2 >> f", repo.to_str().unwrap(), 30);
    run_gates(std::slice::from_ref(&g), Some(&cache));
    git_in(&repo, "checkout -q f");
    assert!(!run_gates(std::slice::from_ref(&g), Some(&cache))[0].cached);
}

#[test]
fn concurrent_processes_keep_every_cache_entry() {
    const WRITERS: usize = 8;
    const ROUNDS: usize = 20;
    if let Ok(dir) = std::env::var("KF_TEST_CACHE_WRITER") {
        let dir = PathBuf::from(dir);
        let id = std::env::var("KF_TEST_CACHE_WRITER_ID").unwrap();
        while !dir.join("go").exists() {
            std::thread::yield_now();
        }
        for n in 0..ROUNDS {
            let g = gate(&format!("echo {id}-{n}"), &dir, &["input.txt"]);
            remember(&dir.join("cache.json"), &g, input_hash(&g), true);
        }
        return;
    }
    let d = tmp("cache-race");
    std::fs::write(d.join("input.txt"), "x").unwrap();
    let children: Vec<_> = (0..WRITERS)
        .map(|id| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "concurrent_processes_keep_every_cache_entry"])
                .env("KF_TEST_CACHE_WRITER", &d)
                .env("KF_TEST_CACHE_WRITER_ID", id.to_string())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    std::fs::write(d.join("go"), "").unwrap();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let text = std::fs::read_to_string(d.join("cache.json")).unwrap();
    let cache: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
    assert_eq!(cache.len(), WRITERS * ROUNDS);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sp_gates_warns_when_no_repo_is_known_for_a_relative_cwd() {
    let d = tmp("no-repo");
    let sp = d.join("sp.md");
    let run_with = |extra: &str| {
        let text = format!(
            "---\nslug: s\nproject: no-such-project-xyz\ngates:\n  - cmd: true\n{extra}---\n# SP\n"
        );
        std::fs::write(&sp, text).unwrap();
        run(&[sp.to_string_lossy().into_owned(), "--full".into()])
    };
    let (_, err, rc) = run_with("");
    assert_eq!(rc, 0, "{err}");
    let here = std::env::current_dir().unwrap();
    assert!(err.contains(&here.display().to_string()), "{err}");
    assert!(err.contains("repo:"), "{err}");
    let (_, err, rc) = run_with(&format!("    cwd: {}\n", d.display()));
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("repo:"), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn gates_without_their_own_timeout_take_the_frontmatter_one() {
    let text = "---\ngates:\n  - cmd: a\n    timeout: 9\n  - cmd: b\ntimeout: 900\n---\n";
    let gates = kf_sp::sp_gates::parse_run_gates(text);
    assert_eq!((gates[0].timeout, gates[1].timeout), (9, 900));
}
