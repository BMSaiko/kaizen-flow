#![cfg(test)]
use kf_orq::sp_close::{
    avisos, budget_report, changed_paths, clear_state, close, falta_docs, faltas_texto, gates_repo,
    in_queue_at, merged_pr_url, next_step, out_of_sync, readiness, reflect_pendentes,
    register_waiver, split_owned, worktree_hint, Opts,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static SOURCE_ENV: Mutex<()> = Mutex::new(());

const PROOF: &str =
    "## Prova de done\n\nok\n\n## Reflect\n\nReflect A: ok\n\n## Docs\n\nREADME atualizado\n";

fn tmp(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-sp-fechar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_sp(
    dir: &Path,
    folder: &str,
    slug: &str,
    gate: &str,
    extra_head: &str,
    body: &str,
) -> PathBuf {
    let path = dir.join(format!("central/demo/{folder}/{slug}.md"));
    std::env::set_var("KF_SP_ROOT", dir.join("central"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let gates = if gate.is_empty() {
        String::new()
    } else {
        format!("gates:\n  - cmd: {gate}\n")
    };
    std::fs::write(
        &path,
        format!("---\nstatus: {folder}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: demo\n{gates}{extra_head}---\n# {slug}\n\n{body}"),
    )
    .unwrap();
    path
}

fn opts(dir: &Path, waiver: Option<&str>) -> Opts {
    Opts {
        auto_evidencia: false,
        project: Some("demo".to_string()),
        next: false,
        msg: None,
        budget: false,
        commit: false,
        tests: false,
        sem_fases: Some("teste".to_string()),
        sem_reflect: false,
        waiver: waiver.map(str::to_string),
        commit_dir: dir.to_path_buf(),
    }
}

#[test]
fn missing_phases_block_close() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("fases");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    for f in [
        "dr", "grill", "dp", "da", "gates", "auditar", "pr", "report", "reflect", "commit",
    ] {
        if f != "gates" {
            kf_sp::sp_journal::skip(&d, "a", f, f, "teste").unwrap();
        }
    }
    kf_sp::sp_journal::finish(&d, "a", "docs", "docs").unwrap();
    let mut o = opts(&d, None);
    o.sem_fases = None;
    let (rc, lines) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 1);
    assert!(joined(&lines).contains("faltam fases: fechar"));
    assert!(d.join("central/demo/Doing/a.md").exists());
}

#[test]
fn sem_fases_closes_despite_missing_phases() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("sem-fases");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    let text = std::fs::read_to_string(d.join("central/demo/Done/a.md")).unwrap();
    assert!(text.contains("## Dispensa de fases"));
    assert!(text.contains(": teste (faltavam: fazer, fechar)"));
}

fn joined(lines: &[String]) -> String {
    lines.join("\n")
}

#[test]
fn missing_proof_and_reflect_blocks() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("blocks");
    let p = make_sp(&d, "Doing", "a", "true", "", "## Docs\n\nok\n");
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1);
    assert!(joined(&lines).contains("sem prova/reflect"));
    assert!(p.exists());
}

#[test]
fn waiver_records_dispensation_and_closes() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("waiver");
    make_sp(&d, "Doing", "a", "true", "", "## Docs\n\nok\n");
    let (rc, lines) = close(&d, "a", &opts(&d, Some("teste"))).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    let done = d.join("central/demo/Done/a.md");
    assert!(done.exists());
    let text = std::fs::read_to_string(done).unwrap();
    assert!(text.contains("## Dispensa de prova/reflect"));
    assert!(text.contains(": teste"));
}

#[test]
fn complete_sp_closes_without_waiver() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("complete");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(d.join("central/demo/Done/a.md").exists());
    assert!(!d.join("central/demo/Doing/a.md").exists());
    assert!(!std::fs::read_to_string(d.join("central/demo/Done/a.md"))
        .unwrap()
        .contains("Dispensa de prova"));
}

#[test]
fn red_gate_does_not_move() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("red");
    make_sp(&d, "Doing", "a", "false", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1);
    assert!(joined(&lines).contains("gate vermelho"));
    assert!(d.join("central/demo/Doing/a.md").exists());
}

#[test]
fn sp_outside_doing_is_error() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("todo");
    make_sp(&d, "TODO", "a", "true", "", PROOF);
    let e = close(&d, "a", &opts(&d, None)).unwrap_err();
    assert!(e.contains("não em Doing"));
    assert!(e.contains("kf sp-move a doing"));
}

#[test]
fn done_sp_cleans_orphan_state() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("doneclean");
    make_sp(&d, "Done", "a", "true", "", PROOF);
    let base = d.join(".kaizen/estado");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.json"), "{}").unwrap();
    std::fs::write(base.join("a.journal.jsonl"), "").unwrap();
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(joined(&lines).contains("ESTADO: limpo"));
    assert!(!base.join("a.json").exists());
    assert!(!base.join("a.journal.jsonl").exists());
    assert!(d.join("central/demo/Done/a.md").exists());
}

#[test]
fn done_sp_without_orphan_state_is_noop() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("doneclean-noop");
    make_sp(&d, "Done", "a", "true", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(!joined(&lines).contains("ESTADO"));
}

