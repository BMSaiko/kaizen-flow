mod cli;
mod discovery;
mod file;
mod launch;
mod stats;
mod verify;

pub use cli::{run, CLAIM_TIMEOUT_SECS, HELP};
pub use file::{
    check, claim, cleanup, consume, default_dir, CLAIMED_SUFFIX, DEFAULT_SLUG, FORMAT_V2_LINE,
    MAX_AGE_DAYS,
};
pub(crate) use file::{mark_launched, meta, stamp, write, write_guarded, Guard};
pub(crate) use launch::clear_command;
pub use launch::{dry_run, launch, PI_ROLE};

use regex::Regex;

pub(crate) fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed regex is valid")
}

pub(crate) fn now_epoch() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::file::Stamp;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    pub(crate) const BODY: &str = "**Objetivo**: a\n**Próximo passo**: c\n";

    pub(crate) const BODY_V2: &str = "**SP**: kaizenflow-x\n**Fase**: da\n**Próximo comando**: cargo test\n**Jobs em fundo**: nenhum\n**Factos**:\n- a\n\n## Verify\n- file: /tmp/x\n";

    pub(crate) const SP_FIXTURE: &str = "---\nstatus: Doing\nslug: fixture-x\n---\n# SP\n\n## Progresso (sessão 2026-12-15)\n\n- Fase: da\n\n## Último passo\n\nfez A\n\n## Reflect\n\nReflect da: ok\n";

    pub(crate) fn dir(name: &str) -> PathBuf {
        let d = kf_test::scratch(&format!("kf-ho-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn st(file: &str) -> Stamp {
        Stamp {
            file: file.into(),
            iso: "2026-10-18T09:05:00".into(),
            human: "2026-10-18 09:05".into(),
        }
    }

    pub(crate) fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    pub(crate) fn set_age(p: &Path, days: u64) {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86400);
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    pub(crate) fn base_v2() -> String {
        BODY_V2.replace("## Verify\n- file: /tmp/x\n", "")
    }
}
