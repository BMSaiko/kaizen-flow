//! Comandos do `kf` (um módulo por script portado; `NAO_PORTADO` enquanto não houver).

use crate::NAO_PORTADO;

pub mod amata_cas_lint;
pub mod amata_forward;
pub mod amata_pytext;
pub mod amata_session;
pub mod ask_guard;
pub mod ask_loop_block;
pub mod ask_timeout;
pub mod deploy_commit_hook;
pub mod doc_ops;
pub mod handoff;
pub mod handoff_pane;
pub mod handoff_resume;
pub mod handoff_spawn;
pub mod health;
pub mod herdr_panes_check;
pub mod links_check;
pub mod loop_handoff;
pub mod loop_state;
pub mod michi_handoff_auto;
pub mod notes_hook;
pub mod notices_hook;
pub mod pane_launch;
pub mod pending;
pub mod phase_guard;
pub mod question;
pub mod selog_clean;
pub mod setup_git_author;
pub mod skill_phase_warn;
pub mod slow_cmd;
pub mod sp_ack;
pub mod sp_author;
pub mod sp_close_guard;
pub mod sp_handoff;
pub mod sp_loop;
pub mod sp_revisor;
pub mod state_migrate;
pub mod term;
pub mod wt_curator;

/// Executa `<nome> <args>`; rc 127 se o comando não está portado.
pub fn correr(nome: &str, args: &[String]) -> u8 {
    match nome {
        "amata-ai" => amata_forward::ai(args),
        "amata-cas-lint" => amata_cas_lint::run(args),
        "amata-et" => amata_forward::et(args),
        "amata-pi" => amata_forward::pi(args),
        "amata-sessao" => amata_session::run(args),
        "ask-guard" => ask_guard::run(args),
        "ask-loop-block" => ask_loop_block::run(args),
        "ask-timeout" => ask_timeout::run(args),
        "perguntar" => question::run_ask(args),
        "resposta" => question::run_answer(args),
        "avisos-hook" => notices_hook::run(args),
        "deploy-commit-hook" => deploy_commit_hook::run(args),
        "setup-git-author" => setup_git_author::run(args),
        "handoff" => handoff::run(args),
        "handoff-resume" => handoff_resume::run(args),
        "health" => health::run(args),
        "herdr-panes-check" => herdr_panes_check::run(args),
        "links-check" => links_check::run(args),
        "loop-state" => loop_state::run(args),
        "michi-handoff-auto" => michi_handoff_auto::run(args),
        "notes-hook" => notes_hook::run(args),
        "pendentes" => pending::run(args),
        "phase-guard" => phase_guard::run(args),
        "sp-close-guard" => sp_close_guard::run(args),
        "loop-handoff" => loop_handoff::run(args),
        "selog-clean" => selog_clean::run(args),
        "estado-migrar" => state_migrate::run(args),
        "skill-fase-aviso" => skill_phase_warn::run(args),
        "slow-cmd" => slow_cmd::run(args),
        "sp-handoff" => sp_handoff::run(args),
        "sp-loop" => sp_loop::run(args),
        "sp-autor" => sp_author::run(args),
        "sp-revisor" => sp_revisor::run(args),
        "term" => term::run(args),
        "wt-curator" => wt_curator::run(args),
        _ => NAO_PORTADO,
    }
}