#[test]
fn close_done_sp_from_worktree_cleans_orphan_in_main_checkout() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("doneclean-wt");
    kf_test::git(&d, &["init", "-q", "-b", "master"]);
    kf_test::git(&d, &["config", "user.email", "t@t"]);
    kf_test::git(&d, &["config", "user.name", "t"]);
    kf_test::git(&d, &["commit", "-q", "--allow-empty", "-m", "i"]);
    let wt = d.join("linked");
    kf_test::git(
        &d,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/x",
            wt.to_str().unwrap(),
        ],
    );
    let c = tmp("doneclean-wt-central");
    let sp_path = c.join("demo/Done/a.md");
    std::fs::create_dir_all(sp_path.parent().unwrap()).unwrap();
    std::env::set_var("KF_SP_ROOT", &c);
    std::fs::write(
        &sp_path,
        format!("---\nstatus: Done\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: a\nproject: demo\n---\n# a\n\n{PROOF}"),
    )
    .unwrap();
    let orphan = d.join(".kaizen/estado");
    std::fs::create_dir_all(&orphan).unwrap();
    std::fs::write(orphan.join("a.json"), "{}").unwrap();
    std::fs::write(orphan.join("a.journal.jsonl"), "").unwrap();
    let other = tmp("doneclean-wt-other");
    let mut o = opts(&other, None);
    o.commit_dir = other;
    let (rc, lines) = close(&wt, "a", &o).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(joined(&lines).contains("ESTADO: limpo"));
    assert!(!orphan.join("a.json").exists());
    assert!(!orphan.join("a.journal.jsonl").exists());
}

#[test]
fn close_done_sp_cleans_orphan_in_slug_worktree() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("doneclean-wt-slug");
    kf_test::git(&d, &["init", "-q", "-b", "master"]);
    kf_test::git(&d, &["config", "user.email", "t@t"]);
    kf_test::git(&d, &["config", "user.name", "t"]);
    kf_test::git(&d, &["commit", "-q", "--allow-empty", "-m", "i"]);
    make_sp(&d, "Done", "a", "true", "", PROOF);
    let wt = d.join("linked");
    kf_test::git(
        &d,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/a",
            wt.to_str().unwrap(),
        ],
    );
    kf_test::git(&d, &["config", "sbwt.a.slug", "a"]);
    let orphan = wt.join(".kaizen/estado");
    std::fs::create_dir_all(&orphan).unwrap();
    std::fs::write(orphan.join("a.json"), "{}").unwrap();
    std::fs::write(orphan.join("a.journal.jsonl"), "").unwrap();
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(joined(&lines).contains("ESTADO: limpo"));
    assert!(!orphan.join("a.json").exists());
    assert!(!orphan.join("a.journal.jsonl").exists());
}

#[test]
fn not_found_suggests_central_folder() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("nf");
    std::fs::create_dir_all(d.join("central/demo/Doing")).unwrap();
    std::env::set_var("KF_SP_ROOT", d.join("central"));
    let e = close(&d, "ghost", &opts(&d, None)).unwrap_err();
    assert!(e.contains("não encontrado"));
    assert!(e.contains("pasta central"));
}

#[test]
fn wrong_project_is_not_found() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("proj");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    let mut o = opts(&d, None);
    o.project = Some("other".to_string());
    assert!(close(&d, "a", &o).is_err());
}

#[test]
fn docs_rules() {
    let base = "## Prova de done\n\nok\n";
    assert_eq!(falta_docs(base).len(), 1);
    assert!(falta_docs(&format!("{base}\n## Docs\n\nfeito\n")).is_empty());
    assert!(falta_docs("## Prova de done\n\nDocs: README ok\n").is_empty());
    assert!(falta_docs("## Prova de done\n\nDocs: skip — sem mudança\n").is_empty());
    assert_eq!(falta_docs("## Prova de done\n\nDocs: skip\n").len(), 1);
}

#[test]
fn missing_docs_blocks_even_with_waiver() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("docs");
    make_sp(&d, "Doing", "a", "true", "", "");
    let (rc, lines) = close(&d, "a", &opts(&d, Some("teste"))).unwrap();
    assert_eq!(rc, 1);
    assert!(joined(&lines).contains("fase Docs"));
}

#[test]
fn warnings_proof_and_reflect() {
    assert_eq!(avisos("").len(), 2);
    assert!(avisos("## Prova de done\n\nx\n\n## Reflect\n\nReflect A: ok\n").is_empty());
    assert!(avisos("## Prova de done\n\nx\n\n## Reflect\n\n- Reflect B: ok\n").is_empty());
    assert_eq!(
        avisos("## Prova de done\n\nx\n\n## Reflect\n\nnote: Reflect A\n").len(),
        1
    );
}

#[test]
fn waiver_preserves_crlf() {
    let d = tmp("crlf");
    let f = d.join("x.md");
    std::fs::write(&f, "a\r\nb\r\n").unwrap();
    register_waiver(&f, "r").unwrap();
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains("## Dispensa de prova/reflect\r\n"));
}

#[test]
fn changed_paths_skips_staged_delete_commit_and_secrets() {
    let d = tmp("paths");
    kf_test::git(&d, &["init", "-q"]);
    kf_test::git(&d, &["config", "user.email", "t@t"]);
    kf_test::git(&d, &["config", "user.name", "t"]);
    std::fs::write(d.join("gone.txt"), "x").unwrap();
    kf_test::git(&d, &["add", "gone.txt"]);
    kf_test::git(&d, &["commit", "-qm", "i"]);
    kf_test::git(&d, &["rm", "-q", "gone.txt"]);
    std::fs::write(d.join("keep.txt"), "x").unwrap();
    std::fs::write(d.join("COMMIT_1.md"), "x").unwrap();
    std::fs::write(d.join(".env"), "x").unwrap();
    assert_eq!(changed_paths(&d), vec!["keep.txt".to_string()]);
}

