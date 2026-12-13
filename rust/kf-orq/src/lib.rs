//! Orquestração em Rust (SP kaizenflow-orquestracao): processos com timeout e portes de `pr_watch`, …
//! Contrato: `docs/contratos-orquestracao.md`.

pub mod ci_watch;
pub mod herdr;
pub mod herdr_cli;
pub mod herdr_spike;
pub mod hooks;
pub mod pane_backend;
pub mod pane_background;
pub mod pane_cli;
pub mod pr_fechar;
pub mod pr_watch;
pub mod proc;
pub mod release;
pub mod self_update;
pub mod sp_fechar;
pub mod sp_move;
pub mod sp_progresso;
pub mod tab_title;
pub mod term_ls;
