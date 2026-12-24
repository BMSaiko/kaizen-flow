pub struct Entry {
    pub name: &'static str,
    pub group: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
}

const fn e(
    name: &'static str,
    group: &'static str,
    summary: &'static str,
    usage: &'static str,
) -> Entry {
    Entry {
        name,
        group,
        summary,
        usage,
    }
}

pub const TABLE: &[Entry] = &[
    e("sp-new", "sp", "Create a Super Prompt in the central SP folder (docs-profile fora-de-escopo applies only when --escopo is non-empty)", "kf sp-new --project P --slug S (--priority P1|P2|P3|P4 | --ficheiros N --horas H) [--modo auto|manual] [--commit|--push|--pr|--merge auto|nunca] [--gate CMD]... [--escopo T] [--fora-de-escopo T] [--decisao T]... [--depends-on SLUG...] [--ui] [--docs [REPO]] [--program S --children a,b] [--substitui SLUG] [--forcar MOTIVO] [--parent SLUG] [--passos N] [--risco baixo|medio|alto] [--michi M] [--permissoes P] [--permitir CMD]... [--restricoes T] [--prova T] [--origem T] [--perfil P] [--max-tentativas N] [--max-requests N] [--escalar E] [--parar-se A,B] [--sem-aviso-janela] [--date YYYY-MM-DD] [--root DIR]"),
    e("sp-list", "sp", "List pending Super Prompts grouped by program", "kf sp-list [--root DIR] [--repo DIR] [--project P] [--status todo|doing] [--sort priority|created|status] [--reverse] [--all] [--flat] [--tudo] [--tree] [--tree-closed SLUG] [--json]"),
    e("sp-estado", "sp", "Show state, steps and gates of one SP", kf_sp::sp_state::USAGE),
    e("sp-resumo", "sp", "Print the approval summary of an SP", "kf sp-resumo SLUG [--project P] [--root DIR]"),
    e("sp-aprovar", "sp", "Record the human approval of a new SP", kf_sp::sp_approve::USAGE),
    e("sp-validate", "sp", "Validate the structure of SP files", "kf sp-validate FILE... [--json]"),
    e("sp-validate-hook", "hook", "Deprecated alias: PostToolUse hook that validates an edited SP (reads JSON on stdin); use kf sp-validate", "kf sp-validate-hook < event.json"),
    e("sp-move", "sp", "Move an SP between TODO, Doing and Done", kf_orq::sp_move::USAGE),
    e("sp-reflect", "sp", "Apply a patch and record one Reflect line in the SP (flags recurring causes)", kf_orq::sp_reflect::USAGE),
    e("sp-fechar", "sp", "Close a finished SP with its proof of done", kf_orq::sp_close::USAGE),
    e("sp-gates", "sp", "Run the gates of an SP and report rc per command", kf_sp::sp_gates::USAGE),
    e("sp-gates-parse", "sp", "Parse the gates of an SP file as JSON", "kf sp-gates-parse FILE"),
    e("sp-forbidden", "sp", "Check a command against the forbidden-command list", "kf sp-forbidden COMMAND"),
    e("sp-execucao", "sp", "Set or read the execution mode of a parent SP", kf_sp::sp_execution::USAGE),
    e("sp-provas", "sp", "List the proofs recorded for an SP", kf_sp::sp_proofs::USAGE),
    e("sp-prova", "sp", "Record a proof file for an SP (copies bytes into sp/proofs/)", kf_sp::sp_proof::USO),
    e("sp-report", "sp", "Build the final report of an SP from gates and git", kf_sp::sp_report::USAGE),
    e("retomar", "sp", "Print the last dossier phase and next step of an SP (cold start)", "kf retomar --sp FILE"),
    e("dossier", "sp", "Check, draft or write the per-phase dossier entry of an SP", "kf dossier --sp FILE --fase F [--draft [--passo P]... [--gate G]... [--dir D] | --write TEXT | --check]"),
    e("sp-journal", "sp", "Record and read SP journal steps (passo, fim, estado, lista, ver, limpar, reconstruir); slug inferred; exemplos: kf sp-journal passo da/p1 | fim | estado", kf_sp::sp_journal::USAGE),
    e("next", "sp", "Say the one command that comes next for an SP, its phase and why (read-only)", kf_orq::next::USAGE),
    e("fase-check", "sp", "List the mandatory michi phases still missing for an SP", kf_sp::phases::USAGE),
    e("sp-preflight", "sp", "Pre-flight checks before executing an SP", kf_sp::sp_preflight::USAGE),
    e("sp-resume", "sp", "Resume an interrupted SP from its journal and checkpoint", kf_sp::sp_resume::USAGE),
    e("sp-tempos", "sp", "Time per phase from the SP journals", kf_sp::sp_timings::USAGE),
    e("sp-metricas", "sp", "Metrics over closed SPs and reflects", "kf sp-metricas [--reflect|--excecoes|--reprocessar D]"),
    e("sp-migrate", "sp", "Migrate a project's SPs to the central folder", kf_sp::sp_migrate::USAGE),
    e("sp-arquivar", "sp", "Archive named Done SPs to the vault", kf_sp::sp_archive::USAGE),
    e("sp-cobertura-diff", "sp", "Check coverage of the changed lines against a threshold", kf_sp::sp_coverage_diff::USAGE),
    e("sp-organize", "sp", "Organize SP folders by project and state", "kf sp-organize [--project P] [--apply] [--root DIR]"),
    e("sp-escalao", "sp", "Classify an SP size and propose a split", "kf sp-escalao --project P --slug S --ficheiros N --horas H [--priority P1|P2|P3|P4] [--risco baixo|medio|alto] [--escalao pequena|media|grande]"),
    e("error-log", "vault", "Show or summarise the local script failure log", "kf error-log [--tail N] [--summary]"),
    e("log-resumo", "pr", "Summarise a CI log to the configured window", "kf log-resumo [--file PATH] [--lines N]"),
    e("sp-janela", "sp", "Measure SP window thresholds from handoff history", "kf sp-janela --medir [--handoffs DIR] [--repo DIR] [--gravar]"),
    e("sp-handoff", "loop", "Hand an SP over to a fresh session", kf_vault::cmd::sp_handoff::HELP),
    e("sp-loop", "loop", "Run SPs in sequence until all are Done", kf_vault::cmd::sp_loop::USAGE),
    e("sp-autor", "sp", "Open a pane that writes or reviews an SP", kf_vault::cmd::sp_author::USAGE),
    e("sp-revisor", "sp", "Independent reviewer for an SP change", kf_vault::cmd::sp_revisor::USAGE),
    e("dr-check", "sp", "Check that a Research Brief has sources", "kf dr-check FILE"),
    e("plan-validate", "sp", "Validate a plan file (phases, Risks, Out of Scope, Cortes) and its gates", "kf plan-validate FILE [--gates]"),
    e("michi-checkpoint", "michi", "Save or restore a work checkpoint", "kf michi-checkpoint (save|restore|list) --slug S [--repo DIR] [--dir DIR] [--n N] [--only PATH...] [--apply]"),
    e("michi-handoff-auto", "michi", "Automatic handoff between michi sessions", kf_vault::cmd::michi_handoff_auto::HELP),
    e("phase-guard", "hook", "Hook that blocks work out of phase order", "kf phase-guard < event.json"),
    e("sp-close-guard", "hook", "PreToolUse hook that blocks kf sp-fechar while the SP lacks phases, proof, reflect, docs or decisions", "kf sp-close-guard < event.json"),
    e("skill-fase-aviso", "hook", "Hook that warns when a phase skill was not loaded", "kf skill-fase-aviso < event.json"),
    e("skill-cut", "doc", "Measure and cut the size of a skill", "kf skill-cut SKILL \"## Section\" REF --title TXT [--numbered]"),
    e("1000x", "quality", "Improvement loop with speed, prune, prop and prove modes", kf_1000x::USAGE),
    e("auditar", "quality", "Read-only audit of an SP, PR or vault area", kf_quality::auditar::USAGE),
    e("quality", "quality", "Run the quality checks of the repo", "kf quality [--repo DIR] [--base REF] [--so STEP...] [--lista]"),
    e("quality-ratchet", "quality", "Ratchet the quality baseline so it only improves", "kf quality-ratchet [--repo DIR] [--baseline FILE] [--diff BASE] [--so ruff|mypy|eslint|tsc] [--atualizar] [--strict-lista]"),
    e("ship-proof", "quality", "Fail when a Done SP of a code repo has no merged PR in its Report", kf_orq::ship_proof::USAGE),
    e("ship-testes-guard", "quality", "Fail when the owner's tests were weakened in a diff", "kf ship-testes-guard BASE..HEAD [--repo DIR]"),
    e("gate", "quality", "Run the full repo gate or mutation-check an SP's gates", "kf gate --full [--repo DIR] | kf gate --mutate SP [--budget S] [--max-mutants N] [--json]"),
    e("test", "quality", "Run the test suites of the repo", "kf test [fast|full] [--keep-basetemp] [-- ARGS...]"),
    e("neutralidade", "quality", "Fail when the core names a harness or model", kf_quality::neutrality::HELP),
    e("parity", "quality", "Check CLAUDE and AGENTS parity", "kf parity --matrix FILE | --py CMD --rs CMD CASE... | --golden --rs CMD CASE..."),
    e("context-budget", "vault", "Check the startup context size against the 15 KB limit", "kf context-budget [--hook]"),
    e("context-guard", "hook", "Hook that guards the context window size", "kf context-guard [--limit N | --limite N] [--transcript FILE | --tokens N | --stdin-json | --estimar [--slug S] [--ficheiro FILE]...] [--local] [--handoff] [--json]"),
    e("doc-list", "doc", "List tracked documents", "kf doc-list [--all] [--root DIR]"),
    e("doc-move", "doc", "Move a document and fix its links", "kf doc-move SRC DST [--root DIR]"),
    e("links-check", "vault", "Report broken wiki links", "kf links-check [--root DIR] [--json]"),
    e("link", "vault", "Resolve a wiki link or list backlinks", "kf link (--check|--apply) [--core DIR] [--vault DIR | --home]"),
    e("health", "vault", "Vault health summary", "kf health [--repo DIR] [--dias N] [--detalhe | --json] | --fix [--aplicar]"),
    e("pendentes", "vault", "List pending items of the vault", "kf pendentes [--repo DIR] [--retomar | --stop]"),
    e("notes-hook", "hook", "Hook that updates the daily notes", "kf notes-hook --hook [--stamp PATH] [--repo DIR]"),
    e("docs-spec", "doc", "List the project docs standard by level or detect the project kind", kf_projdocs::USAGE),
    e("docs-for", "doc", "List the docs and line ranges to read for a task, SP or paths", kf_projdocs::cli::USAGE_FOR),
    e("docs-profile", "doc", "Show gates, hard rules, out-of-scope and the suggested profile of a repo", kf_projdocs::cli::USAGE_PROFILE),
    e("docs-bench", "doc", "Measure files read before the first edit and compare A/B runs of the docs experiment", kf_projdocs::bench::USAGE_BENCH),
    e("docs-check", "doc", "Check project docs for missing, invalid, broken-link and feature-map drift findings", "kf docs-check [REPO] [--nivel minimo|padrao|completo] [--json] [--changed BASE] [--hook] [--doc ID]"),
    e("init", "core", "Create the SP, DR and DP folders and detect the test command", "kf init [REPO] [--metodo worktree-pr|worktree-merge|direto]"),
    e("doctor", "core", "Check the kaizen install and validate the SPs", "kf doctor [REPO] [--fix]"),
    e("status", "core", "List the SPs of an installed project", "kf status [REPO]"),
    e("demo", "core", "Run the SP cycle end to end in a throwaway repo", "kf demo [--keep]"),
    e("privacy-audit", "core", "Scan a tree for private names, paths, emails and tokens", "kf privacy-audit [DIR]"),
    e("docs-init", "doc", "Create the missing project docs with detected facts and to-confirm placeholders", "kf docs-init [REPO] [--nivel minimo|padrao|completo] [--only id,id] [--lingua en|pt] [--dry-run] [--json]"),
    e("feature-map", "doc", "Validate the feature map (alias of docs-check limited to docs/feature-map.md)", "kf feature-map check [REPO] [--json] [--changed BASE] [--hook]"),
    e("catalog", "vault", "Report, render or check the catalog of edge cases and use cases", kf_catalog::USAGE),
    e("config", "vault", "Read project configuration", "kf config (all|sp_root|docs_root|user_name|painel_backend|herdr|cobertura_diff|qualidade|protected_files|hooks|destino|autorizacoes|desenvolvimento|metodo_autorizacoes) --repo DIR [--project P] [--ramo R] --json"),
    e("estado-migrar", "vault", "Copy vault .kaizen/estado to the global state dir", "kf estado-migrar [--dry-run]"),
    e("herdr-panes-check", "term", "Check herdr pane sprawl against the tab limit", "kf herdr-panes-check [--json FILE] [--max N]"),
    e("deploy-commit-hook", "git", "Deploy the commit-msg hook to all vault repos", "kf deploy-commit-hook [--repo R]"),
    e("engine", "vault", "Edit structured fields of vault files", "kf engine (frontmatter|frontmatter-lines|bloco|campos|seccao --titulo T [--ignorar-caixa]|list|permitir|autorizacoes|precisa --acao A|relocate --src F --dst F|rewrite --campos JSON) (--file F | --valor V) [--repo DIR] [--ramo R] --json"),
    e("modelos", "vault", "Show or resolve the model table", "kf modelos [--config F] (list|get PAPEL [--cadeia|--json]|michi [NIVEL]|args PAPEL|resolve PAPEL [--harness H]|resolve-model MODELO [--json]|set PAPEL MODELO [--effort E]|sync [--check]|local)"),
    e("disco", "vault", "Disk usage and cleanup of agent sessions", "kf disco (dono --raiz DIR --slug S [--agora T]|ler-json --path F|guardar --path F < value.json|lock tomar|libertar|renovar --raiz DIR --slug S [--pid N] [--painel P]) --json"),
    e("wait", "vault", "Block until a file, pid, PR checks or command is ready", kf_wait::USAGE),
    e("bottlenecks", "vault", "Bottleneck report from session transcripts", "kf bottlenecks [--since YYYY-MM-DD] [--dir DIR] [--json] [--allowlist] [--candidates [--threshold N] [--sps DIR] [--date YYYY-MM-DD]]"),
    e("usage", "vault", "Claude Code usage report", "kf usage [--repo DIR] [--source S] [--prices FILE] [--claude-root DIR] [--codex-root DIR] [--days N] [--since D] [--top N] [--week W] [--out FILE]"),
    e("report", "vault", "Usage report by period", "kf report [--week W] [--out FILE] [--print] [--repo DIR] [--source S] [--prices FILE] [--claude-root DIR] [--codex-root DIR] [--days N] [--since D] [--top N]"),
    e("version", "core", "Print the kf version as JSON", "kf version"),
    e("self-update", "core", "Update the kf binary", "kf self-update [--slug S] [--repo PATH] [--dry-run]"),
    e("hooks", "core", "Fire the project hooks for an SP event", kf_orq::hooks::USO),
    e("release", "core", "Assisted release: semver, changelog and PR", "kf release (plan|prepare|publish) [--repo DIR] [--base BRANCH] [--data YYYY-MM-DD] [--gate CMD]... [--confirmo]"),
    e("tab-title", "core", "Set the terminal tab title", "kf tab-title SLUG [--pane N]"),
    e("sb-worktree", "git", "Manage vault worktrees", "kf sb-worktree (ensure SLUG [--map PATH...]|needs PATH...|merge SLUG [--force]|finish SLUG [--force]|clean SLUG|clean-all [--yes]|list|report [--json]|slug-of PATH...|target-prune [--days N] [--yes]|tmp-prune [--dir DIR] [--days N] [--yes]) [--repo DIR]"),
    e("wt-curator", "git", "Review and clean stale worktrees", "kf wt-curator [--repo DIR] [--dias N] [--json | --aplicar]"),
    e("auto-commit", "git", "Stage and commit with an explicit message", "kf auto-commit [--repo DIR] --prefix PATH... -m MSG"),
    e("guard", "git", "Guard against dangerous git operations", "kf guard < event.json | kf guard diff [--repo DIR] [--base REF] | kf guard check [--command CMD | --path FILE] [--cwd DIR] [--only RULE] | kf guard audit [--home DIR] [--code-root DIR]"),
    e("push-guard", "hook", "Hook that blocks unsafe pushes", "kf push-guard < event.json"),
    e("secret-scan", "git", "Scan staged changes or a range for secrets", "kf secret-scan [--staged | --pre-push | --range A..B | --install]"),
    e("env-scrub", "git", "Scrub secrets from the environment of a command", "kf env-scrub -- CMD..."),
    e("pr-corpo", "pr", "Build the pull request body from the SP", kf_pr::USO),
    e("pr-fechar", "pr", "Close out a pull request", kf_orq::pr_close::USO),
    e("pr-watch", "pr", "Watch a pull request until merged or closed", kf_orq::pr_watch::USO),
    e("ci-watch", "pr", "Watch a PR CI: cancel stuck jobs, classify REAL/FLAKY, stop at --max-iter", kf_orq::ci_watch::USAGE),
    e("herdr", "term", "Drive herdr panes and workspaces", "kf herdr METHOD [JSON]"),
    e("herdr-spike-agent", "term", "Spike agent launcher for herdr", "kf herdr-spike-agent [--session S] [--kind K] [--model M] [--prompt P] [--timeout-ms N] [--dry-run]"),
    e("pane", "term", "Open, list, send to and close panes", kf_orq::pane_cli::USAGE),
    e("term", "term", "Terminal helper commands", "kf term (michi | limpar [--apply] [--sim] | retomar [--slug S] [--sim])"),
    e("term-ls", "term", "List terminal panes", kf_orq::term_ls::USAGE),
    e("kf-painel-hook", "hook", "Hook that tracks the state of the agent panel", "kf kf-painel-hook < event.json"),
    e("painel", "hook", "Set the panel state or record a heartbeat without hooks", kf_painel::USO),
    e("da-stop", "hook", "Stop handling for the deep-acting phase", "kf da-stop --causa C --passo P [--tentativas N] [--proximo X]"),
    e("ask-guard", "hook", "Stop hook that requires a follow-up question; direct args or deprecated stdin event", "kf ask-guard (--message TEXT | --transcript PATH) [--json]"),
    e("ask-loop-block", "hook", "Hook that blocks questions inside loops", "kf ask-loop-block < event.json"),
    e("ask-timeout", "hook", "Hook that applies the default after a question timeout", "kf ask-timeout < event.json"),
    e("perguntar", "michi", "Ask the user a decision in plain text and register it as pending", "kf perguntar --pergunta T --opcao A --opcao B [--recomendada A] [--default A --timeout S] [--multipla] [--auto] [--esperar]"),
    e("resposta", "michi", "Record or read the answer to a pending question", "kf resposta <valor> [--id ID] | --ler [--id ID] | --listar"),
    e("avisos-hook", "hook", "Hook that surfaces pending warnings", "kf avisos-hook [post|stop]"),
    e("inflight", "hook", "Record running Bash commands and report the ones a closed session left unfinished", "kf inflight <record|clear|report> < event.json"),
    e("slow-cmd", "hook", "Hook that flags commands slower than 90 s", "kf slow-cmd < event.json"),
    e("handoff", "loop", "Hand a free conversation over to a new session", kf_vault::cmd::handoff::HELP),
    e("handoff-resume", "loop", "Resume from a pending handoff", "kf handoff-resume"),
    e("loop-handoff", "loop", "Hand a loop over to a new session", kf_vault::cmd::loop_handoff::HELP),
    e("loop-state", "loop", "Read or write the state of a loop", "kf loop-state (set SKILL --fim T [--perm P] [--acao A] [--alvos A] [--acoes A] [--tz TZ]|get SKILL|adotar SKILL|clear SKILL|log SKILL LINE|tentativa SKILL KEY|lock SKILL REPO|unlock SKILL REPO|ativos)"),
    e("amata-ai", "amata", "AMATA AI exam helper", "kf amata-ai [ARGS]"),
    e("amata-cas-lint", "amata", "Lint CAS solver output", "kf amata-cas-lint [--passos] [--estrutura] [--solver] [--legado=N] FILE"),
    e("amata-et", "amata", "AMATA ET step-by-step helper", "kf amata-et [ARGS]"),
    e("amata-pi", "amata", "AMATA PI step-by-step helper", "kf amata-pi [ARGS]"),
    e("amata-sessao", "amata", "AMATA study session helper", kf_vault::cmd::amata_session::USAGE),
];