#[test]
fn worktree_hint_only_in_linked_worktree() {
    let d = tmp("wt");
    kf_test::git(&d, &["init", "-q"]);
    kf_test::git(&d, &["config", "user.email", "t@t"]);
    kf_test::git(&d, &["config", "user.name", "t"]);
    kf_test::git(&d, &["commit", "-q", "--allow-empty", "-m", "i"]);
    assert!(worktree_hint(&d, "s", None).is_none());
    let w = d.join("linked");
    kf_test::git(
        &d,
        &["worktree", "add", "-q", "-b", "b", w.to_str().unwrap()],
    );
    let h = worktree_hint(&w, "s", None).unwrap();
    assert!(h.contains("kf sb-worktree merge s"));
    let url = "https://github.com/o/r/pull/1";
    let h = worktree_hint(&w, "s", Some(url)).unwrap();
    assert!(!h.contains("sb-worktree merge"), "{h}");
    assert!(h.contains(url), "{h}");
    assert!(h.contains("pull --ff-only"), "{h}");
    assert!(h.contains("kf sb-worktree clean s --repo"), "{h}");
}

#[test]
fn merged_pr_url_needs_a_merged_state() {
    let text = "## Report\n\nhttps://github.com/o/r/pull/1\n";
    let state = |s: &'static str| move |_: &str| Ok(format!("{{\"state\":\"{s}\"}}"));
    assert_eq!(
        merged_pr_url(text, state("MERGED")).as_deref(),
        Some("https://github.com/o/r/pull/1")
    );
    assert!(merged_pr_url(text, state("OPEN")).is_none());
    assert!(merged_pr_url(text, |_| Err("offline".into())).is_none());
    assert!(merged_pr_url("no url", state("MERGED")).is_none());
}

#[test]
fn budget_measures_the_commit_dir() {
    let d = tmp("budget");
    std::fs::write(d.join("AGENTS.md"), "x".repeat(20 * 1024)).unwrap();
    let home = d.to_string_lossy().into_owned();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let (text, rc) = budget_report(&d, env);
    assert_eq!(rc, 1, "{text}");
    assert!(text.contains("AGENTS.md | 20480"), "{text}");
}

#[test]
fn budget_root_env_wins_over_the_commit_dir() {
    let d = tmp("budgetenv");
    let big = d.join("big");
    std::fs::create_dir_all(&big).unwrap();
    std::fs::write(big.join("AGENTS.md"), "x".repeat(20 * 1024)).unwrap();
    let root = d.to_string_lossy().into_owned();
    let env = |k: &str| matches!(k, "HOME" | "KF_BUDGET_ROOT").then(|| root.clone());
    assert_eq!(budget_report(&big, env).1, 0);
}

#[test]
fn clear_state_removes_files_once() {
    let d = tmp("state");
    let base = d.join(".kaizen/estado");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("s.json"), "{}").unwrap();
    std::fs::write(base.join("s.journal.jsonl"), "").unwrap();
    let out = clear_state("s", &[d.as_path(), d.as_path()]);
    assert_eq!(out.len(), 1);
    assert!(out[0].contains("s.json") && out[0].contains("s.journal.jsonl"));
    assert!(clear_state("s", &[d.as_path()]).is_empty());
}

#[test]
fn clear_state_removes_orphan_lock() {
    let d = tmp("statelock");
    let base = d.join(".kaizen/estado");
    std::fs::create_dir_all(&base).unwrap();
    let hb_old = kf_disco::agora() - kf_disco::HEARTBEAT_SEM_PID_S - 60.0;
    std::fs::write(
        base.join("s.lock.json"),
        format!("{{\"pid\": null, \"painel\": \"wN:p1\", \"ts\": {hb_old}, \"hb\": {hb_old}}}"),
    )
    .unwrap();
    let out = clear_state("s", &[d.as_path()]);
    assert_eq!(out.len(), 1);
    assert!(out[0].contains("s.lock.json"));
    assert!(!base.join("s.lock.json").exists());
}

#[test]
fn clear_state_keeps_live_lock() {
    let d = tmp("statelockvivo");
    let base = d.join(".kaizen/estado");
    std::fs::create_dir_all(&base).unwrap();
    let hb = kf_disco::agora();
    std::fs::write(
        base.join("s.lock.json"),
        format!("{{\"pid\": null, \"painel\": \"wN:p1\", \"ts\": {hb}, \"hb\": {hb}}}"),
    )
    .unwrap();
    let out = clear_state("s", &[d.as_path()]);
    assert!(out.is_empty());
    assert!(base.join("s.lock.json").exists());
}

#[test]
fn close_clears_sp_state() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("closestate");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    let base = d.join(".kaizen/estado");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.json"), "{}").unwrap();
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0);
    assert!(joined(&lines).contains("ESTADO: limpo a.json"));
    assert!(!base.join("a.json").exists());
}

#[test]
fn queue_only_with_registered_session() {
    let d = tmp("queue");
    assert!(!in_queue_at("s", &d));
    let f = d.join(".claude/sp-fila/x");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("fila.json"), "{\"sessoes\":{\"s\":{}}}").unwrap();
    assert!(in_queue_at("s", &d));
    assert!(!in_queue_at("t", &d));
}

