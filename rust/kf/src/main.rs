use std::process::ExitCode;

mod help;

const COMANDOS: &[&str] = &[
    "sb-worktree",
    "herdr",
    "herdr-spike-agent",
    "version",
    "context-budget",
    "open-doc",
    "da-stop",
    "context-guard",
    "sp-validate",
    "sp-validate-hook",
    "dr-check",
    "sp-escalao",
    "auto-commit",
    "sp-list",
    "catalog",
    "docs-spec",
    "docs-for",
    "docs-profile",
    "docs-bench",
    "docs-check",
    "docs-init",
    "feature-map",
    "usage",
    "report",
    "sp-resumo",
    "sp-gates",
    "sp-gates-parse",
    "sp-forbidden",
    "sp-aprovar",
    "sp-execucao",
    "sp-new",
    "sp-provas",
    "sp-prova",
    "sp-report",
    "sp-estado",
    "sp-journal",
    "fase-check",
    "sp-tempos",
    "sp-preflight",
    "sp-resume",
    "sp-metricas",
    "sp-migrate",
    "sp-arquivar",
    "sp-cobertura-diff",
    "pane",
    "term-ls",
    "sp-fechar",
    "sp-move",
    "plan-validate",
    "config",
    "engine",
    "modelos",
    "disco",
    "doc-list",
    "doc-move",
    "sp-organize",
    "quality",
    "quality-ratchet",
    "ship-testes-guard",
    "1000x",
    "auditar",
    "michi-checkpoint",
    "secret-scan",
    "env-scrub",
    "guard",
    "push-guard",
    "gate",
    "link",
    "kf-painel-hook",
    "pr-corpo",
    "pr-fechar",
    "hooks",
    "release",
    "self-update",
    "tab-title",
    "pr-watch",
    "ci-watch",
    "skill-cut",
    "ds-validate",
    "ds-lint",
    "ds-export",
    "ds-init",
    "ds-verify",
    "test",
    "parity",
    "amata-ai",
    "amata-cas-lint",
    "amata-et",
    "amata-pi",
    "amata-sessao",
    "ask-guard",
    "ask-loop-block",
    "ask-timeout",
    "avisos-hook",
    "skill-fase-aviso",
    "slow-cmd",
    "handoff-resume",
    "handoff",
    "sp-handoff",
    "sp-loop",
    "sp-autor",
    "loop-handoff",
    "michi-handoff-auto",
    "phase-guard",
    "sp-close-guard",
    "links-check",
    "loop-state",
    "term",
    "sp-revisor",
    "wez",
    "wt-curator",
    "health",
    "notes-hook",
    "pendentes",
    "selog-clean",
    "estado-migrar",
    "herdr-panes-check",
    "deploy-commit-hook",
    "setup-git-author",
];

const MOVED_TO_SB: &[&str] = &[
    "sp-move",
    "sp-fechar",
    "link",
    "hooks",
    "sp-organize",
    "skill-cut",
    "sp-prova",
    "sp-list",
    "sp-report",
    "sp-resumo",
    "sp-validate",
    "sp-validate-hook",
    "dr-check",
    "plan-validate",
    "sp-escalao",
    "open-doc",
    "sp-forbidden",
    "sp-aprovar",
    "sp-execucao",
    "sp-metricas",
    "sp-provas",
    "sp-new",
    "sp-gates",
    "sp-gates-parse",
    "sp-journal",
    "sp-preflight",
    "sp-resume",
    "sp-estado",
];

