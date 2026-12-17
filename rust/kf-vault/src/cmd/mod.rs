//! Comandos do `kf` (um módulo por script portado; `NAO_PORTADO` enquanto não houver).

use crate::NAO_PORTADO;

pub mod amata_cas_lint;
pub mod amata_forward;
pub mod amata_pytext;
pub mod amata_sessao;
pub mod ask_guard;
pub mod ask_loop_block;
pub mod ask_timeout;
pub mod avisos_hook;
pub mod deploy_commit_hook;
pub mod doc_move;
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
pub mod pane_launch;
pub mod pendentes;
pub mod phase_guard;
pub mod estado_migrar;
pub mod selog_clean;
pub mod setup_git_author;
pub mod skill_fase_aviso;
pub mod slow_cmd;
pub mod sp_autor;
pub mod sp_close_guard;
pub mod sp_handoff;
pub mod sp_loop;
pub mod sp_revisor;
pub mod term;
pub mod wez;
pub mod wt_curator;

/// Comandos portados, para a ajuda.
pub const LISTA: &[&str] = &[
    "amata-ai",
    "amata-cas-lint",
    "amata-et",
    "amata-pi",
    "amata-sessao",
    "ask-guard",
    "ask-loop-block",
    "ask-timeout",
    "avisos-hook",
    "deploy-commit-hook",
    "setup-git-author",
    "handoff",
    "handoff-resume",
    "health",
    "herdr-panes-check",
    "links-check",
    "loop-state",
    "michi-handoff-auto",
    "notes-hook",
    "pendentes",
    "phase-guard",
    "sp-close-guard",
    "loop-handoff",
    "selog-clean",
    "estado-migrar",
    "skill-fase-aviso",
    "slow-cmd",
    "sp-handoff",
    "sp-loop",
    "sp-autor",
    "sp-revisor",
    "term",
    "wez",
    "wt-curator",
];

/// Executa `<nome> <args>`; rc 127 se o comando não está portado.
pub fn correr(nome: &str, args: &[String]) -> u8 {
    match nome {
        "amata-ai" => amata_forward::ai(args),
        "amata-cas-lint" => amata_cas_lint::run(args),
        "amata-et" => amata_forward::et(args),
        "amata-pi" => amata_forward::pi(args),
        "amata-sessao" => amata_sessao::run(args),
        "ask-guard" => ask_guard::run(args),
        "ask-loop-block" => ask_loop_block::run(args),
        "ask-timeout" => ask_timeout::run(args),
        "avisos-hook" => avisos_hook::run(args),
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
        "pendentes" => pendentes::run(args),
        "phase-guard" => phase_guard::run(args),
        "sp-close-guard" => sp_close_guard::run(args),
        "loop-handoff" => loop_handoff::run(args),
        "selog-clean" => selog_clean::run(args),
        "estado-migrar" => estado_migrar::run(args),
        "skill-fase-aviso" => skill_fase_aviso::run(args),
        "slow-cmd" => slow_cmd::run(args),
        "sp-handoff" => sp_handoff::run(args),
        "sp-loop" => sp_loop::run(args),
        "sp-autor" => sp_autor::run(args),
        "sp-revisor" => sp_revisor::run(args),
        "term" => term::run(args),
        "wez" => wez::run(args),
        "wt-curator" => wt_curator::run(args),
        _ => NAO_PORTADO,
    }
}
