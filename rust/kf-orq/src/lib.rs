//! Orquestração em Rust (SP kaizenflow-orquestracao): processos com timeout e portes de `pr_watch`, …
//! Contrato: `docs/contratos-orquestracao.md`.

pub mod ci_proof;
pub mod ci_watch;
pub mod close_proof;
pub mod handoff_policy;
pub mod herdr;
pub mod herdr_cli;
pub mod hooks;
pub mod log_summary;
pub mod merge_policy;
pub mod next;
pub mod pane_backend;
pub mod pane_background;
pub mod pane_cli;
pub mod pr_close;
pub mod pr_watch;
pub mod proc;
pub mod release;
pub mod release_gate;
pub mod self_update;
pub mod ship_proof;
pub mod sp_close;
pub mod sp_move;
pub mod sp_progress;
pub mod sp_reflect;
pub mod tab_title;