const GROUPS: &[&str] = &[
    "sp", "michi", "loop", "quality", "vault", "doc", "core", "git", "pr", "term", "design",
    "amata", "hook",
];

pub fn find(name: &str) -> Option<&'static Entry> {
    TABLE.iter().find(|x| x.name == name)
}

pub(crate) fn usage_text(entry: &Entry) -> &'static str {
    let text = entry.usage.trim_end();
    text.strip_prefix("usage: ")
        .or_else(|| text.strip_prefix("uso: "))
        .unwrap_or(text)
}

fn detail(name: &str) -> String {
    match name {
        "handoff" => format!("{}\n", kf_orq::handoff_policy::template_help()),
        _ => String::new(),
    }
}

pub(crate) fn command_help(entry: &Entry) -> String {
    format!(
        "{}\n\nusage: {}\n\n{}help: kf {} --help | -h\n",
        entry.summary,
        usage_text(entry),
        detail(entry.name),
        entry.name
    )
}

pub(crate) fn overview() -> String {
    let mut out = String::from("usage: kf <command> [args]\n       kf <command> --help\n");
    for g in GROUPS {
        out.push_str(&format!("\n{g}:\n"));
        for x in TABLE.iter().filter(|x| x.group == *g) {
            out.push_str(&format!("  {:<20} {}\n", x.name, x.summary));
        }
    }
    out
}

pub(crate) fn wants_help(args: &[String]) -> bool {
    matches!(args.get(1).map(String::as_str), Some("--help" | "-h"))
}

pub(crate) fn wants_overview(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("--help" | "-h" | "help")
    )
}
