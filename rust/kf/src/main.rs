use kf_sp::phase_proof::{self, Origin};
use std::path::Path;
use std::process::ExitCode;

mod automation;
mod commands;
mod context_estimate;
mod help;

use commands::COMMANDS;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
    const STATE_CHANGING: [&str; 5] = [
        "auto-commit",
        "pr-fechar",
        "release",
        "sp-fechar",
        "sp-move",
    ];
    if args
        .first()
        .is_some_and(|a| STATE_CHANGING.contains(&a.as_str()))
        && !(args[0] == "sp-fechar" && args.iter().any(|a| a == "--check"))
    {
        if let Some(msg) = kf_guard::repo_guard::check_state_change() {
            eprintln!("{msg}");
            return ExitCode::from(1);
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
        Some("perf") => {
            let (out, err, rc) = kf_perf::run(&args[1..], &kf_vault::root::vault_root());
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
            let expanded = context_estimate::expand(&args[1..], &kf_vault::root::vault_root());
            let (out, err, rc) =
                kf_core::context_guard::run(&expanded, &ctx, kf_vault::stdin::read_bounded);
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
        Some("skills-mirror") => {
            let mut buf = Vec::new();
            if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            }
            let cwd = std::env::current_dir().unwrap_or_default();
            let (err, rc) = kf_guard::mirror::skills_mirror_hook(&buf, &cwd);
            eprint!("{err}");
            ExitCode::from(rc)
        }
        Some("dr-check") => {
            let (out, err, rc) = kf_sp::dr_check::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("error-log") => {
            let (out, err, rc) = kf_sp::error_log_cmd::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("log-resumo") => {
            let repo = std::env::current_dir().unwrap_or_default();
            let (out, err, rc) = kf_orq::log_summary::run(&args[1..], &repo);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-janela") => {
            let (out, err, rc) = kf_sp::sp_janela::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-escalao") => {
            let (out, err, rc) = kf_sp::sp_tier::run(&args[1..]);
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
        Some("init") => {
            let (out, err, rc) = kf_install::init::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("doctor") => {
            let (out, err, rc) = kf_install::doctor::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("status") => {
            let (out, err, rc) = kf_install::run_status(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("demo") => {
            let (out, err, rc) = kf_install::demo::run_demo(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("privacy-audit") => {
            let (out, err, rc) = kf_install::privacy::run(&args[1..]);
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
        Some("inflight") => {
            let mut stdin = String::new();
            if args.get(1).is_some_and(|a| a == "record" || a == "clear") {
                let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut stdin);
            }
            let (out, err, rc) = kf_inflight::run(&args[1..], &stdin);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("wait") => {
            let (out, err, rc) = kf_wait::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("bottlenecks") => {
            let (out, err, rc) = automation::bottlenecks(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_summary::run(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_approve::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-execucao") => {
            let (out, err, rc) = kf_sp::sp_execution::run(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_proofs::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-prova") => {
            let (out, err, rc) = kf_sp::sp_proof::run(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_state::run(&args[1..]);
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
        Some("next") => {
            let (out, err, rc) = kf_orq::next::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("fase-check") => {
            let (out, err, rc) = kf_sp::phases::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-tempos") => {
            let (out, err, rc) = kf_sp::sp_timings::run(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_metrics::run(&args[1..]);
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
            let (out, err, rc) = kf_sp::sp_archive::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-cobertura-diff") => {
            let (out, err, rc) = kf_sp::sp_coverage_diff::run(&args[1..]);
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
            let (out, err, rc) = kf_orq::sp_close::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("sp-reflect") => {
            let (out, err, rc) = automation::sp_reflect(&args[1..]);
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
            if args.get(1).is_some_and(|a| a == "guardar") {
                let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf);
            }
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
        Some("ship-proof") => {
            let (out, err, rc) = kf_orq::ship_proof::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("ship-testes-guard") => {
            let (out, err, rc) = kf_quality::ship_tests_guard::run(&args[1..]);
            print!("{out}");
            eprint!("{err}");
            ExitCode::from(rc as u8)
        }
        Some("eval") => {
            let (out, err, rc) = kf_eval::run(&args[1..]);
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
            if rc == 0 {
                eprint!("{}", audit_note(&args[1..]));
            }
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
            let direct = args.iter().any(|a| a == "--command" || a == "--path");
            if !direct
                && !matches!(
                    args.get(1).map(String::as_str).unwrap_or_default(),
                    "diff" | "audit" | "mirror"
                )
            {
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
            if rc != 0
                && out
                    .lines()
                    .any(|l| l.starts_with("rc=") && !l.starts_with("rc=0 "))
            {
                let repo = flag_value(&args, "--repo").unwrap_or(".");
                eprint!("{}", phase_proof::revoke_gates_of_checkout(Path::new(repo)));
            }
            if rc == 0 {
                if let Some(seal) = out.lines().rev().find(|l| l.starts_with("selo ")) {
                    let repo = flag_value(&args, "--repo").unwrap_or(".");
                    eprint!(
                        "{}",
                        phase_proof::record(
                            Path::new(repo),
                            None,
                            Origin::Checkout,
                            ("verificar", "gates"),
                            "kf gate --full",
                            seal,
                        )
                    );
                }
            }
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
        Some("painel") => {
            let (out, err, rc) = kf_painel::command(&args[1..]);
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
        Some("pr-fechar") => pr_close_command(&args),
        Some("ship") => ship_command(&args),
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
        Some("neutralidade") => {
            let (out, err, rc) = kf_quality::neutrality::run_cli(&args[1..]);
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
            "amata-cas-lint" | "amata-sessao" | "ask-guard" | "ask-loop-block" | "avisos-hook"
            | "skill-fase-aviso" | "slow-cmd" | "handoff-resume" | "handoff" | "sp-handoff"
            | "sp-loop" | "loop-handoff" | "michi-handoff-auto" | "phase-guard" | "sp-close-guard"
            | "links-check" | "loop-state" | "term" | "sp-autor" | "wt-curator" | "health"
            | "notes-hook" | "closeout" | "pendentes" | "estado-migrar" | "perguntar" | "resposta",
        ) => ExitCode::from(kf_vault::cmd::correr(&args[0], &args[1..])),
        Some(outro) => {
            eprintln!("kf: comando desconhecido: {outro}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("uso: kf <{}>", COMMANDS.join("|"));
            ExitCode::from(2)
        }
    }
}

fn pr_close_command(args: &[String]) -> ExitCode {
    let (out, err, rc) = kf_orq::pr_close::run(&args[1..]);
    let sp = flag_value(args, "--sp");
    let pr = closed_pr(&args[1..]).filter(|_| rc == 0);
    if let (Some(sp), Some(pr)) = (sp, pr) {
        kf_vault::cmd::sp_loop::note_merged_default(sp, pr_number(pr));
    }
    print!("{out}");
    eprint!("{err}");
    if let Some(pr) = pr {
        let repo = flag_value(args, "--repo").unwrap_or(".");
        eprint!("{}", merge_note(repo, sp, pr));
    }
    ExitCode::from(rc as u8)
}

pub(crate) const REFLECT_USAGE: &str = "usage: kf sp-reflect --sp SLUG --fase FASE --causa CAUSA [--patch FILE] [--repo DIR] [--backlog GAP]\n\n--patch applies the diff and records one line in ## Reflect; --backlog GAP also creates or appends the improvement-backlog SP.\n";

pub(crate) const SHIP_USAGE: &str = "usage: kf ship <pr> [--repo DIR] [--sp SLUG]\n\nWatches CI with kf ci-watch and, only when it ends green, runs kf pr-fechar.\n";

fn ship_command(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{SHIP_USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(pr) = closed_pr(&args[1..]) else {
        eprint!("{SHIP_USAGE}");
        return ExitCode::from(2);
    };
    let repo = flag_value(args, "--repo").unwrap_or(".");
    if let Err(e) = std::env::set_current_dir(repo) {
        eprintln!("kf ship: {repo}: {e}");
        return ExitCode::from(2);
    }
    let watch = [pr.to_string()];
    let (out, err, rc) = kf_orq::ci_watch::run(&watch);
    print!("{out}");
    eprint!("{err}");
    if rc != 0 {
        return ExitCode::from(rc as u8);
    }
    let mut close = vec!["pr-fechar".to_string(), pr.to_string()];
    close.extend(["--repo".to_string(), ".".to_string()]);
    if let Some(sp) = flag_value(args, "--sp") {
        close.extend(["--sp".to_string(), sp.to_string()]);
    }
    pr_close_command(&close)
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn closed_pr(args: &[String]) -> Option<&str> {
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        if !a.starts_with("--") {
            return Some(a);
        }
        rest.next();
    }
    None
}

fn pr_number(pr: &str) -> &str {
    pr.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

fn merge_note(repo: &str, sp: Option<&str>, pr: &str) -> String {
    let command = "kf pr-fechar";
    let root = Path::new(repo);
    let slug = match sp {
        Some(s) => Ok(s.to_string()),
        None => kf_orq::pr_watch::sp_of_pr(pr, root),
    };
    match slug {
        Ok(slug) => phase_proof::record(
            root,
            Some(&slug),
            Origin::Repository,
            ("ship", "pr"),
            command,
            &format!("PR {} merged", pr_number(pr)),
        ),
        Err(e) => phase_proof::not_recorded(command, &e),
    }
}

fn audit_note(args: &[String]) -> String {
    let command = "kf auditar";
    let Some(scope) = kf_quality::auditar::proof_scope(args) else {
        return String::new();
    };
    let root = Path::new(&scope.repo);
    if let Some(Err(e)) = scope
        .base
        .as_deref()
        .map(|b| phase_proof::covers_branch(root, b))
    {
        return phase_proof::not_recorded(command, &e);
    }
    if scope.files == 0 {
        return phase_proof::not_recorded(command, "no files audited");
    }
    let range = scope.base.map_or_else(
        || "in the whole repository".to_string(),
        |b| format!("since {b}"),
    );
    phase_proof::record(
        root,
        scope.sp.as_deref(),
        Origin::Checkout,
        ("verificar", "auditar"),
        command,
        &format!("no findings in {} files {range}", scope.files),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_help() {
        let missing: Vec<&&str> = COMMANDS
            .iter()
            .filter(|c| help::find(c).is_none())
            .collect();
        assert!(missing.is_empty(), "commands without help: {missing:?}");
    }

    #[test]
    fn every_usage_starts_with_its_own_command() {
        for x in help::TABLE {
            let text = help::usage_text(x);
            let own = format!("kf {}", x.name);
            let ok = text.starts_with(&own) || text.contains(&format!("\n\nUso: {own}"));
            assert!(ok, "{}: {text}", x.name);
        }
    }

    #[test]
    fn handoff_help_shows_flags_and_body_template() {
        let text = help::command_help(help::find("handoff").unwrap());
        assert!(text.contains("--write --slug"));
        assert!(text.contains(kf_orq::handoff_policy::TEMPLATE));
    }

    #[test]
    fn help_table_has_no_unknown_or_duplicate_commands() {
        let mut seen = std::collections::HashSet::new();
        for x in help::TABLE {
            assert!(COMMANDS.contains(&x.name), "unknown: {}", x.name);
            assert!(seen.insert(x.name), "duplicate: {}", x.name);
        }
    }
}