#[test]
fn next_step_sibling_and_last_child() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("next");
    make_sp(&d, "Doing", "a", "", "parent: m\n", "");
    make_sp(&d, "TODO", "b", "", "parent: m\ndepends_on: [a]\n", "");
    let n = next_step("a", "demo", false);
    assert!(n.starts_with("PRÓXIMO FILHO: b"), "{n}");
    std::fs::remove_file(d.join("central/demo/TODO/b.md")).unwrap();
    make_sp(&d, "Done", "b", "", "parent: m\n", "");
    let n = next_step("a", "demo", false);
    assert!(n.starts_with("ÚLTIMO FILHO: fechar a mãe m"), "{n}");
}

#[test]
fn next_step_follows_the_order_listed_in_the_mother() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("nextorder");
    let list = "kind: program\nchildren:\n  - slug: a\n  - slug: z\n  - slug: b\n";
    make_sp(&d, "Doing", "m", "", list, "");
    make_sp(&d, "Doing", "a", "", "parent: m\n", "");
    make_sp(&d, "TODO", "b", "", "parent: m\n", "");
    make_sp(&d, "TODO", "z", "", "parent: m\n", "");
    let n = next_step("a", "demo", false);
    assert!(n.starts_with("PRÓXIMO FILHO: z"), "{n}");
}

#[test]
fn next_step_without_parent_and_in_queue() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("nextq");
    make_sp(&d, "Doing", "a", "", "", "");
    assert!(next_step("a", "demo", false).is_empty());
    assert!(next_step("a", "demo", true).starts_with("FILA:"));
}

#[test]
fn sync_uses_kaizen_source_not_cwd_scripts() {
    let _guard = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("sync");
    let pkg = d.join("pkg");
    std::fs::create_dir_all(pkg.join("core/scripts")).unwrap();
    kf_test::git(&pkg, &["init", "-q"]);
    let vault = d.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    kf_test::git(&vault, &["init", "-q"]);
    assert!(!vault.join("scripts").exists());
    std::env::set_var("KAIZEN_SOURCE", &pkg);
    let msg = out_of_sync(&vault, true);
    std::env::remove_var("KAIZEN_SOURCE");
    assert!(!msg.contains("por ligar"), "{msg}");
}

#[test]
fn sync_blocks_on_dirty_clone() {
    let _guard = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("dirty");
    let pkg = d.join("pkg");
    std::fs::create_dir_all(pkg.join("core/scripts")).unwrap();
    kf_test::git(&pkg, &["init", "-q"]);
    std::fs::write(pkg.join("dirty.txt"), "x").unwrap();
    let vault = d.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    kf_test::git(&vault, &["init", "-q"]);
    std::env::set_var("KAIZEN_SOURCE", &pkg);
    let msg = out_of_sync(&vault, true);
    std::env::remove_var("KAIZEN_SOURCE");
    assert!(msg.contains("clone kaizen-flow sujo"), "{msg}");
}

fn kaizen_clone(d: &Path) -> PathBuf {
    let pkg = d.join("pkg");
    std::fs::create_dir_all(pkg.join("core/scripts")).unwrap();
    std::fs::write(pkg.join("core/scripts/tool.sh"), "echo ok\n").unwrap();
    kf_test::git(&pkg, &["init", "-q"]);
    kf_test::git(&pkg, &["add", "."]);
    kf_test::git(
        &pkg,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "init",
        ],
    );
    pkg
}

fn sync_from(pkg: &Path, commit_dir: &Path) -> String {
    std::env::set_var("KAIZEN_SOURCE", pkg);
    let msg = out_of_sync(commit_dir, true);
    std::env::remove_var("KAIZEN_SOURCE");
    msg
}

#[test]
fn sync_does_not_take_the_clone_or_its_worktree_for_a_vault() {
    let _guard = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("sync-self");
    let pkg = kaizen_clone(&d);
    let wt = d.join("wt");
    kf_test::git(
        &pkg,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "feat"],
    );
    assert_eq!(sync_from(&pkg, &pkg), "");
    assert_eq!(sync_from(&pkg, &pkg.join("core")), "");
    assert_eq!(sync_from(&pkg, &wt), "");
    assert_eq!(sync_from(&wt, &pkg), "");
    std::fs::write(pkg.join("dirty.txt"), "x").unwrap();
    let msg = sync_from(&pkg, &wt);
    assert!(msg.contains("clone kaizen-flow sujo"), "{msg}");
}

#[test]
fn sync_still_blocks_a_vault_with_pending_links() {
    let _guard = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("sync-pending");
    let pkg = kaizen_clone(&d);
    let vault = d.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    kf_test::git(&vault, &["init", "-q"]);
    let msg = sync_from(&pkg, &vault);
    assert!(msg.contains("por ligar"), "{msg}");
    assert!(msg.contains("tool.sh"), "{msg}");
}

fn code_root_env(value: &Path) {
    std::env::set_var("SB_CODE_ROOT", value);
}

#[test]
fn gates_repo_resolves_project_under_code_root() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let cr = tmp("cr-project");
    std::fs::create_dir_all(cr.join("demo")).unwrap();
    code_root_env(&cr);
    assert_eq!(gates_repo("demo", ""), Some(cr.join("demo")));
    assert_eq!(gates_repo("ghost", ""), None);
}

