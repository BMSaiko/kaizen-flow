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
    e("sp-new", "sp", "Create a Super Prompt in the central SP folder (docs-profile fora-de-escopo applies only when --escopo is non-empty)", "kf sp-new --project P --slug S (--priority P1|P2|P3|P4 | --ficheiros N --horas H) [--modo auto|manual] [--commit|--push|--pr|--merge auto|nunca] [--gate CMD]... [--escopo T] [--fora-de-escopo T] [--decisao T]... [--depends-on SLUG...] [--ui] [--docs [REPO]] [--program S --children a,b] [--substitui SLUG] [--forcar MOTIVO] [--date YYYY-MM-DD] [--root DIR]"),
    e("sp-list", "sp", "List pending Super Prompts grouped by program", "kf sp-list [--root DIR] [--repo DIR] [--json] [--flat] [--all] [--sort KEY]"),
    e("sp-estado", "sp", "Show state, steps and gates of one SP", "kf sp-estado SLUG [--root DIR]"),
    e("sp-resumo", "sp", "Print the approval summary of an SP", "kf sp-resumo SLUG [--project P] [--root DIR]"),
    e("sp-aprovar", "sp", "Record the human approval of a new SP", "kf sp-aprovar SLUG (--rondas N | --verificar)"),
    e("sp-validate", "sp", "Validate the structure of SP files", "kf sp-validate FILE... [--json]"),
    e("sp-validate-hook", "hook", "Deprecated alias: PostToolUse hook that validates an edited SP (reads JSON on stdin); use kf sp-validate", "kf sp-validate-hook < event.json"),
    e("sp-move", "sp", "Move an SP between TODO, Doing and Done", "kf sp-move SLUG [todo|doing|done] [--start] [--next] [--root DIR]"),
    e("sp-reflect", "sp", "Apply a patch and record one Reflect line in the SP (flags recurring causes)", "kf sp-reflect --sp SLUG --fase F --causa C [--patch FILE]"),
    e("sp-fechar", "sp", "Close a finished SP with its proof of done", "kf sp-fechar SLUG [--next]"),
    e("sp-gates", "sp", "Run the gates of an SP and report rc per command", "kf sp-gates SLUG"),
    e("sp-gates-parse", "sp", "Parse the gates of an SP file as JSON", "kf sp-gates-parse FILE"),
    e("sp-forbidden", "sp", "Check a command against the forbidden-command list", "kf sp-forbidden COMMAND"),
    e("sp-execucao", "sp", "Set or read the execution mode of a parent SP", "kf sp-execucao SLUG [sequencial|paralelo]"),
    e("sp-provas", "sp", "List the proofs recorded for an SP", "kf sp-provas SLUG"),
    e("sp-prova", "sp", "Record a proof file for an SP (copies bytes into sp/proofs/)", "kf sp-prova NOME --arquivo ARQUIVO [--project PROJECT] [--root ROOT] [--forcar]"),
    e("sp-report", "sp", "Build the final report of an SP from gates and git", "kf sp-report SLUG"),
    e("retomar", "sp", "Print the last dossier phase and next step of an SP (cold start)", "kf retomar --sp FILE"),
    e("dossier", "sp", "Check, draft or write the per-phase dossier entry of an SP", "kf dossier --sp FILE --fase F [--draft [--passo P] [--gate G] [--dir D] | --write TEXT | --check]"),
    e("sp-journal", "sp", "Record and read SP journal steps (passo, fim, estado, lista, ver, limpar, reconstruir); slug inferred; exemplos: kf sp-journal passo da/p1 | fim | estado", "kf sp-journal (passo FASE/PASSO|fim|estado|lista|ver [-n N]|limpar [--aplicar]|reconstruir) [--slug S] | kf sp-journal skip --fase F --motivo M"),
    e("fase-check", "sp", "List the mandatory michi phases still missing for an SP", "kf fase-check --slug S [--raiz DIR] [--sp FILE]"),
    e("sp-preflight", "sp", "Pre-flight checks before executing an SP", "kf sp-preflight SLUG [--repo DIR] [--json]"),
    e("sp-resume", "sp", "Resume an interrupted SP from its journal and checkpoint", "kf sp-resume SLUG [--painel] [--restart] [--lock|--unlock]"),
    e("sp-tempos", "sp", "Time per phase from the SP journals", "kf sp-tempos [--raiz R] [--json]"),
    e("sp-metricas", "sp", "Metrics over closed SPs and reflects", "kf sp-metricas [--reflect|--excecoes|--reprocessar D]"),
    e("sp-migrate", "sp", "Migrate a project's SPs to the central folder", "kf sp-migrate PROJECT [--apply [--sem-stubs]] [--revert] [--root DIR]"),
    e("sp-arquivar", "sp", "Archive named Done SPs to the vault", "kf sp-arquivar SP [SP...] [--project P] [--root VAULT] [--apply]"),
    e("sp-cobertura-diff", "sp", "Check coverage of the changed lines against a threshold", "kf sp-cobertura-diff --cobertura FILE --limiar PCT [--repo DIR]"),
    e("sp-organize", "sp", "Organize SP folders by project and state", "kf sp-organize [--project P] [--apply] [--root DIR]"),
    e("sp-escalao", "sp", "Classify an SP size and propose a split", "kf sp-escalao --ficheiros N --horas H [--risco baixo|medio|alto]"),
    e("error-log", "vault", "Show or summarise the local script failure log", "kf error-log [--tail N] [--summary]"),
    e("log-resumo", "pr", "Summarise a CI log to the configured window", "kf log-resumo [--file PATH] [--lines N]"),
    e("sp-janela", "sp", "Measure SP window thresholds from handoff history", "kf sp-janela --medir [--handoffs DIR] [--repo DIR] [--gravar]"),
    e("sp-handoff", "loop", "Hand an SP over to a fresh session", "kf sp-handoff SLUG [--spawn]"),
    e("sp-loop", "loop", "Run SPs in sequence until all are Done", "kf sp-loop (start|next|fail|unblock|status|resume|stop|add|check|finish|list|tick-arm|tick-check) [--sps a,b|--program S|--count N] [--id NAME]"),
    e("sp-autor", "sp", "Open a pane that writes or reviews an SP", kf_vault::cmd::sp_author::USAGE),
    e("sp-revisor", "sp", "Independent reviewer for an SP change", kf_vault::cmd::sp_revisor::USAGE),
    e("dr-check", "sp", "Check that a Research Brief has sources", "kf dr-check FILE"),
    e("plan-validate", "sp", "Validate a plan file (phases, Risks, Out of Scope, Cortes) and its gates", "kf plan-validate FILE [--gates]"),
    e("michi-checkpoint", "michi", "Save or restore a work checkpoint", "kf michi-checkpoint (save|restore) --slug S [--repo DIR]"),
    e("michi-handoff-auto", "michi", "Automatic handoff between michi sessions", "kf michi-handoff-auto"),
    e("phase-guard", "hook", "Hook that blocks work out of phase order", "kf phase-guard < event.json"),
    e("sp-close-guard", "hook", "PreToolUse hook that blocks kf sp-fechar while the SP lacks phases, proof, reflect, docs or decisions", "kf sp-close-guard < event.json"),
    e("skill-fase-aviso", "hook", "Hook that warns when a phase skill was not loaded", "kf skill-fase-aviso < event.json"),
    e("skill-cut", "doc", "Measure and cut the size of a skill", "kf skill-cut [PATH]"),
    e("1000x", "quality", "Improvement loop with speed, prune, prop and prove modes", "kf 1000x MODE [--json] [--state-dir DIR]"),
    e("auditar", "quality", "Read-only audit of an SP, PR or vault area", "kf auditar [--repo R] [--modo rapido|normal|total] [--base REF] [--sp SP.md] [--no-baseline | --baseline F] [--criar-sps --project P [--prefixo S]] [--relatorio F]"),
    e("quality", "quality", "Run the quality checks of the repo", "kf quality [--repo DIR] [--base REF] [--diff] [--quiet]"),
    e("quality-ratchet", "quality", "Ratchet the quality baseline so it only improves", "kf quality-ratchet [--repo DIR] [--atualizar] [--strict]"),
    e("ship-proof", "quality", "Fail when a Done SP of a code repo has no merged PR in its Report", "kf ship-proof [--root DIR]"),
    e("ship-testes-guard", "quality", "Fail when the owner's tests were weakened in a diff", "kf ship-testes-guard [--repo DIR]"),
    e("gate", "quality", "Run the full repo gate or mutation-check an SP's gates", "kf gate --full [--repo DIR] | kf gate --mutate SP [--budget S] [--max-mutants N] [--json]"),
    e("test", "quality", "Run the test suites of the repo", "kf test [ARGS]"),
    e("neutralidade", "quality", "Fail when the core names a harness or model", "kf neutralidade [--root DIR] [--write-baseline]"),
    e("parity", "quality", "Check CLAUDE and AGENTS parity", "kf parity [--matrix FILE]"),
    e("context-budget", "vault", "Check the startup context size against the 15 KB limit", "kf context-budget [--hook]"),
    e("context-guard", "hook", "Hook that guards the context window size", "kf context-guard [--limit N | --limite N] [--transcript FILE | --tokens N | --stdin-json | --estimar [--slug S] [--ficheiro FILE]] [--json]"),
    e("open-doc", "vault", "Open a document by name or path", "kf open-doc NAME [--root DIR] [--limit N]"),
    e("doc-list", "doc", "List tracked documents", "kf doc-list [--all] [--root DIR]"),
    e("doc-move", "doc", "Move a document and fix its links", "kf doc-move SRC DST [--root DIR]"),
    e("links-check", "vault", "Report broken wiki links", "kf links-check [--root DIR]"),
    e("link", "vault", "Resolve a wiki link or list backlinks", "kf link NAME"),
    e("health", "vault", "Vault health summary", "kf health [--detalhe]"),
    e("pendentes", "vault", "List pending items of the vault", "kf pendentes"),
    e("notes-hook", "hook", "Hook that updates the daily notes", "kf notes-hook"),
    e("docs-spec", "doc", "List the project docs standard by level or detect the project kind", "kf docs-spec [--json] [--nivel minimo|padrao|completo] | --markdown [--nivel N] | --detect REPO [--json]"),
    e("docs-for", "doc", "List the docs and line ranges to read for a task, SP or paths", "kf docs-for [--repo R] (--task T | --sp S | --paths a,b) [--budget-bytes N] [--json]"),
    e("docs-profile", "doc", "Show gates, hard rules, out-of-scope and the suggested profile of a repo", "kf docs-profile [--repo R] [--json]"),
    e("docs-bench", "doc", "Measure files read before the first edit and compare A/B runs of the docs experiment", "kf docs-bench run TRANSCRIPT --arm A|B --task ID [--repo R] [--gates-first yes|no] [--out FILE] | kf docs-bench compare DIR [--json] [--check]"),
    e("docs-check", "doc", "Check project docs for missing, invalid, broken-link and feature-map drift findings", "kf docs-check [REPO] [--nivel minimo|padrao|completo] [--json] [--changed BASE] [--hook] [--doc ID]"),
    e("init", "core", "Create the SP, DR and DP folders and detect the test command", "kf init [REPO] [--metodo worktree-pr|worktree-merge|direto]"),
    e("doctor", "core", "Check the kaizen install and validate the SPs", "kf doctor [REPO] [--fix]"),
    e("status", "core", "List the SPs of an installed project", "kf status [REPO]"),
    e("demo", "core", "Run the SP cycle end to end in a throwaway repo", "kf demo [--keep]"),
    e("privacy-audit", "core", "Scan a tree for private names, paths, emails and tokens", "kf privacy-audit [DIR]"),
    e("docs-init", "doc", "Create the missing project docs with detected facts and to-confirm placeholders", "kf docs-init [REPO] [--nivel minimo|padrao|completo] [--only id,id] [--lingua en|pt] [--dry-run] [--json]"),
    e("feature-map", "doc", "Validate the feature map (alias of docs-check limited to docs/feature-map.md)", "kf feature-map check [REPO] [--json] [--changed BASE] [--hook]"),
    e("catalog", "vault", "Build or check the catalog of skills and commands", "kf catalog [--check] [--json] [--root DIR]"),
    e("config", "vault", "Read project configuration", "kf config [--project P] [--repo DIR] [--json]"),
    e("selog-clean", "vault", "Remove old session log files", "kf selog-clean [--dir DIR]"),
    e("estado-migrar", "vault", "Copy vault .kaizen/estado to the global state dir", "kf estado-migrar [--dry-run]"),
    e("herdr-panes-check", "term", "Check herdr pane sprawl against the tab limit", "kf herdr-panes-check [--json FILE] [--max N]"),
    e("deploy-commit-hook", "git", "Deploy the commit-msg hook to all vault repos", "kf deploy-commit-hook [--repo R]"),
    e("setup-git-author", "git", "Set the GitHub author identity on vault repos", "kf setup-git-author [--repo R] [--check]"),
    e("engine", "vault", "Edit structured fields of vault files", "kf engine --acao A --file F [--campos C] [--valor V]"),
    e("modelos", "vault", "Show or resolve the model table", "kf modelos [NAME]"),
    e("disco", "vault", "Disk usage and cleanup of agent sessions", "kf disco [--agora] [--path DIR]"),
    e("wait", "vault", "Block until a file, pid, PR checks or command is ready", "kf wait <file|gone|pid|pr|cmd> <target> [--timeout S] [--interval S]"),
    e("bottlenecks", "vault", "Bottleneck report from session transcripts", "kf bottlenecks [--since D] [--json] [--allowlist] [--candidates [--threshold N] [--sps DIR] [--date D]]"),
    e("usage", "vault", "Claude Code usage report", "kf usage [--json]"),
    e("report", "vault", "Usage report by period", "kf report [--json]"),
    e("version", "core", "Print the kf version as JSON", "kf version"),
    e("self-update", "core", "Update the kf binary", "kf self-update"),
    e("hooks", "core", "Install or list the Claude Code hooks", "kf hooks [list|install]"),
    e("release", "core", "Assisted release: semver, changelog and PR", "kf release [--dry-run]"),
    e("tab-title", "core", "Set the terminal tab title", "kf tab-title TEXT"),
    e("sb-worktree", "git", "Manage vault worktrees", "kf sb-worktree (ensure|needs|merge|finish|clean|list) [ARGS]"),
    e("wt-curator", "git", "Review and clean stale worktrees", "kf wt-curator"),
    e("auto-commit", "git", "Stage and commit with an explicit message", "kf auto-commit --repo DIR --message MSG [PATHS...]"),
    e("guard", "git", "Guard against dangerous git operations", "kf guard [--json] [--base REF]"),
    e("push-guard", "hook", "Hook that blocks unsafe pushes", "kf push-guard < event.json"),
    e("secret-scan", "git", "Scan staged changes or a range for secrets", "kf secret-scan [--staged|--range R] [--install]"),
    e("env-scrub", "git", "Scrub secrets from the environment of a command", "kf env-scrub -- CMD..."),
    e("pr-corpo", "pr", "Build the pull request body from the SP", "kf pr-corpo SLUG"),
    e("pr-fechar", "pr", "Close out a pull request", "kf pr-fechar PR"),
    e("pr-watch", "pr", "Watch a pull request until merged or closed", "kf pr-watch PR"),
    e("ci-watch", "pr", "Watch a PR CI: cancel stuck jobs, classify REAL/FLAKY, stop at --max-iter", "kf ci-watch PR [--once] [--merge] [--max-iter N] [--threshold-min N]"),
    e("herdr", "term", "Drive herdr panes and workspaces", "kf herdr SUBCOMMAND [--workspace W] [--label L] [--timeout S]"),
    e("herdr-spike-agent", "term", "Spike agent launcher for herdr", "kf herdr-spike-agent --kind K --prompt P [--dry-run] [--json]"),
    e("pane", "term", "Open, list, send to and close panes", "kf pane [--repo DIR] <open|list|send|title|screen|state|focus|close|current|backend|missing|titles> [args]"),
    e("term", "term", "Terminal helper commands", "kf term SUBCOMMAND"),
    e("term-ls", "term", "List terminal panes", "kf term-ls [--json] [--fila]"),
    e("kf-painel-hook", "hook", "Hook that tracks the state of the agent panel", "kf kf-painel-hook < event.json"),
    e("painel", "hook", "Set the panel state or record a heartbeat without hooks", "kf painel {estado|vivo|parado} [--motivo T] [--slug S] [--root R]"),
    e("da-stop", "hook", "Stop handling for the deep-acting phase", "kf da-stop --causa C --passo P [--tentativas N] [--proximo X]"),
    e("ask-guard", "hook", "Stop hook that requires a follow-up question; direct args or deprecated stdin event", "kf ask-guard (--message TEXT | --transcript PATH) [--json]"),
    e("ask-loop-block", "hook", "Hook that blocks questions inside loops", "kf ask-loop-block < event.json"),
    e("ask-timeout", "hook", "Hook that applies the default after a question timeout", "kf ask-timeout < event.json"),
    e("perguntar", "michi", "Ask the user a decision in plain text and register it as pending", "kf perguntar --pergunta T --opcao A --opcao B [--recomendada A] [--default A --timeout S] [--multipla] [--auto] [--esperar]"),
    e("resposta", "michi", "Record or read the answer to a pending question", "kf resposta <valor> [--id ID] | --ler [--id ID] | --listar"),
    e("avisos-hook", "hook", "Hook that surfaces pending warnings", "kf avisos-hook"),
    e("inflight", "hook", "Record running Bash commands and report the ones a closed session left unfinished", "kf inflight <record|clear|report> < event.json"),
    e("slow-cmd", "hook", "Hook that flags commands slower than 90 s", "kf slow-cmd < event.json"),
    e("handoff", "loop", "Hand a free conversation over to a new session", "kf handoff"),
    e("handoff-resume", "loop", "Resume from a pending handoff", "kf handoff-resume"),
    e("loop-handoff", "loop", "Hand a loop over to a new session", "kf loop-handoff --loop NAME"),
    e("loop-state", "loop", "Read or write the state of a loop", "kf loop-state SUBCOMMAND"),
    e("ds-init", "design", "Create a design system for a UI project", "kf ds-init [DIR]"),
    e("ds-validate", "design", "Validate DESIGN.md and tokens", "kf ds-validate [DIR]"),
    e("ds-lint", "design", "Lint design tokens (contrast, spacing)", "kf ds-lint [DIR]"),
    e("ds-export", "design", "Export tokens to CSS and Tailwind", "kf ds-export [DIR]"),
    e("ds-verify", "design", "Verify the exported tokens match the source", "kf ds-verify [DIR]"),
    e("amata-ai", "amata", "AMATA AI exam helper", "kf amata-ai [ARGS]"),
    e("amata-cas-lint", "amata", "Lint CAS solver output", "kf amata-cas-lint [ARGS]"),
    e("amata-et", "amata", "AMATA ET step-by-step helper", "kf amata-et [ARGS]"),
    e("amata-pi", "amata", "AMATA PI step-by-step helper", "kf amata-pi [ARGS]"),
    e("amata-sessao", "amata", "AMATA study session helper", "kf amata-sessao [ARGS]"),
];

const GROUPS: &[&str] = &[
    "sp", "michi", "loop", "quality", "vault", "doc", "core", "git", "pr", "term", "design",
    "amata", "hook",
];

pub fn find(name: &str) -> Option<&'static Entry> {
    TABLE.iter().find(|x| x.name == name)
}

pub(crate) fn command_help(entry: &Entry) -> String {
    format!(
        "{}\n\nusage: {}\n\nhelp: kf {} --help | -h\n",
        entry.summary, entry.usage, entry.name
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
