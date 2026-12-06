#![allow(dead_code)]
pub mod config;
pub mod encadeamento;
pub mod engine;
pub mod frontmatter;
pub mod gates;
pub mod hooks;
pub mod proc;
pub mod pyargs;
pub mod pytext;
pub mod schema;
pub mod sp_list;
pub mod sp_move;
pub mod sp_progresso;
pub mod sp_report;
pub mod sp_resumo;

pub type Aviso = String;

#[cfg(test)]
static CWD_GUARD: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();

#[cfg(test)]
pub(crate) fn cwd_lock() -> std::sync::MutexGuard<'static, ()> {
    CWD_GUARD
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod sp_move_tests;