#[test]
fn gates_repo_prefers_declared_repo_and_maps_kaizenflow() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let cr = tmp("cr-declared");
    std::fs::create_dir_all(cr.join("kaizen-flow")).unwrap();
    std::fs::create_dir_all(cr.join("other")).unwrap();
    code_root_env(&cr);
    assert_eq!(gates_repo("kaizen-flow", ""), Some(cr.join("kaizen-flow")));
    assert_eq!(gates_repo("kaizen-flow", "other"), Some(cr.join("other")));
    assert_eq!(
        gates_repo("kaizen-flow", "kaizen-flow"),
        Some(cr.join("kaizen-flow"))
    );
}

#[test]
fn gate_manifest_only_in_project_repo_closes() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let cr = tmp("cr-close");
    std::fs::create_dir_all(cr.join("demo")).unwrap();
    std::fs::write(cr.join("demo/marker.txt"), "x").unwrap();
    code_root_env(&cr);
    let d = tmp("sb-close");
    make_sp(&d, "Doing", "a", "test -f marker.txt", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(d.join("central/demo/Done/a.md").exists());
}

#[test]
fn gate_still_fails_when_manifest_is_missing_everywhere() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let cr = tmp("cr-missing");
    std::fs::create_dir_all(cr.join("demo")).unwrap();
    code_root_env(&cr);
    let d = tmp("sb-missing");
    make_sp(&d, "Doing", "a", "test -f marker.txt", "", PROOF);
    let (rc, _) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1);
    assert!(d.join("central/demo/Doing/a.md").exists());
}

#[test]
fn vault_only_sp_is_invisible_and_suggests_central_folder() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("wt-main");
    kf_test::git(&d, &["init", "-q", "-b", "master"]);
    kf_test::git(&d, &["config", "user.email", "t@t"]);
    kf_test::git(&d, &["config", "user.name", "t"]);
    std::fs::write(d.join("README.md"), "x").unwrap();
    kf_test::git(&d, &["add", "."]);
    kf_test::git(&d, &["commit", "-q", "-m", "init"]);
    let wt = tmp("wt-linked").join("linked");
    kf_test::git(
        &d,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/x",
            wt.to_str().unwrap(),
        ],
    );
    make_sp(&wt, "Doing", "only-here", "true", "", PROOF);
    let empty = tmp("wt-main-empty");
    std::fs::create_dir_all(empty.join("central")).unwrap();
    std::env::set_var("KF_SP_ROOT", empty.join("central"));
    let e = close(&d, "only-here", &opts(&d, None)).unwrap_err();
    assert!(e.contains("não encontrado na pasta central"));
    assert!(e.contains("pasta central"));
}

#[test]
fn migrated_stub_uses_central_gates() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("stub-vault");
    let c = tmp("stub-central");
    let code = tmp("stub-code");
    std::fs::create_dir_all(code.join("demo/.git")).unwrap();
    make_sp(&d, "Doing", "a", "false", "repo: demo\n", PROOF);
    let real = c.join("demo/Doing/a.md");
    std::fs::create_dir_all(real.parent().unwrap()).unwrap();
    std::fs::write(
        &real,
        format!("---\nstatus: Doing\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: a\nproject: demo\ngates:\n  - cmd: true\n---\n# a\n\n{PROOF}"),
    )
    .unwrap();
    std::env::set_var("KF_SP_ROOT", &c);
    std::env::set_var("SB_CODE_ROOT", &code);
    let res = close(&d, "a", &opts(&d, None));
    std::env::remove_var("KF_SP_ROOT");
    std::env::remove_var("SB_CODE_ROOT");
    let (rc, lines) = res.unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(!joined(&lines).contains("gate vermelho"));
}

#[test]
fn close_ok_sem_fase_commit_registada() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("sem-commit");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    for f in [
        "dr", "grill", "dp", "da", "gates", "auditar", "docs", "pr", "report", "reflect",
    ] {
        kf_sp::sp_journal::begin(&d, "a", f, f, true).unwrap();
        kf_sp::sp_journal::finish(&d, "a", f, f).unwrap();
    }
    let mut o = opts(&d, None);
    o.sem_fases = None;
    let (rc, lines) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(d.join("central/demo/Done/a.md").exists());
}

#[test]
fn faltas_texto_lists_all_gaps_and_waiver_skips_proof() {
    let all = faltas_texto("---\ntitle: x\n---\n", false);
    assert!(all.iter().any(|l| l.contains("Docs")), "{all:?}");
    assert!(all.iter().any(|l| l.contains("Prova de done")), "{all:?}");
    assert!(all.iter().any(|l| l.contains("Reflect")), "{all:?}");
    let waived = faltas_texto("---\ntitle: x\n---\n", true);
    assert!(waived.iter().all(|l| !l.contains("Reflect")), "{waived:?}");
    assert!(faltas_texto(PROOF, false).is_empty());
}

#[test]
fn sp_without_gates_derives_repo_gates_and_runs_them() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("derived");
    let repo = d.join("repo");
    std::fs::create_dir_all(repo.join("rust")).unwrap();
    std::fs::write(repo.join("rust/Cargo.toml"), "not a manifest").unwrap();
    make_sp(
        &d,
        "Doing",
        "a",
        "",
        &format!("repo: {}\n", repo.display()),
        PROOF,
    );
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    let text = joined(&lines);
    assert_eq!(rc, 1);
    assert!(text.contains("gate vermelho"), "{text}");
    assert!(!text.contains("nenhum declarado"), "{text}");
    assert!(d.join("central/demo/Doing/a.md").exists());
}

#[test]
fn sp_without_gates_and_without_detectable_repo_gates_keeps_none_declared() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("derived-none");
    let repo = d.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    make_sp(
        &d,
        "Doing",
        "a",
        "",
        &format!("repo: {}\n", repo.display()),
        PROOF,
    );
    let (_, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert!(joined(&lines).contains("nenhum declarado"));
}

