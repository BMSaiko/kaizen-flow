//! `kf-sp`: leitura e validação de Super Prompts (frontmatter, gates, esquema).
//!
//! Base de `kf sp-validate` e `kf sp-validate-hook` (porte de `core/scripts/sp-validate*.py`) e das
//! próximas migrações (sp-list). API pública:
//! - [`frontmatter::parse`] devolve o [`frontmatter::Frontmatter`] de um SP;
//! - [`gates::parse_gates`] / [`gates::problems`] / [`gates::forbidden`] tratam o bloco `gates:`;
//! - [`schema::validate`] e [`schema::warnings`] aplicam o esquema a um [`schema::Sp`];
//! - [`cli`] corre os dois comandos com o mesmo argv, stdout, stderr e rc dos scripts Python.
//!
//! Semântica de texto do Python (`strip`, `splitlines`, newlines universais) fica em [`pytext`].

pub mod chaining;
pub mod cli;
pub mod dossier;
pub mod dr_check;
pub mod error_log_cmd;
pub mod frontmatter;
pub mod gates;
pub mod journal_signals;
pub mod kf_errlog;
pub mod kf_errors;
pub mod next_step;
pub mod pane_names;
pub mod panel_state;
pub mod phase_proof;
pub mod phases;
pub mod plan_cuts;
pub mod plan_validate;
pub mod pyargs;
pub mod pydump;
pub mod pytext;
pub mod schema;
pub mod sp_approval;
pub mod sp_approve;
pub mod sp_archive;
pub mod sp_cache;
pub mod sp_cost;
pub mod sp_coverage_diff;
pub mod sp_execution;
pub mod sp_find;
pub mod sp_gates;
pub mod sp_janela;
pub mod sp_journal;
pub mod sp_journal_agent;
pub mod sp_list;
pub mod sp_locations;
pub mod sp_metrics;
pub mod sp_migrate;
pub mod sp_new;
pub mod sp_preflight;
pub mod sp_proof;
pub mod sp_proofs;
pub mod sp_report;
pub mod sp_resolve;
pub mod sp_resume;
pub mod sp_state;
pub mod sp_summary;
pub mod sp_tier;
pub mod sp_timings;
pub mod state_base;
pub mod state_migration;
pub mod todo_limit;

/// Um problema (erro ou aviso) já formatado como o `.py` o escreve.
pub type Aviso = String;
