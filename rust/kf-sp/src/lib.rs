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

pub mod cli;
pub mod dr_check;
pub mod encadeamento;
pub mod estado_base;
pub mod estado_migracao;
pub mod fases;
pub mod frontmatter;
pub mod gates;
pub mod journal_signals;
pub mod kf_errlog;
pub mod kf_erros;
pub mod painel_estado;
pub mod pane_names;
pub mod plan_validate;
pub mod pyargs;
pub mod pydump;
pub mod pytext;
pub mod schema;
pub mod sp_aprovacao;
pub mod sp_aprovar;
pub mod sp_arquivar;
pub mod sp_cache;
pub mod sp_cobertura_diff;
pub mod sp_escalao;
pub mod sp_estado;
pub mod sp_execucao;
pub mod sp_find;
pub mod sp_gates;
pub mod sp_journal;
pub mod sp_list;
pub mod sp_locations;
pub mod sp_metricas;
pub mod sp_migrate;
pub mod sp_new;
pub mod sp_preflight;
pub mod sp_prova;
pub mod sp_provas;
pub mod sp_report;
pub mod sp_resolve;
pub mod sp_resume;
pub mod sp_resumo;
pub mod sp_tempos;

/// Um problema (erro ou aviso) já formatado como o `.py` o escreve.
pub type Aviso = String;
