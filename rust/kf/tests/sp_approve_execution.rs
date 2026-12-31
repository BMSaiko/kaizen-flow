#![cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kf(args: &[&str], root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args(args)
        .arg("--root")
        .arg(root)
        .output()
        .unwrap()
}

fn sp(root: &Path, slug: &str, folder: &str, extra: &str, body: &str) -> PathBuf {
    let dir = root.join("demo/sp").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{slug}.md"));
    fs::write(
        &p,
        format!("---\nstatus: {folder}\nupdated: 2026-01-01T00:00:00Z\nslug: {slug}\nproject: demo\npriority: P2\n{extra}---\n{body}"),
    )
    .unwrap();
    p
}

fn tmp(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-{name}-{}", std::process::id()));
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn approve_writes_fields_and_is_idempotent() {
    let r = tmp("aprovar1");
    let p = sp(
        &r,
        "x",
        "TODO",
        "modo: manual\ndate: 2026-11-13\n",
        "# corpo\n",
    );
    let o = kf(&["sp-aprovar", "x", "--rondas", "2"], &r);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let t = fs::read_to_string(&p).unwrap();
    assert!(t.contains("grill: 2\n") && t.contains("aprovado: 20"));
    let before = fs::read(&p).unwrap();
    kf(&["sp-aprovar", "x", "--rondas", "2"], &r);
    assert_eq!(before, fs::read(&p).unwrap());
}

#[test]
fn zero_rounds_need_eight_sections_and_verify_flags_pending() {
    let r = tmp("aprovar2");
    sp(
        &r,
        "x",
        "TODO",
        "modo: manual\ndate: 2026-11-13\n",
        "# corpo\n",
    );
    assert_eq!(
        kf(&["sp-aprovar", "x", "--verificar"], &r).status.code(),
        Some(1)
    );
    let o = kf(&["sp-aprovar", "x", "--rondas", "0"], &r);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("grill-me obrigatório"));
    let full: String = (1..=8)
        .map(|n| format!("## {n}. S\ntexto {n}\n"))
        .collect::<Vec<_>>()
        .join("\n");
    sp(
        &r,
        "cheio",
        "TODO",
        "modo: manual\ndate: 2026-11-13\n",
        &full,
    );
    assert!(text(&kf(&["sp-aprovar", "cheio", "--rondas", "0"], &r)).contains("grill 0"));
    kf(&["sp-aprovar", "x", "--rondas", "1"], &r);
    assert_eq!(
        kf(&["sp-aprovar", "x", "--verificar"], &r).status.code(),
        Some(0)
    );
}

#[test]
fn program_flag_covers_children_and_fragment_ambiguity_is_refused() {
    let r = tmp("aprovar3");
    let m = sp(
        &r,
        "mae",
        "TODO",
        "modo: manual\ndate: 2026-11-13\nkind: program\n",
        "",
    );
    let f1 = sp(
        &r,
        "f1",
        "TODO",
        "modo: manual\ndate: 2026-11-13\nparent: mae\n",
        "",
    );
    let f2 = sp(
        &r,
        "f2",
        "Done",
        "modo: manual\ndate: 2026-11-13\nparent: mae\n",
        "",
    );
    kf(&["sp-aprovar", "mae", "--rondas", "3", "--programa"], &r);
    for p in [m, f1, f2] {
        assert!(fs::read_to_string(p).unwrap().contains("grill: 3\n"));
    }
    sp(
        &r,
        "alfa-terminal-2026-11-13",
        "TODO",
        "modo: manual\ndate: 2026-11-13\n",
        "",
    );
    sp(
        &r,
        "beta-terminal-2026-11-13",
        "TODO",
        "modo: manual\ndate: 2026-11-13\n",
        "",
    );
    let o = kf(&["sp-aprovar", "terminal", "--rondas", "1"], &r);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains("ambíguo") && text(&o).contains("beta-terminal"));
    assert!(
        text(&kf(&["sp-aprovar", "alfa-terminal", "--rondas", "1"], &r))
            .contains("alfa-terminal-2026-11-13: aprovado")
    );
}

const MAE: &str = "kind: program\nexecucao:\n";

#[test]
fn execution_reads_writes_and_keeps_crlf() {
    let r = tmp("execucao1");
    let p = sp(&r, "mae", "TODO", MAE, "# SP\n");
    assert_eq!(text(&kf(&["sp-execucao", "mae"], &r)).trim(), "sequencial");
    assert!(text(&kf(&["sp-execucao", "mae", "paralelo"], &r)).contains("execucao = paralelo"));
    let t = fs::read_to_string(&p).unwrap();
    assert!(t.contains("execucao: paralelo\n") && !t.contains("updated: 2026-01-01"));
    let before = fs::read(&p).unwrap();
    assert!(text(&kf(&["sp-execucao", "mae", "paralelo"], &r)).contains("já é paralelo"));
    assert_eq!(before, fs::read(&p).unwrap());
    let c = sp(&r, "crlf", "TODO", "kind: program\n", "# SP\n");
    fs::write(&c, fs::read_to_string(&c).unwrap().replace('\n', "\r\n")).unwrap();
    kf(&["sp-execucao", "crlf", "sequencial"], &r);
    let raw = fs::read_to_string(&c).unwrap();
    assert!(raw.contains("execucao: sequencial\r\n") && !raw.replace("\r\n", "").contains('\n'));
}

#[test]
fn execution_refuses_non_program_and_invalid_mode() {
    let r = tmp("execucao2");
    sp(&r, "filho", "TODO", "", "");
    sp(&r, "mae", "TODO", MAE, "");
    let filho = kf(&["sp-execucao", "filho", "paralelo"], &r);
    assert_eq!(filho.status.code(), Some(1));
    let msg = text(&filho);
    assert!(msg.contains("kind: program"), "{msg}");
    assert!(msg.contains("kf sp-move filho"), "{msg}");
    assert_eq!(
        kf(&["sp-execucao", "mae", "aos-saltos"], &r).status.code(),
        Some(1)
    );
    assert_eq!(
        kf(&["sp-execucao", "nada", "paralelo"], &r).status.code(),
        Some(1)
    );
}
