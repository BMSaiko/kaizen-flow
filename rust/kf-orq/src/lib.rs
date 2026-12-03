//! Orquestração em Rust (SP kaizenflow-orquestracao): processos com timeout e portes de `pr_watch`, …
//! Contrato: `docs/contratos-orquestracao.md`.

pub mod proc;
pub mod pr_watch;
pub mod pr_fechar;
pub mod hooks;
pub mod herdr;
pub mod release;
pub mod sp_move;
pub mod pane_backend;
pub mod pane_background;
pub mod term_ls;