fn deprecation_notice(cmd: &str) -> Option<String> {
    MOVED_TO_SB
        .contains(&cmd)
        .then(|| format!("kf {cmd} is deprecated: use `sb {cmd}`"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        if let Some(note) = args.first().and_then(|c| deprecation_notice(c)) {
            eprintln!("{note}");
        }
    }
    if help::wants_overview(&args) {
        print!("{}", help::overview());
        return ExitCode::SUCCESS;
    }
    if help::wants_help(&args) {
        if let Some(entry) = help::find(&args[0]) {
            print!("{}", help::command_help(entry));
            return ExitCode::SUCCESS;
        }
    }
    match args.first().map(String::as_str) {
        Some("sb-worktree") => ExitCode::from(kf_wt::sb_worktree::run(&args[1..])),
        Some("herdr") => {
            let (out, rc) = kf_orq::herdr_cli::run(&args[1..]);
            println!("{out}");
            ExitCode::from(rc as u8)
        }
        Some("herdr-spike-agent") => {
            let (out, err, rc) = kf_orq::herdr_spike::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("version") => {
            println!("{}", kf_core::version_json());
            ExitCode::SUCCESS
        }
        Some("context-budget") => {
            let hook = args.get(1).is_some_and(|a| a == "--hook");
            if hook {
                let mut input = String::new();
                let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
                print!(
                    "{}",
                    kf_core::context_budget::run_hook(&input, |k| std::env::var(k).ok())
                );
                return ExitCode::SUCCESS;
            }
            let (out, rc) = kf_core::context_budget::run(|k| std::env::var(k).ok());
            print!("{out}");
            ExitCode::from(rc as u8)
        }
        Some("open-doc") => {
            let (out, rc) = kf_core::open_doc::run(&args[1..]);
            print!("{out}");
            ExitCode::from(rc as u8)
        }
        Some("da-stop") => {
            let (out, rc) = kf_core::da_stop::run(&args[1..]);
            print!("{out}");
            ExitCode::from(rc as u8)
        }
        Some("context-guard") => {
            let mut ctx = kf_core::context_guard::ctx_from_env(|k| std::env::var(k).ok());
            if ctx.modelos_path.as_os_str().is_empty() {
                ctx.modelos_path = kf_vault::root::vault_root()
                    .join(".claude")
                    .join("modelos.json");
            }
            let (out, err, rc) = kf_core::context_guard::run(&args[1..], &ctx, || {
                let mut buf = Vec::new();
                let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
                buf
            });
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-validate") => {
            let (out, err, rc) = kf_sp::cli::sp_validate(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-validate-hook") => {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            let (out, err, rc) = kf_sp::cli::sp_validate_hook(&buf);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("dr-check") => {
            let (out, err, rc) = kf_sp::dr_check::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-escalao") => {
            let (out, err, rc) = kf_sp::sp_escalao::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("auto-commit") => {
            let (out, err, rc) = kf_git::run_cli(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-list") => {
            let (out, err, rc) = kf_sp::sp_list::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-for") => {
            let (out, err, rc) = kf_projdocs::cli::run_for(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-profile") => {
            let (out, err, rc) = kf_projdocs::cli::run_profile(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-bench") => {
            let (out, err, rc) = kf_projdocs::run_bench(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-spec") => {
            let (out, err, rc) = kf_projdocs::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-check") => {
            let (out, err, rc) = kf_projdocs::run_docs_check(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("docs-init") => {
            let (out, err, rc) = kf_projdocs::run_docs_init(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("feature-map") => {
            let (out, err, rc) = kf_projdocs::run_feature_map(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("catalog") => {
            let (out, err, rc) = kf_catalog::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("usage") | Some("report") => {
            let (out, err, rc) = kf_usage::run(&args);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-resumo") => {
            let (out, err, rc) = kf_sp::sp_resumo::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-gates") => {
            let (out, err, rc) = kf_sp::sp_gates::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-gates-parse") => {
            let (out, err, rc) = kf_sp::sp_gates::parse_json(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-forbidden") => match args.get(1) {
            Some(cmd) if args.len() == 2 => match kf_sp::gates::forbidden(cmd) {
                Some(reason) => {
                    println!("{reason}");
                    ExitCode::from(1)
                }
                None => ExitCode::SUCCESS,
            },
            _ => {
                eprintln!("usage: kf sp-forbidden <command>");
                ExitCode::from(2)
            }
        },
        Some("sp-aprovar") => {
            let (out, err, rc) = kf_sp::sp_aprovar::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-execucao") => {
            let (out, err, rc) = kf_sp::sp_execucao::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-new") => {
            let (out, err, rc) = kf_sp::sp_new::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-provas") => {
            let (out, err, rc) = kf_sp::sp_provas::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-prova") => {
            let (out, err, rc) = kf_sp::sp_prova::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-report") => {
            let (out, err, rc) = kf_sp::sp_report::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-estado") => {
            let (out, err, rc) = kf_sp::sp_estado::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-journal") => {
            let (out, err, rc) = kf_sp::sp_journal::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("fase-check") => {
            let (out, err, rc) = kf_sp::fases::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-tempos") => {
            let (out, err, rc) = kf_sp::sp_tempos::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-preflight") => {
            let (out, err, rc) = kf_sp::sp_preflight::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-resume") => {
            let (out, err, rc) = kf_sp::sp_resume::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-metricas") => {
            let (out, err, rc) = kf_sp::sp_metricas::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-migrate") => {
            let (out, err, rc) = kf_sp::sp_migrate::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-arquivar") => {
            let (out, err, rc) = kf_sp::sp_arquivar::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-cobertura-diff") => {
            let (out, err, rc) = kf_sp::sp_cobertura_diff::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("pane") => {
            let (out, err, rc) = kf_orq::pane_cli::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("term-ls") => {
            let (out, err, rc) = kf_orq::term_ls::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-fechar") => {
            let (out, err, rc) = kf_orq::sp_fechar::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-move") => {
            let (out, err, rc) = kf_orq::sp_move::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("plan-validate") => {
            let (out, err, rc) = kf_sp::plan_validate::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("config") => {
            let (out, err, rc) = kf_config::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("engine") => {
            let (out, err, rc) = kf_engine::run(&args[1..], kf_sp::gates::forbidden);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("modelos") => {
            let mut args = args[1..].to_vec();
            // Sem --config: mesmo default dos outros `kf` (raiz do vault) e do modelos.py do vault.
            // Injectado no fim: o modo envelope lê `args.first()` como comando.
            if !args.iter().any(|a| a == "--config") {
                let padrao = kf_vault::root::vault_root()
                    .join(".claude")
                    .join("modelos.json");
                args.push("--config".to_string());
                args.push(padrao.to_string_lossy().into_owned());
            }
            let args = &args[..];
            let stdin_data = if args.iter().any(|a| a == "--json")
                && !std::io::IsTerminal::is_terminal(&std::io::stdin())
            {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let mut buf = String::new();
                    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf);
                    let _ = tx.send(buf);
                });
                rx.recv_timeout(std::time::Duration::from_secs(2)).ok()
            } else {
                None
            };
            let (out, err, rc) = kf_modelos::run_stdin(args, stdin_data.as_deref());
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("disco") => {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            let (out, err, rc) = kf_disco::run(&args[1..], &buf);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("doc-list") => {
            let (out, err, rc) = kf_doc::run_list(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("doc-move") => {
            let (out, err, rc) = kf_doc::run_move(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-organize") => {
            let (out, err, rc) = kf_doc::organize::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("quality-ratchet") => {
            let (out, err, rc) = kf_quality::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("quality") => {
            let (out, err, rc) = kf_quality::quality::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ship-testes-guard") => {
            let (out, err, rc) = kf_quality::ship_testes_guard::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("1000x") => {
            let (out, err, rc) = kf_1000x::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("auditar") => {
            let (out, err, rc) = kf_quality::auditar::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("michi-checkpoint") => {
            let (out, err, rc) = kf_michi::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("secret-scan") => {
            let (out, err, rc) = kf_core::secret_scan::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("env-scrub") => {
            let (out, err, rc) = kf_core::env_scrub::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("guard") => {
            let mut buf = Vec::new();
            if !matches!(
                args.get(1).map(String::as_str).unwrap_or_default(),
                "diff" | "audit"
            ) {
                let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            }
            let (out, err, rc) = kf_guard::run(&args[1..], &buf);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("push-guard") => {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            let (out, err, rc) = kf_guard::push_guard::run(&buf);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("gate") => {
            let (out, err, rc) = kf_guard::gate::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("link") => {
            let (out, err, rc) = kf_link::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("kf-painel-hook") => {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            let (out, err, rc) = kf_painel::run(&args[1..], &buf);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("pr-corpo") => {
            let (out, err, rc) = kf_pr::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("pr-fechar") => {
            let (out, err, rc) = kf_orq::pr_fechar::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("hooks") => {
            let (out, err, rc) = kf_orq::hooks::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("release") => {
            let (out, err, rc) = kf_orq::release::run_cli(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("self-update") => {
            let (out, err, rc) = kf_orq::self_update::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("tab-title") => {
            let (out, err, rc) = kf_orq::tab_title::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ci-watch") => {
            let (out, err, rc) = kf_orq::ci_watch::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("pr-watch") => {
            let (out, err, rc) = kf_orq::pr_watch::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("skill-cut") => {
            let (out, err, rc) = kf_doc::skill_cut::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ds-validate") => {
            let (out, err, rc) = kf_ds::run_validate(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ds-lint") => {
            let (out, err, rc) = kf_ds::run_lint(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ds-export") => {
            let (out, err, rc) = kf_ds::run_export(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ds-init") => {
            let (out, err, rc) = kf_ds::run_init(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ds-verify") => {
            let (out, err, rc) = kf_ds::run_verify(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("test") => ExitCode::from(kf_test::run(&args[1..]) as u8),
        Some("parity") => {
            let (out, err, rc) = kf_parity::run_cli(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some(
            "amata-ai" | "amata-cas-lint" | "amata-et" | "amata-pi" | "amata-sessao" | "ask-guard"
            | "ask-loop-block" | "ask-timeout" | "avisos-hook" | "skill-fase-aviso" | "slow-cmd"
            | "handoff-resume" | "handoff" | "sp-handoff" | "sp-loop" | "loop-handoff"
            | "michi-handoff-auto" | "phase-guard" | "sp-close-guard" | "links-check"
            | "loop-state" | "term" | "sp-revisor" | "sp-autor" | "wez" | "wt-curator" | "health"
            | "notes-hook" | "pendentes" | "selog-clean" | "estado-migrar" | "herdr-panes-check"
            | "deploy-commit-hook" | "setup-git-author",
        ) => ExitCode::from(kf_vault::cmd::correr(&args[0], &args[1..])),
        Some(outro) => {
            eprintln!("kf: comando desconhecido: {outro}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("uso: kf <{}>", COMANDOS.join("|"));
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_help() {
        let missing: Vec<&&str> = COMANDOS
            .iter()
            .filter(|c| help::find(c).is_none())
            .collect();
        assert!(missing.is_empty(), "commands without help: {missing:?}");
    }

    #[test]
    fn help_table_has_no_unknown_or_duplicate_commands() {
        let mut seen = std::collections::HashSet::new();
        for x in help::TABLE {
            assert!(COMANDOS.contains(&x.name), "unknown: {}", x.name);
            assert!(seen.insert(x.name), "duplicate: {}", x.name);
        }
    }

    #[test]
    fn moved_command_gets_notice() {
        let note = deprecation_notice("sp-move").unwrap_or_default();
        assert_eq!(note, "kf sp-move is deprecated: use `sb sp-move`");
    }

    #[test]
    fn kept_command_has_no_notice() {
        assert!(deprecation_notice("loop-state").is_none());
    }

    #[test]
    fn moved_commands_are_unique() {
        let mut v = MOVED_TO_SB.to_vec();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), MOVED_TO_SB.len());
    }
}