const PENDING: &str = "## Prova de done\n\nok\n\n## Reflect\n\nReflect da: patch por aplicar na skill\nReflect final: sem patch\n\n## Docs\n\nREADME atualizado\n";

#[test]
fn reflect_pendentes_lists_only_unresolved_lines() {
    let text = "## Reflect\n\nReflect da: patch por aplicar\nReflect dp: pendente de decisão, ver SKILL.md\nReflect final: sem patch\nReflect dr: backlog `x-2026-01-01`\n- Reflect da: gap por resolver\n\n## Docs\n";
    let p = reflect_pendentes(text);
    assert_eq!(p.len(), 2, "{p:?}");
    assert!(p[0].contains("patch por aplicar"));
    assert!(p[1].contains("gap por resolver"));
    assert!(reflect_pendentes("## Reflect\n\nReflect A: ok\n").is_empty());
    assert!(reflect_pendentes("sem secção\n").is_empty());
}

#[test]
fn unresolved_reflect_blocks_close_and_lists_lines() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("reflect-pend");
    make_sp(&d, "Doing", "a", "true", "", PENDING);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1);
    let all = lines.join("\n");
    assert!(all.contains("patch por aplicar"), "{all}");
    assert!(all.contains("--sem-reflect"), "{all}");
    assert!(all.contains("continua em Doing"), "{all}");
}

#[test]
fn sem_reflect_flag_closes_and_records_exception() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("reflect-skip");
    make_sp(&d, "Doing", "a", "true", "", PENDING);
    let mut o = opts(&d, None);
    o.sem_reflect = true;
    let (rc, _) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 0);
    let moved = std::fs::read_to_string(d.join("central/demo/Done/a.md")).unwrap();
    assert!(moved.contains("Dispensa de reflect"), "{moved}");
}

#[test]
fn resolved_reflect_closes_as_before() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("reflect-ok");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    let (rc, _) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0);
}

const MERGED: &str = r#"{"state":"MERGED","mergedAt":"2026-12-21T01:00:00Z"}"#;
const OPEN: &str = r#"{"state":"OPEN","mergedAt":null}"#;
const REPORT: &str = "## Report\n\nPR https://github.com/o/r/pull/7\n";

fn auto_text(modo: &str) -> String {
    format!("---\nslug: s\nproject: demo\ndate: 2026-12-21\nmodo: {modo}\n---\n# s\n\n{REPORT}")
}

#[test]
fn auto_evidence_accepts_merged_green_pr_and_records_phases() {
    let dir = tmp("auto-evidence-ok");
    let missing = vec!["dr".to_string(), "gates".to_string()];
    let lines = kf_orq::sp_close::auto_evidence(
        &dir,
        "s",
        &auto_text("auto"),
        &missing,
        |_| Ok(MERGED.to_string()),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(lines.len(), 2);
    let journal = std::fs::read_to_string(kf_sp::sp_journal::paths(&dir, "s").1).unwrap();
    assert!(
        journal.contains("auto-evidencia: cmd=gh pr checks rc=0 ref=https://github.com/o/r/pull/7")
    );
    assert_eq!(journal.lines().count(), 2);
}

#[test]
fn auto_evidence_treats_a_missing_mode_as_auto() {
    let dir = tmp("auto-evidence-no-mode");
    let text = auto_text("auto").replace("modo: auto\n", "");
    let lines = kf_orq::sp_close::auto_evidence(
        &dir,
        "s",
        &text,
        &["dr".to_string()],
        |_| Ok(MERGED.to_string()),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(lines.len(), 1);
}

#[test]
fn auto_evidence_refuses_without_proof() {
    let dir = tmp("auto-evidence-no");
    let missing = vec!["dr".to_string()];
    let run = |text: &str, view: &'static str, ci: bool| {
        kf_orq::sp_close::auto_evidence(
            &dir,
            "s",
            text,
            &missing,
            move |_| Ok(view.to_string()),
            move |_| {
                if ci {
                    Ok(())
                } else {
                    Err("ci red".to_string())
                }
            },
        )
    };
    assert!(run(&auto_text("manual"), MERGED, true).is_err());
    assert!(run(&auto_text("auto"), OPEN, true).is_err());
    assert!(run(&auto_text("auto"), MERGED, false).is_err());
    assert!(run("---\nslug: s\nmodo: auto\n---\nno pr\n", MERGED, true).is_err());
    assert!(!kf_sp::sp_journal::paths(&dir, "s").1.exists());
}

#[test]
fn split_owned_separates_unrelated_changes() {
    let all = || -> Vec<String> {
        [
            "docs/a.md",
            "docs/a.md.bak",
            "notes/my-sp.md",
            "x/theme.css",
        ]
        .map(String::from)
        .to_vec()
    };
    let (own, foreign) = split_owned(all(), "my-sp", "Editei `docs/a.md`.", false);
    assert_eq!(own, ["docs/a.md", "notes/my-sp.md"]);
    assert_eq!(foreign, ["docs/a.md.bak", "x/theme.css"]);
    let (own, _) = split_owned(all(), "my-sp", "Editei docs/a.md.", false);
    assert_eq!(own, ["docs/a.md", "notes/my-sp.md"]);
    let (own, foreign) = split_owned(all(), "my-sp", "", true);
    assert_eq!((own.len(), foreign.len()), (4, 0));
}

fn commit_file(dir: &Path) -> Option<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("COMMIT_"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
}

#[test]
fn close_stages_only_files_of_the_sp() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("KAIZEN_SOURCE", tmp("stage-source"));
    for (name, cited) in [("stage-own", true), ("stage-none", false)] {
        let d = tmp(name);
        let repo = d.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        kf_test::git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("mine.md"), "x").unwrap();
        std::fs::write(repo.join("theme.css"), "x").unwrap();
        let body = if cited {
            format!("Ficheiro `mine.md`.\n\n{PROOF}")
        } else {
            PROOF.to_string()
        };
        make_sp(&d, "Doing", "stage-sp", "true", "", &body);
        let mut o = opts(&repo, None);
        o.commit = true;
        std::env::set_var("KAIZEN_SOURCE", d.join("no-clone"));
        let res = close(&d, "stage-sp", &o);
        std::env::remove_var("KAIZEN_SOURCE");
        let (rc, lines) = res.unwrap();
        assert_eq!(rc, 0, "{}", joined(&lines));
        let file = commit_file(&repo);
        if cited {
            let text = file.unwrap();
            assert!(text.contains("git add mine.md"), "{text}");
            assert!(!text.contains("git add theme.css"), "{text}");
            assert!(text.contains("- theme.css"), "{text}");
        } else {
            assert!(file.is_none());
            assert!(joined(&lines).contains("nada do SP para stage"));
        }
    }
    std::env::remove_var("KAIZEN_SOURCE");
}

