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
mod sp_move_tests;
#[cfg(test)]
mod sp_report_tests;
