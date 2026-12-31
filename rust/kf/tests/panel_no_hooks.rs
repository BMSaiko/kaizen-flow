#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const T0: i64 = 1_781_514_000;
const LIMITE: i64 = 900;
const FILA: &str = "fila-20260615-090000";

fn iso(epoch: i64) -> String {
    let z = epoch.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let (ano, mes, dia) = (if m <= 2 { y + 1 } else { y }, m, d);
    let t = epoch.rem_euclid(86_400);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}",
        t / 3600,
        (t % 3600) / 60,
        t % 60
    )
}

fn escreve(p: &Path, txt: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, txt).unwrap();
}

struct Sim {
    root: tempfile::TempDir,
    fora_repo: tempfile::TempDir,
}

impl Sim {
    fn novo() -> Sim {
        let root = tempfile::tempdir().unwrap();
        escreve(
            &root.path().join(FILA).join("fila.json"),
            &format!("{{\"fila\": \"{FILA}\", \"criada\": \"2026-06-15T09:00:00\"}}"),
        );
        escreve(
            &root.path().join(FILA).join("demo.json"),
            "{\"slug\": \"demo\", \"estado\": \"pendente\", \"inicio\": null, \"pergunta\": null}",
        );
        Sim {
            root,
            fora_repo: tempfile::tempdir().unwrap(),
        }
    }

    fn comando(&self, agora: i64) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
        c.current_dir(self.fora_repo.path())
            .env("SP_FILA_ROOT", self.root.path())
            .env("KF_AGORA", iso(agora))
            .env("KF_PAINEL_LIMITE_S", LIMITE.to_string())
            .env_remove("KAIZEN_SLUG");
        c
    }

    fn correr(&self, agora: i64, args: &[&str]) -> Output {
        self.comando(agora).args(args).output().unwrap()
    }

    fn estado(&self) -> Value {
        let p = self.root.path().join(FILA).join("demo.json");
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    }
}

fn repo_com_commit(dir: &Path, quando: i64) {
    let git = |a: &[&str]| {
        std::process::Command::new("git")
            .args(a)
            .current_dir(dir)
            .output()
            .unwrap()
    };
    if !dir.join(".git").exists() {
        assert!(git(&["init", "-q"]).status.success());
    }
    fs::write(dir.join("f"), format!("{quando}")).unwrap();
    assert!(git(&["add", "f"]).status.success());
    let data = format!("{quando} +0000");
    let commit = std::process::Command::new("git")
        .args(["commit", "-q", "-m", "x"])
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .env("GIT_AUTHOR_DATE", &data)
        .env("GIT_COMMITTER_DATE", &data)
        .output()
        .unwrap();
    assert!(commit.status.success());
}

#[test]
fn painel_so_comandos_kf_e_vivo_parado_e_concluido() {
    let sim = Sim::novo();
    let root = sim.root.path().to_string_lossy().into_owned();

    let o = sim.correr(
        T0,
        &[
            "painel", "estado", "a-correr", "--slug", "demo", "--root", &root,
        ],
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let sp = sim.estado();
    assert_eq!(sp["estado"], Value::String("a-correr".into()));
    assert_eq!(sp["inicio"], Value::String(iso(T0)));
    assert_eq!(sp["pergunta"], Value::Null);

    let o = sim.correr(T0, &["painel", "vivo", "--slug", "demo", "--root", &root]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(sim.estado()["vivo"], Value::String(iso(T0)));

    let o = sim.correr(
        T0 + 100,
        &["painel", "parado", "--slug", "demo", "--root", &root],
    );
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stdout).contains("vivo"));

    let o = sim.correr(
        T0 + LIMITE + 1,
        &["painel", "parado", "--slug", "demo", "--root", &root],
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "parado");

    let o = sim.correr(
        T0 + LIMITE + 1,
        &[
            "painel", "estado", "done", "--slug", "demo", "--root", &root,
        ],
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let sp = sim.estado();
    assert_eq!(sp["estado"], Value::String("done".into()));
    assert_eq!(sp["fim"], Value::String(iso(T0 + LIMITE + 1)));
}

#[test]
fn heartbeat_fresco_vence_atividade_velha_e_git_recente_vence_limite() {
    let sim = Sim::novo();
    let root = sim.root.path().to_string_lossy().into_owned();
    sim.correr(
        T0,
        &[
            "painel", "estado", "a-correr", "--slug", "demo", "--root", &root,
        ],
    );

    let repo = tempfile::tempdir().unwrap();
    repo_com_commit(repo.path(), T0 - 5_000);
    let o = sim
        .comando(T0 + 2_000)
        .current_dir(repo.path())
        .args(["painel", "parado", "--slug", "demo", "--root", &root])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "parado");

    repo_com_commit(repo.path(), T0 + 1_500);
    let o = sim
        .comando(T0 + 2_000)
        .current_dir(repo.path())
        .args(["painel", "parado", "--slug", "demo", "--root", &root])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stdout).contains("vivo"));

    sim.correr(
        T0 + 1_000,
        &["painel", "vivo", "--slug", "demo", "--root", &root],
    );
    let o = sim
        .comando(T0 + 1_000 + LIMITE)
        .current_dir(sim.fora_repo.path())
        .args(["painel", "parado", "--slug", "demo", "--root", &root])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stdout).contains("vivo"));
}

#[test]
fn rc_de_uso_sem_fila_e_sem_slug() {
    let sim = Sim::novo();
    let root = sim.root.path().to_string_lossy().into_owned();

    let o = sim.correr(
        T0,
        &["painel", "estado", "xyz", "--slug", "demo", "--root", &root],
    );
    assert_eq!(o.status.code(), Some(2));

    let o = sim.correr(
        T0,
        &["painel", "parado", "--slug", "fantasma", "--root", &root],
    );
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("sem fila"));

    let o = sim.correr(
        T0,
        &["painel", "vivo", "--slug", "fantasma", "--root", &root],
    );
    assert_eq!(o.status.code(), Some(0));
    assert!(o.stderr.is_empty());
    assert!(!sim.root.path().join("fantasma.json").exists());

    let o = sim.correr(T0, &["painel", "parado"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("sem slug"));
}