#[test]
fn an_sp_without_a_review_closes_with_work_gates_and_pr_journaled() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("small-tier");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    for f in ["da", "gates", "pr"] {
        kf_sp::sp_journal::finish(&d, "a", f, f).unwrap();
    }
    let mut o = opts(&d, None);
    o.sem_fases = None;
    let (rc, lines) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    let text = std::fs::read_to_string(d.join("central/demo/Done/a.md")).unwrap();
    assert!(!text.contains("## Dispensa de fases"));
}

#[test]
fn phase_waiver_needs_a_reason() {
    for args in [&["a", "--sem-fases"][..], &["a", "--sem-fases", " "][..]] {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        assert_eq!(kf_orq::sp_close::run(&args).2, 2, "{args:?}");
    }
}

#[test]
fn a_failed_close_leaves_no_phase_waiver() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("failed-waiver");
    let p = make_sp(&d, "Doing", "a", "false", "", PROOF);
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_ne!(rc, 0, "{}", joined(&lines));
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(!text.contains("## Dispensa de fases"), "{text}");
}

#[test]
fn an_open_closing_step_still_closes_the_sp() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("open-closing");
    make_sp(&d, "Doing", "a", "true", "", PROOF);
    for f in ["entender", "plano", "fazer"] {
        kf_sp::sp_journal::finish(&d, "a", f, f).unwrap();
    }
    for step in ["gates", "auditar"] {
        kf_sp::sp_journal::finish(&d, "a", "verificar", step).unwrap();
    }
    kf_sp::sp_journal::finish(&d, "a", "ship", "pr").unwrap();
    kf_sp::sp_journal::begin(&d, "a", "ship", "fechar", true).unwrap();
    let mut o = opts(&d, None);
    o.sem_fases = None;
    let (rc, lines) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
}

fn gate_repo(name: &str, gate: &str) -> (PathBuf, PathBuf) {
    let d = tmp(name);
    let repo = d.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    kf_test::git(&repo, &["init", "-q"]);
    kf_test::git(&repo, &["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(repo.join("a.txt"), "a").unwrap();
    kf_test::git(&repo, &["add", "."]);
    kf_test::git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "i",
        ],
    );
    std::env::set_var("XDG_CACHE_HOME", d.join("cache"));
    let head = format!("repo: {}\n", repo.display());
    make_sp(&d, "Doing", "a", gate, &head, PROOF);
    (d, repo)
}

fn close_again(d: &Path) -> (i32, String) {
    let done = d.join("central/demo/Done/a.md");
    std::fs::rename(&done, d.join("central/demo/Doing/a.md")).unwrap();
    let (rc, lines) = close(d, "a", &opts(d, None)).unwrap();
    (rc, joined(&lines))
}

#[test]
fn green_gate_is_reused_only_while_the_tree_is_identical() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let runs = tmp("reuse-count").join("runs");
    let (d, repo) = gate_repo("reuse", &format!("echo x >> {}", runs.display()));
    let count = || std::fs::read_to_string(&runs).unwrap().lines().count();
    let (rc, lines) = close(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    let (rc, out) = close_again(&d);
    assert_eq!((rc, count()), (0, 1), "{out}");
    assert!(out.contains("(cache)"), "{out}");
    std::fs::write(repo.join("new.txt"), "n").unwrap();
    close_again(&d);
    assert_eq!(count(), 2);
    std::fs::write(repo.join("a.txt"), "b").unwrap();
    close_again(&d);
    assert_eq!(count(), 3);
    kf_test::git(&repo, &["add", "."]);
    kf_test::git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "c",
        ],
    );
    close_again(&d);
    assert_eq!(count(), 4);
}

