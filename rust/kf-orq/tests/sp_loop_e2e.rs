use kf_orq::sp_close::{close, Opts};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static SOURCE_ENV: Mutex<()> = Mutex::new(());

const PROOF: &str =
    "## Prova de done\n\nok\n\n## Reflect\n\nReflect A: ok\n\n## Docs\n\nREADME updated\n";

const PHASES: [&str; 11] = [
    "dr", "grill", "dp", "da", "gates", "auditar", "review", "docs", "pr", "report", "reflect",
];

fn scratch(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-sp-loop-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_sp(dir: &Path, folder: &str, slug: &str, gate: &str) -> PathBuf {
    let path = dir.join(format!("central/demo/{folder}/{slug}.md"));
    std::env::set_var("KF_SP_ROOT", dir.join("central"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        format!(
            "---\nstatus: {folder}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: demo\ngates:\n  - cmd: {gate}\n---\n# {slug}\n\n{PROOF}"
        ),
    )
    .unwrap();
    path
}

fn opts(dir: &Path, sem_fases: bool) -> Opts {
    Opts {
        auto_evidencia: false,
        project: Some("demo".to_string()),
        next: false,
        msg: None,
        budget: false,
        commit: false,
        tests: false,
        sem_fases: sem_fases.then(|| "teste".to_string()),
        sem_reflect: false,
        waiver: None,
        commit_dir: dir.to_path_buf(),
    }
}

fn journal_all_phases(dir: &Path, slug: &str) {
    for phase in PHASES {
        kf_sp::sp_journal::finish(dir, slug, phase, phase).unwrap();
    }
}

#[test]
fn happy_cycle_moves_doing_to_done_with_every_phase_journaled() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = scratch("happy");
    write_sp(&d, "Doing", "a", "true");
    journal_all_phases(&d, "a");
    let (rc, lines) = close(&d, "a", &opts(&d, false)).unwrap();
    assert_eq!(rc, 0, "{}", lines.join("\n"));
    assert!(d.join("central/demo/Done/a.md").exists());
    assert!(!d.join("central/demo/Doing/a.md").exists());
}

#[test]
fn three_red_gates_in_a_row_never_move_the_sp_and_always_say_why() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = scratch("red3");
    write_sp(&d, "Doing", "a", "false");
    journal_all_phases(&d, "a");
    for attempt in 1..=3 {
        let (rc, lines) = close(&d, "a", &opts(&d, false)).unwrap();
        assert_eq!(rc, 1, "attempt {attempt}");
        assert!(
            lines.join("\n").contains("gate vermelho"),
            "attempt {attempt}: {}",
            lines.join("\n")
        );
        assert!(d.join("central/demo/Doing/a.md").exists());
        assert!(!d.join("central/demo/Done/a.md").exists());
    }
}

#[test]
fn green_gate_after_red_ones_closes() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = scratch("recover");
    let path = write_sp(&d, "Doing", "a", "false");
    journal_all_phases(&d, "a");
    let (rc, _) = close(&d, "a", &opts(&d, false)).unwrap();
    assert_eq!(rc, 1);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("cmd: false", "cmd: true");
    std::fs::write(&path, text).unwrap();
    let (rc, lines) = close(&d, "a", &opts(&d, false)).unwrap();
    assert_eq!(rc, 0, "{}", lines.join("\n"));
    assert!(d.join("central/demo/Done/a.md").exists());
}

#[test]
fn missing_phase_is_reported_not_silent() {
    let _g = SOURCE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let d = scratch("missing");
    write_sp(&d, "Doing", "a", "true");
    for phase in PHASES.iter().filter(|p| **p != "review") {
        kf_sp::sp_journal::finish(&d, "a", phase, phase).unwrap();
    }
    let (rc, lines) = close(&d, "a", &opts(&d, false)).unwrap();
    assert_eq!(rc, 1);
    assert!(lines.join("\n").contains("faltam fases: verificar"));
}