#[test]
fn check_lists_every_blocker_and_writes_nothing() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("check-blocked");
    let p = make_sp(&d, "Doing", "a", "false", "", "## Report\n");
    let before = std::fs::read_to_string(&p).unwrap();
    let mut o = opts(&d, None);
    o.sem_fases = None;
    let (rc, lines) = readiness(&d, "a", &o).unwrap();
    let out = joined(&lines);
    assert_eq!(rc, 1, "{out}");
    for wanted in [
        "faltam fases",
        "fase Docs",
        "Prova de done",
        "Reflect",
        "gate vermelho",
    ] {
        assert!(out.contains(wanted), "missing {wanted}: {out}");
    }
    assert!(lines.last().unwrap().starts_with("BLOCKED: "), "{out}");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
}

#[test]
fn check_reports_ready_and_leaves_sp_in_doing() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("check-ready");
    let p = make_sp(&d, "Doing", "a", "true", "", PROOF);
    let before = std::fs::read_to_string(&p).unwrap();
    let (rc, lines) = readiness(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert_eq!(lines.last().unwrap(), "READY");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
    assert!(!d.join("central/demo/proofs").exists());
}

#[test]
fn check_validates_the_proof_package_without_writing_it() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("check-package");
    make_sp(
        &d,
        "Doing",
        "a",
        "true",
        "date: 2099-01-01\nui: sim\n",
        PROOF,
    );
    let (rc, lines) = readiness(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1, "{}", joined(&lines));
    assert!(joined(&lines).contains("PACOTE: SP com ui: sim"));
    assert!(!d.join("central/demo/proofs").exists());
}

const TABLE: &str =
    "# verify\n\n| Action | Expected | Result |\n|---|---|---|\n| run it | works | OK |\n\nDogfood: usable.\n";

fn behaviour_repo(name: &str, changed: &str, head: &str, gate: &str) -> PathBuf {
    let d = tmp(name);
    kf_test::git(&d, &["init", "-q", "-b", "main"]);
    std::fs::write(
        d.join(".gitignore"),
        "central/\nknowledge/\n.kaizen/\n.gitignore\n",
    )
    .unwrap();
    std::fs::write(d.join(changed), "x\n").unwrap();
    make_sp(
        &d,
        "Doing",
        "a",
        gate,
        &format!("date: 2026-12-28\n{head}"),
        &format!("{PROOF}\n## Decisões\n\n- one\n\n## Cortes\n\n- nenhum: teste\n"),
    );
    d
}

fn record_table(d: &Path, text: &str) {
    let src = d.join("central/table.md");
    std::fs::write(&src, text).unwrap();
    let args: Vec<String> = ["a-verify", "--arquivo", &src.to_string_lossy(), "--forcar"]
        .iter()
        .map(|a| a.to_string())
        .collect();
    let (out, err, rc) = kf_sp::sp_proof::run(&args);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("central/demo/proofs/a-verify.md"), "{out}");
}

fn close_of(d: &Path) -> (i32, String) {
    let (rc, lines) = close(d, "a", &opts(d, None)).unwrap();
    (rc, joined(&lines))
}

#[test]
fn behaviour_change_without_verify_table_is_blocked() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = behaviour_repo("no-table", "a.rs", "sem_e2e: library only\n", "true");
    let (rc, out) = close_of(&d);
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("kf sp-prova a-verify --arquivo"), "{out}");
    record_table(&d, "no table here, dogfood\n");
    assert_eq!(close_of(&d).0, 1);
    let (rc, lines) = readiness(&d, "a", &opts(&d, None)).unwrap();
    assert_eq!(rc, 1);
    assert!(joined(&lines).contains("a-verify"));
}

#[test]
fn behaviour_change_with_verify_table_and_reason_closes() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = behaviour_repo("table", "a.rs", "sem_e2e: library only\n", "true");
    record_table(&d, TABLE);
    let (rc, out) = close_of(&d);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn behaviour_change_without_e2e_gate_or_reason_is_blocked() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = behaviour_repo("no-e2e", "a.rs", "sem_e2e:\n", "true");
    record_table(&d, TABLE);
    let (rc, out) = close_of(&d);
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("sem_e2e"), "{out}");
}

#[test]
fn e2e_gate_satisfies_the_rule() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    for (name, gate) in [
        ("e2e-flag", "true\n    e2e: true"),
        ("e2e-name", "true e2e"),
    ] {
        let d = behaviour_repo(name, "a.rs", "", gate);
        record_table(&d, TABLE);
        let (rc, out) = close_of(&d);
        assert_eq!(rc, 0, "{out}");
    }
}

#[test]
fn docs_only_closes_and_skill_text_does_not_count_as_docs() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = behaviour_repo("docs-only", "README.md", "", "true");
    let (rc, out) = close_of(&d);
    assert_eq!(rc, 0, "{out}");
    let d = behaviour_repo("skill-text", "README.md", "", "true");
    std::fs::create_dir_all(d.join("skills/x")).unwrap();
    std::fs::write(d.join("skills/x/SKILL.md"), "x\n").unwrap();
    assert_eq!(close_of(&d).0, 1);
}

#[test]
fn close_with_next_and_commit_reports_nothing_to_stage_outside_git() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = tmp("next-commit");
    std::env::set_var("GIT_CEILING_DIRECTORIES", d.parent().unwrap());
    let path = make_sp(&d, "Doing", "a", "true", "", PROOF);
    let mut o = opts(&d, Some("teste"));
    o.next = true;
    o.commit = true;
    let (rc, lines) = close(&d, "a", &o).unwrap();
    assert_eq!(rc, 0, "{}", joined(&lines));
    assert!(!path.exists());
    assert!(
        joined(&lines).contains("COMMIT: nada para stage (sem alterações ou fora de repo git)"),
        "{}",
        joined(&lines)
    );
}
