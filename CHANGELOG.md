# Changelog

Todas as alterações relevantes deste projeto ficam aqui.
Formato: [Keep a Changelog](https://keepachangelog.com/pt-PT/1.1.0/); versões: [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Fixed (privacy audit)

- `kf privacy-audit` no longer reports addresses on the reserved domains `.test`, `.invalid`, `.localhost` and `.example` (RFC 2606) as personal emails.

### Added (bug rules)

- `kf rule prove <commit>` checks that a rule fails on the code before a fix and passes after it.
- With a `rules` key in `kaizen.config.json`, `kf gate --full` refuses a `fix` commit without a proven `Rule:` line or a `Rule: none (<reason>)` waiver.

### Fixed (gaps found by the 2027-01-01 analysis)

- A repo without `ramo_principal` uses its own default branch (`master` or `main`).
- `kf sb-worktree ensure sb-x` in the vault no longer creates `sb-sb-x`.

### Added (comment check)

- `kf guard diff --comments` rejects comments added since the base; `kf init --lints` adds it to new gates.

### Changed (the local gate runs nextest)

- The full gate and `kf release` run `cargo nextest run`, the same command as CI; the empty doctest step left the CI.
- Three `kf-sp` tests no longer scan the real SP folder.

### Changed (cook decides the simplest complete and correct option)

- `cook` applies to any area and states one decision rule.
- The `context-budget` case left the corpus: it read the live skill descriptions, so any wording change broke the diff.

### Fixed (PR body proofs)

- `kf pr-corpo` draws the mermaid diagram once and leaves out images it has no URL for, instead of broken links.

### Fixed (sp-new says where it writes)

- `kf sp-new` refuses a `--root` that does not exist and warns when the SP is written outside it (`--root` only drives the checks; use `KF_SP_ROOT` to rehearse).

### Changed (proofs show what was built)

- SPs dated 2026-12-30 or later: a diff with visual files needs an `after` screenshot even without `ui: sim`; other diffs need a `mermaid` diagram under `## Prova`, which also goes into the PR body. The folder chart `diagrama.svg` is gone.

### Fixed (worktree names are fully checked)

- `kf sb-worktree` rejects invalid characters in names that start with a letter, and no longer panics on an empty name.

### Fixed (curator removes long orphan branches)

- `kf wt-curator` deletes merged `agent/*` branches longer than 31 characters instead of failing every run.

### Fixed (gate commands inherit the SP slug)

- `kf gate --full` no longer passes `KF_SLUG` to the gate commands, so choosing the SP cannot change a test result.

### Changed (cuts gate asks the first three steps)

- SPs dated 2026-12-31 or later must answer `requisitos:` (with owner), `eliminado:` and `simplificado:` in `## Cortes`; `nenhum: <reason>` is accepted.
- `kf sp-new` writes the three empty labels; older SPs, `origem:` and `kind: program` keep the old rule.

### Changed (analysis goes straight to the Super Prompt)

- `analise` measures each finding, filters it through the five steps and hands the chosen ones to `super-prompt` as an in-conversation seed.
- `super-prompt` starts at `grill-me`; it no longer runs brainstorm or SWOT. The `brainstorm` skill is standalone only.

### Fixed (leftovers after a skill is removed)

- `kf link --apply` also removes unmodified rendered copies, links that reach the core through a symlinked path, and the folders they leave empty.

### Removed (five skills and `kf dr-check`)

- The skills `dr`, `otimizar`, `1000x`, `release` and `loop-handoff` are gone; `kf 1000x`, `kf release` and `kf loop-handoff` stay, and `sp-loop` documents the session hand-over itself.
- `kf dr-check` is gone. `preparar` now asks for the `dp` skill, which does its own short research; old journals with a `dr` step stay valid.

### Fixed (phase warning inside a heredoc)

- The phase skill warning ignores text inside heredoc bodies.

### Changed (autonomous merge docs)

- `michi-modo-auto.md` and `docs/config.md` say that `merge: auto` in an SP does not merge in a repo without the `worktree-pr` method and `pr_merge: auto-se-verde`.

### Changed (faster CI)

- `ci.yml` runs two jobs, `tests` (nextest and doctests) and `checks` (fmt, clippy on all targets and the gates), on a development build; only the release compiles with LTO.
- The release runs `cargo test` before publishing.
- `kf quality` drops the `testes` stage, which ran zero tests, and the `kf-testrun` crate is gone.

### Fixed (reopening an SP author pane)

- `kf sp-autor` can open a new pane for an SP whose previous pane already finished, instead of failing with `transição inválida: done → a-correr`.

### Added (scenario round in grill-me)

- `grill-me` proposes use cases, edge cases, errors and requirements with a recommendation; the user only accepts or rejects them.

### Fixed (report heading)

- `kf next` and the close checks read the PR URL from the `## Report` heading, not from a mention of it earlier in the story.

### Fixed (sp-loop over repos without `kaizen.config.json`)

- `kf sp-loop` keeps its state in the global folder from any directory; a loop that only exists in the local `.kaizen/estado` is still found.
- `kf sp-fechar` and `kf next` print `kf sp-fechar <slug> --auto-evidencia` for a merged PR in a repo without `worktree-pr`, and `kf ci-watch` names it on an already merged PR.
- `--auto-evidencia` now clears the `fechar` phase even when the close stops at a later check.
- `kf painel vivo` returns 0 for a story without a panel queue entry.
- `kf handoff`, `kf loop-handoff` and `kf sp-handoff --write` follow a story named in `Ler` by its old `TODO/`, `Doing/` or `Done/` path.

### Changed (handoff validation)

- Handoffs and story progress have no line limit; the 2000 characters and 5 files in `Ler` stay.
- `kf handoff --write`, `kf loop-handoff` and `kf sp-handoff --write` report every body problem in one refusal.
- The `dp` skill limits each phase to one domain, ending with a green gate and a commit.

### Removed (independent review and journal commands) — breaking

- `kf pr-corpo --review` / `--sem-review` and `kf pr-fechar --review-estado`: pass the `kf auditar ciclo` state with `--veredicto`, optional; a verdict that is not APROVADO still blocks.
- The `review` phase name and the `review` profile phase.
- `kf sp-journal inicio` (use `passo`) and `reconstruir` (`estado` recovers corrupt state by itself); `hold` left the help. `skip` of the optional `preparar` phase records nothing.

### Removed (terminal and migration commands)

- `kf term`, `kf term-ls`, `kf michi-handoff-auto` and `kf sp-migrate`. `kf pane` and `kf herdr` stay.

### Removed (unused commands)

- `kf sp-cobertura-diff` and the `cobertura-diff` quality stage, `kf herdr-spike-agent`, `kf skill-cut`, `kf estado-migrar` and `kf parity --py`.

### Removed (docs router)

- `kf docs-for`, `kf docs-profile`, `kf docs-bench` and `kf sp-new --docs`: the A/B experiment missed its goal (`docs/provas/project-docs.md`).

### Added

- `riskPaths`: a PR that changes a listed path is merged only after the user approves it in the session; `kf pr-fechar` and `gh pr merge` are both covered.
- Closing a `kaizen-flow` story with `kf sp-fechar` updates the main checkout and installs the new `kf`.

### Fixed

- Handoffs send `/clear` to Claude Code instead of `/new`, so they also work from the phone client; pi and codex still get `/new`.
- Handoff no longer types into a pane that is still busy on a narrow screen: the herdr agent status and the dialog footer count as busy, and a wait that times out is an error instead of "free".
- `kf sp-loop check` no longer hangs when stdin is left open and silent.
- Plans kept in the vault named by `reportsRoot` are now found when working in another repo.

### Removed (independent review)

- `kf sp-revisor`, the `review` config key and the `verificar/review` step. Verifying closes on the gates; a `kf auditar ciclo` verdict that is not APROVADO still blocks the PR.

### Added
- Skill `/dogfood`: does a real task with what was built and fixes what is hard to use. It runs after `/verify` in the michi verify phase.
- Skill `/verify`: builds the project, uses the change as a user would and tries to break it in an isolated folder. The michi verify phase runs it after the gates when behaviour changes.
- `kf perf` measures the read-only commands with `hyperfine`, ranks them by real usage, checks byte-identical output between two binaries and guards against slowdowns on this machine (`docs/perf.md`).
- `kaizen.config.json` accepts `"review": false` to drop the independent review in a repo.
- `kf closeout [--repo DIR]...` checks the end of a session without changing anything: git state, open PRs and CI, SPs in Doing, worktrees, agent branches, stashes and `COMMIT_*.md` files, listed as done, pending, needs decision or not checked.
- `kf eval --ativacao [skill]` runs fixed phrases from `casos/ativacao.toml` against the repository skills in an isolated folder and reports which skill each phrase opens, with hits per skill; it exits 1 below the threshold.
- `kf handoff --stats [--days N]`: tool calls, reads and context spent by resumed sessions before their first change.
- Skill `/otimizar <repo> <end time>`: one loop that improves and cleans a repo with before/after measurements, one commit per change and one pull request. A short profile per repo sets the base branch, gate, targets and what must not be touched.
- `kf next [SP] [--json]`: reads an SP, its journal, worktree and pull request and says the one command that comes next, its phase and why. It never writes.
- `kf push-guard` and `kf guard check` end every refusal with `Próximo: <command>`.
- `kf push-guard` in Claude Code adds `|| exit 1` to a `cd` followed by `;` or a new line before a commit, instead of refusing.
- `kf neutralidade`: fails when the core names a harness or model outside the adapter files listed in `neutrality.json`; older mentions are frozen in a per-file baseline that may not grow. Runs in the CI `rust` job.
- `kf parity --matrix`: fails when a flow in `docs/pi-paridade.md` is missing because of hooks.
- Null harness test: a full SP cycle and a cold resume through `kf` only, with the same results under simulated claude and pi adapters.

### Changed
- `kf link` names the files it changed, says when the vault is up to date, tells what to do with a diverged file and refuses `--core` or `--vault` without a value.
- Dates and times use `jiff` instead of the unmaintained `chrono` (RUSTSEC-2026-0543). A leap second (`:60`) is now read as `:59`.
- `kf sp-loop` claims are created atomically and carry a heartbeat: a claim expires when its owner is no longer active or the heartbeat is older than `KF_CLAIM_TTL` (default 3600 s), and `kf sp-loop wait` refreshes it.
- `kf wt-curator` and `kf health` are faster: they look for the SP of a worktree only in tracked files, after the dirty check has already ruled out untracked ones.
- `kf bottlenecks` keeps a per-session cache in `~/.cache/kf` and reparses only new or changed transcripts; a new `kf` binary starts from an empty cache.
- The `dp` skill plans call-site migrations in small phases that each end green and committed, and searches usages before removing an unlisted helper.
- The `da` skill splits the remaining work into green waves when resuming or starting a large phase: each ends with checks passing and a commit (push when the story allows), and handoffs happen only between waves.
- The full gate of this repo runs the checks that only CI ran (privacy audit, neutrality, 1000x prop, prove and corpus diff, `kf quality`), so they fail before the push.
- A test that creates a second `CentralRoot` while the first is alive now panics with a message instead of deadlocking.
- `/kf-ship` ends with a cleanup step after the merge: it removes the worktree of the merged PR, then lists other worktrees and pending `COMMIT_*.md` files and asks before touching them.
- `kf handoff --help` lists every mode and flag plus a body ready to copy, and a refused body shows the same template.
- `kf <command> --help` shows the options each command really accepts; about 70 entries were incomplete or listed options that do not exist. Usage errors name the `kf` command instead of retired Python scripts.
- `kf ci-watch --repo OWNER/REPO` reads `flakes.toml` from the checkout; it was looked up in a folder that never exists, so known flakes counted as real failures.
- A new session only resumes the handoff written in its own pane, with the text already in context; handoffs from other panes are named, not ordered.
- `Ler` in a handoff is refused when a file or its lines do not exist.
- Every handoff follows one policy: at most 15 lines with objective, next step, up to 5 files to read, facts and open points. Finished work, copied sections and an empty next step are refused, and the new session is told to run the next step without exploring the repo.
- After one session without progress a handoff needs a smaller next step and the facts found; after two in a row `--launch` refuses (`--allow-stalled` overrides).
- `kf handoff --precompact` fills the handoff from the story journal and worktree, and writes nothing when there is nothing to pass on. `kf pendentes` lists only handoff files.
- Local model limits move from `pi.contexto_efetivo`, `pi.handoff` and `pi.aviso` to one `local_limits` section (`context`, `handoff`, `warn`) in `modelos.json`, shared by pi and Claude Code; the old keys still work when the section is absent. With `KF_LOCAL=1` the `kf context-guard` hook hands off at the local limit (200000) instead of 300000.
- `kf modelos sync` and `kf sp-handoff --nivel` write the Claude Code alias (`opus`) instead of the full model id, so a session on a local server can map it to its own model.
- The pi profile uses the full 262144-token context of the two-GPU server, with the mandatory handoff at 200000 tokens (was 150000 and 100000), and the new kz-basalt model names (`vision-tensor-int8-262k`).
- `kf sp-metricas` is faster: a shared work queue for the transcript scan and only lines that can name a story are parsed (about 1.8s to 1.0s on 1442 files).
- Finding stories from a repository skips `node_modules`, `.git` and cargo build folders (`kf next` 325ms to 52ms in this repo).
- `kf ship-proof` asks GitHub about up to eight stories at a time (about 20s to 3s here), same report in the same order.
- `kf` internals: duplicated helpers shared, redundant clones and unused code removed.
- The `sp-move` and metrics tests no longer read the real transcripts, and the `kf` integration tests keep their errors out of the user error log.
- `kf sp-new` creates every story in full auto: commit, push, PR and merge `auto` in every project. `destinos` in `kaizen.config.json` still restricts merge, now also for atlas and foodlister, and explicit flags win. Existing stories do not change.
- `kf sp-revisor` without `--base` reviews against the main branch of the repo in `--cwd` instead of always `master`; with no main branch it exits 2 and asks for `--base`.
- The pi profile in `modelos.json` uses the `kz-basalt` provider and keeps only the two Qwen4 local models; the `kf-*` local aliases and the `locais` profiles are gone from the shipped config.
- `kf gate --full` compares with the local base branch in a repo without an `origin` remote, instead of failing on the fetch.
- The `michi` skill only tells the agent to run `kf next`; the phases and rules moved to `references/michi-ciclo.md`.
- `kf sp-preflight` suggests new worktrees in the shared `code-wt` folder instead of next to the checkout.
- `kf context-guard`: the ceiling with an active `sp-loop` goes from 115K to 150K (warning at 135K); other loops stay at 115K.
- `kf sp-revisor` runs the review in a read-only `claude -p` process (`claude-opus-5-6`, effort `medium`, no fallback) at every level and waits for it. Findings are saved only when the output ends with a verdict that matches them; a missing program, a failed exit, a timeout (rc 3) or a bad output leaves no findings file.

### Removed
- `core/scripts/wez-layouts/`: layouts for `kf wez`, which no longer exists. No code read them.
- **Breaking:** SP tiers no longer change the mandatory phases: every SP needs `fazer`, `verificar` and `ship`; `escalao:` is ignored and no longer written. A dp plan file is no longer required; new SPs list their cuts in `## Cortes`.
- **Breaking:** `kf dossier`, `kf retomar` and the `--sem-dossier` flag of `kf sp-journal` and `kf fase-check`. The `## Dossier` section of an SP is no longer read.
- **Breaking:** `kf ask-timeout`, `kf perguntar --timeout` and `ASK_TIMEOUT_S`. A question is never answered by a timeout. Remove any `kf ask-timeout` hook from your settings before updating `kf`.
- `kf sp-revisor --inline`, `--esperar` and `--backend`: there is no reviewer pane any more. `--achados` is now required.

### Fixed
- `kf privacy-audit` no longer reports SSH remotes (`git@host:org/repo`, `ssh://git@host/...`) as emails.
- `kf self-update` rejects an empty or flag-like `--repo` value with the usage line.
- Claim locks are written before they appear, so two sessions can no longer take over the same stale lock.
- `kf self-update --repo` accepts a relative path; it used to look for `rust/rust/kf`.
- `kf sp-organize` no longer appends the date a second time to SPs whose slug already ends in one.
- `kf closeout` treats a branch as merged when a merged PR has the same head commit, even after the trunk has moved on.
- `kf auditar` no longer reports invalid JSON or `../` paths inside `fixtures` folders, nor `../` inside `include_str!`, `include_bytes!` and Rust `#[cfg(test)]` modules. Secrets are still checked everywhere.
- A config file that cannot be read is now an error; only a missing file counts as no config. The `super-prompt` skill no longer passes the removed `--timeout`.
- `kf sb-worktree` keeps symlinked paths instead of resolving them.
- `kf privacy-audit` no longer reads TOML tables in `Cargo.lock` as wikilinks.
- `kf guard` no longer flags `set` flags, `env` method calls or path substitutions.
- `kf` no longer prints a deprecation notice that points to `sb`.
- `kf docs-init --help` lists `--design`; the unused `core/scripts/wez-layouts/` folder of the removed `kf wez` is gone.
- `kf health` no longer reports `kf sp-loop check`, `kf handoff --precompact` or a `kf` call inside `$(...)` as hooks without an rc test.
- `kf perf schedule` writes the vault and the folder of `hyperfine` into the service; without them the scheduled guard failed under systemd.
- `sp-close-guard` no longer tells the agent to ask before using a waiver: asking never unblocked it. It says the user has to run the command.
- `kf pendentes` reads SPs in Doing from the central SP folder; it looked in the old vault folder and reported none.
- `kf gate --full` no longer suggests `kf link --apply` when the skill mirror is behind: in this repo it replaced the files with symlinks.
- The missing dp plan error now names the central plan folder too.
- `docs/feature-map.md` no longer lists two removed test paths.
- The `kf next` cycle test no longer fails when Git runs background maintenance in the test remote.
- `kf sp-journal` run from a subfolder writes at the repo root instead of leaving a `.kaizen/` there.
- Gate results recorded at the same time by several processes no longer overwrite each other in the cache.
- A pane opened in a new herdr workspace starts in the requested worktree, not in the main checkout.
- `kf sp-fechar` run from the kaizen-flow clone or one of its worktrees no longer treats that repo as a vault with every core file pending.
- `kf-bench.sh` records `kf <command>` whatever `KF_BIN` is, and `check` fails when a command has no baseline instead of skipping it.
- The branch guard catches `git checkout -qb`, `-qB` and `--create=<name>` in the main checkout.
- worktree-guard resolves `$HOME` and `$PWD` instead of judging the session directory.
- The plan check finds the plan of a central SP in `<sps>/<project>/plans/`.

## [0.5.0] - 2026-12-22

### Added
- `bitter-lesson` skill: audits any project for what gains value with better models, what is scaffolding to test by ablation and what is broken (`--fix` repairs only the broken part).

### Changed
- `reflect` turns a gap into a test or gate first; a prose rule is the last resort and states when to remove it.

### Fixed
- Story costs ignore single-word slugs: a row such as `design` claimed every message that used the word, so `kf sp-metricas --reprocessar` wrote large invented costs.
- Closing a story stored in the central folder records its metrics: they were silently dropped because the report folder was looked up above the story file. Rows go to `reportsRoot` (data folder `kaizen.config.json`), else `reports/sp-metricas.md` in the data folder.
- `kf 1000x corpus record --help` prints the usage instead of overwriting the baseline.
- Docs, skills and the README no longer call a `kaizen` binary that does not exist; the README states the real context limit and drops the unproven falling cost claim.
- The `sp-loop` and `loop-handoff` skills ship in `core/skills`: they existed only in the vault, so the session opened by `kf loop-handoff` outside it answered `Unknown command: /sp-loop` and the loop stopped.
- `kf sp-loop start --program`: children run in the order listed in the parent's `children:` (dependencies first) instead of by priority and date; a program whose children are all Done can be started to close the parent; listed children without an SP file are warned about. `kf sp-fechar --next` and its `PRÓXIMO FILHO` hint follow the same order.
- `kf link --home` no longer installs `design-system` in `~/.claude/skills` and removes the links it left there: design skills belong to the project repo. The source stays in `core/`.
- `kf pr-corpo --sem-review` no longer lets a rejected review through: with `--review` and a verdict other than `APROVADO` it is rc 2. The `pr-fase` skill documents the flag for `sp-loop`.
- Story metrics are real: `kf sp-metricas` takes cost from the Claude transcripts (it was always 0.00) and shows `n/d` when there are none; every `kf sp-gates` and `kf sp-fechar` gate run is counted in `gates_tentativas` until the first green; `kf sp-tempos` without `--raiz` reads the central journals as well as the local ones; `--reflect` accepts a slug with a date. New `--reprocessar <date>` rewrites older rows. `kf usage` no longer deduplicates records in quadratic time and reads transcripts in parallel.
- `kf ci-watch` and `kf pr-watch` (also used by `kf pr-close`): an empty check list counts as pending for the first 3 minutes instead of ready, so a PR opened seconds ago is not reported green, nor merged with `--merge`, before its checks register. Repos without CI still become ready after that.
- `kf guard`: `gh pr merge` checks the CI of the PR and repo named in the command (number, URL or branch, `-R/--repo`, `cd`, simple variables) instead of the current branch of the session's project, accepts `NEUTRAL` checks, and blocks when the directory cannot be resolved. `kf-guard.log` records why a command was blocked (`existing-block:<code>`), in enforce mode too. `indirect-read` ignores literal backticks and `$` in single quotes, quoted text in heredocs, comments and plain arithmetic `$((...))`.

### Changed
- michi runs in auto unless the SP sets `modo: manual`: an SP without `modo:` counts as auto in `kf sp-estado`, `kf sp-aprovar` (gates required) and `kf sp-fechar --auto-evidencia`. A parent SP without `execucao:` is `sequencial`; nobody is asked.
- `kf sp-fechar` no longer reruns the gates when the PR in `## Report` is merged with every check green, each gate command is a step of a pull-request workflow, and the story worktree has nothing outside the PR. In any other case the gates run as before.
- michi goes from 12 to 5 phases: `entender`, `plano`, `fazer`, `verificar`, `ship`. The SP field `escalao` (`pequena`, `media`, `grande`; written by `kf sp-new` and `kf sp-escalao`, only goes up) decides which ones `kf fase-check` and `kf sp-fechar` require; `media` and `grande` also need an independent review. Old phase names in journals still count. Without `escalao`, `michi_modelo: simples` means `pequena` and the rest `grande`.
- Dossier and per-phase Reflect no longer block `kf sp-journal fim`, `kf fase-check` or `kf sp-handoff`; one Reflect line is still required to close.
- **Breaking:** `kf sp-fechar --sem-fases` takes a reason, recorded in `## Dispensa de fases` and counted by `kf sp-metricas --excecoes`.
- `kf sp-resumo` works without `--root`.
- `kf context-guard`: default limit 115K -> 300K (warning at 285K), since the current models have a 1M window; with an active loop the ceiling stays at 115K. `KF_CONTEXT_LIMIT`/`CLAUDE_CONTEXT_LIMIT` still override it. Removed the forced handoff when `/michi` starts at 40K or more, together with `CLAUDE_MICHI_START_LIMIT`.
- `kf sp-fechar` (SP `kaizenflow-gates-do-repo-abordado-2026-12-15`): an SP without `gates:` derives them from the repo it targets (`detect_gates`), relative gate `cwd` values resolve against that repo, and Rust workspaces get `cargo test`/`cargo clippy --manifest-path rust/Cargo.toml` (or the root manifest); no vault gates run for a code-repo SP. Tests in `kf-sp` (`sp_gates`) and `kf-orq/tests/sp_close.rs`.
- Performance (SP `kaizenflow-optimizar-10x-2026-12-17`): `kf sp-list` 24.3 -> 13.3 ms (1.83x vs baseline, hyperfine min): the git toplevel is found by walking up to `.git` instead of spawning `git rev-parse`, and `prune_orphans` runs at most once per 300 s (marker `.pruned` in the cache dir). 10x is blocked by the floor: `/bin/true` 0.65 ms plus the ~880-file `listing_hash` walk (>= 3.5 ms); `kf version` and `kf help` are 1.8x and 2.2x the OS floor, startup-dominated. New ratchet `core/scripts/kf-bench.sh [run|save|check]` with `kf-bench-baseline.json` (limit 1.10 on minimums). `kf 1000x corpus` now runs hermetically (temp `KF_SP_ROOT` and `XDG_CACHE_HOME`), defaults `--bin` to the current executable and `--spec`/`--baseline`/`--out` to the repo corpus, and its baseline is refreshed. Typed fixes for 5 known `tsc` errors in test helpers.

### Added
- `kf gate --mutate`: the scratch copy directory is now unique per call (atomic counter), fixing a race that made the `kf-guard` mutate tests fail on CI when run in parallel.
- `kf sp-reflect --sp S --fase F --causa C [--patch FILE]` (SP `kaizen-flow-reflect-automatico-2026-12-20`): per-phase Reflect applies the patch (`git apply`, only in an `agent/*` worktree) and records a single line in `## Reflect`; a cause seen twice without a patch is flagged `recorrente 2x`. Skill `reflect` and `docs/commands.md` updated; tests in `kf-orq` (`sp_reflect`).
- `kf sp-handoff` 10x (SP `kaizenflow-sp-handoff-10x-2026-12-20`): `--write` refuses a body without `Fase:`, `Próximo passo:` and `Jobs em fundo:` and warns (stderr, rc 0) about a dirty worktree, unpushed commits or a branch different from the worktree's (`--estrito` makes them errors); `--launch` leaves a pending marker and the new session confirms with `kf sp-handoff --ack <sp>` (called by michi step 0), no ack in 60 s alerts (stderr, log, `notify-send`); `kf sp-estado` shows `⚠ progresso desatualizado` when `Ficheiros tocados` misses changed files; the pi resume prompt inlines `Fase` and `Próximo passo`; templates for claude and pi reuse `kf dossier --draft` and a parity test keeps them aligned. Module `kf-vault::sp_ack`.
- Per-phase dossier (SP `kaizenflow-dossier-por-fase-2026-12-20`): `kf dossier --sp FILE --fase F [--draft | --write TEXT | --check]` keeps a `## Dossier` section in the SP with one entry per phase (Feito, Decisões, Provas, Ficheiros, Próximo passo); `--draft` builds an entry from journal steps, `git diff` and gates; `kf retomar --sp FILE` prints the last phase and its next step for a cold start; `kf fase-check --sp FILE` fails when a required phase has no complete entry, `--sem-dossier` is the exception. Module `kf-orq::dossier`, 11 unit tests.
- `kf sp-fechar` (SP `kaizen-flow-sp-fechar-exige-reflect-resolvido-2026-12-20`): refuses (rc 1) to close an SP whose `## Reflect` has unresolved lines (patch por aplicar, pendente, sem destino) and lists them; `--sem-reflect` closes anyway and records the lines under `## Dispensa de reflect`.
- `kf sp-new --docs [REPO]` (crate `kf-sp`): preenche o frontmatter (`docs:`, `gates:`, `restricoes:`, `perfil:`) a partir de `kf docs-for`/`kf docs-profile` e pré-preenche a §2 Context com a linha do feature map e as ADRs aplicáveis; `parse_list` respeita aspas (itens com `,` ou `:` fazem round-trip), dedup ordenado, `--docs REPO` valida o directório (rc 2 se inválido). `kf sp-validate` avisa (nunca muda rc) quando um SP de projeto nível ≥ padrao não tem `docs:` nem linha do feature map na §6 — só quando o repo tem docs. Skills `dr`/`super-prompt`/`dp`/`michi`/`reflect` passam a usar `kf docs-for`, `kf docs-profile` e `kf docs-check` (pré-voo do michi corre `docs-check --json` como aviso e propõe `docs-init`; fase 2 usa `docs-for`; `reflect final` corre `docs-check --changed` e encaminha deriva como quickfix); falha de `kf docs-*` nunca bloqueia a skill. Teste de contrato (`rust/kf-sp/tests/docs_contract.rs`) compara SP gerado com e sem docs; testes `sp_new_docs.rs` e `sp_validate_docs.rs`. SP `kaizenflow-docs-skills-2026-12-16`.
- `kf docs-init` cria `docs/DESIGN.md` (design UX/UI: Principles, Design system, Components, Accessibility) quando deteta UI frontend (react, vue, svelte, @angular/core, next, nuxt ou gatsby em `package.json`, fact `ui`) ou com `--design`; fact `design_docs` lista os docs de design existentes e o template referencia-os na secção Design system; `kf docs-check` valida as secções obrigatórias de DESIGN.md (quando `ui`, ficheiro existe ou `--doc design`); nunca sobrescreve ficheiro existente; template en/pt com placeholders `to confirm`, passa `empty_facts_invent_nothing`. SP `kaizenflow-docs-design-2026-12-17`.
- Docs verification wired into the local gate, CI and PR (SP `kaizenflow-docs-gate-ci-2026-12-16`): `kaizen.config.json` gains `gate.docs` (opt-in) — `kf gate --full` appends a `kf docs-check` step when `docs.nivel` is at least `padrao`, propagating its rc; `kf docs-init` generates `.github/workflows/ci.yml` per project kind (rust: fmt/clippy/test, plus cargo audit and cargo deny at `completo`; node: lint/test/build; python: ruff/pytest; java: mvn test; other: minimal), with pinned toolchains, read-only permissions and a `kf docs-check` step that only runs when `kf` exists on the runner, and `.github/pull_request_template.md` gains the To do and Checklist sections; `kf pr-corpo` adds a `Docs-check: ...` line (from `docs-check --changed <base> --json`) to the Proof section, pending without failing; `kf docs-check` at `completo` with `--changed` warns (`dep-no-adr`) about new dependencies in `Cargo.toml`/`package.json`/`pyproject.toml` that no ADR mentions; existing CI files are never overwritten; minimo receives no CI. Tests: `kf-guard/tests/gate_docs.rs`, `kf-pr/tests/docs_check.rs`, `kf-projdocs/tests/drift_sim.rs` (simulated PR drift fails `completo`, warns at `padrao`; new dep without ADR warns only at `completo`).
- `kf docs-init [repo] [--nivel minimo|padrao|completo] [--only id,id] [--lingua en|pt] [--dry-run] [--json]` (crate `kf-projdocs`, módulos `gen`, `facts`, `templates`): cria só as docs em falta do nível, preenchidas com factos detetados do repo (gates de `kaizen.config.json` e convenções, módulos de topo, ficheiros de teste, histórico git) e `a confirmar` no resto; nunca sobrescreve ficheiro existente, sem `--force`; guarda de worktree recusa o checkout principal quando `desenvolvimento.metodo=worktree-pr`; `protectedFiles` nunca são sobrescritos; segunda execução idempotente (hash igual); `--dry-run` imprime o plano sem escrever; teste anti-invenção varre os modelos; 82/82 em kf-projdocs. SP `kaizenflow-docs-gen-2026-12-16`.
- `core/pi/extensions/kf-hooks.ts`: bridge that makes the kaizen-flow hooks run on pi. It reads `~/.claude/settings.json` and the project's `.claude/settings.json` and runs the real commands with the Claude payload on pi's `tool_call` (block), `tool_result`, `agent_before_settle` (Stop, max 3 rounds), `session_start` and `session_before_compact`; before it, a `git push --force` run through pi with `KF_GUARD=enforce` executed because no hook ran. Skips hooks that depend on `AskUserQuestion`, panes or herdr. 13 tests in `tests/pi-kf-hooks.test.js` and a live proof with a free OpenRouter model (the vault's `worktree-guard.js` blocked a `write` on pi).
- Phase enforcement at command level (harness-agnostic, no hooks): `kf sp-journal skip --slug S --fase F --motivo M` records an explicit `skip` event (`--motivo` required, `--passo` optional and defaults to the phase); `kf sp-journal inicio` refuses a canonical phase when an earlier required phase lacks `fim` or `skip` (free-form phases exempt, `--commit-dir` shares sp-fechar's journal resolution); new `kf fase-check --slug S` lists required phases still missing (rc 0 when all done/skipped, rc≠0 otherwise, rc 2 on invalid slug); `kf sp-fechar` now requires every phase done or skipped unless `--sem-fases` is passed; `commit` is excluded from `required_for` because sp-fechar generates the COMMIT_*.md itself; michi level `simples` requires the reduced set (no dr/grill), `default|complexo|critico` the full sequence; `.auditar-baseline.json` keys no longer embed line numbers. SP `kaizenflow-enforcamento-nucleo-harness-2026-12-16`.
- `core/skills/reflect/` e `core/skills/report/` (SKILL.md + `references/`) e `core/commands/commit-msg.md` e `core/commands/commit.md`: portados do vault (fases 10-12 do michi — reflect, report, mensagem de commit e commit); `kaizen init` passa a instalá-los em todos os harnesses; dependências só-do-vault (`sb reflect-gaps`, `sb commit-check`, playbook git-workflow) com formulação condicional («no vault…», «noutro projeto…», padrão de `core/commands/sp-list.md`); `VAULT_SKILLS` de `tests/core-consistency.test.js` esvaziado e `push` passa a `HARNESS`; teste novo em `tests/adapters.test.js` fixa a instalação nos 5 harnesses (gemini converte comandos em `.toml`, o teste aceita `.md`/`.toml`); `docs/agent-commands.md` passa a listar `/report`, `/reflect`, `/commit-msg` e `/commit`. SP `kaizenflow-workflow-skill-creation-2026-12-02`.
- `kf sp-arquivar SP [SP...] [--project P] [--root VAULT] [--apply]` (crate `kf-sp`, `sp_arquivar`): moves named Done SPs (slug or file, with or without `.md`) from the central folder (`KF_SP_ROOT`) to `<vault>/_archive/sps/<project>/`; missing or ambiguous names fail with rc 1 and move nothing; `--project` narrows resolution to one project; dry-run by default, `--apply` moves, existing destination is skipped with a warning; 4 unit tests plus 4 CLI integration tests. SP `kaizenflow-kf-arquivar-2026-12-02`.
- Dogfood rule in the workflow skills: canonical line in `core/skills/michi/SKILL.md` §Regras transversais (after building, use the artefact for real; hard to use for the agent or a human = cook a better solution before delivering), a usability judgement added to «Prova de done» (`michi-gates.md` §Fase 5: judge usability for agent and human, hard = back to DA and improve, record the judgement) and to `da/SKILL.md` §Feito quando (artefact used and judged usable, hard = not done); consistency test `dogfood` in `tests/core-consistency.test.js`. SP `kaizenflow-dogfood-ciclos-workflow-2026-12-15`.
- `kf sp-new`, `kf sp-list` and `kf sp-resolve` accept priority `P4` (the «depois» tier): the allowlist is P1|P2|P3|P4, `sp-list` sorts P4 after all P1-P3 and `sp-new --priority P4` is valid; unknown priorities still clamp to P3 (existing behaviour, kept). SP `kaizenflow-kaizen-dashboard-2026-12-02`.
- `kf --help`, `kf help` and `kf <command> --help|-h` for every subcommand (single table in `rust/kf/src/help.rs`, intercepted before dispatch so no command runs; about 4 ms each). Permanent rule: a command without a help entry fails `cargo test -p kf` (`help_all`, `every_command_has_help`). SP `kaizenflow-kf-cli-help-todos-comandos-2026-12-15`.
- Native skill `cook` (max completeness and correctness: deliverables list, attack pass, proof per item, final report, minimum code and at least 10x measured gain) with the aliases `cozinha` and `cozinhar`, installed in every harness.
- `kf-sp::sp_resolve`: single slug resolution across the vault, the central SP folder (`KF_SP_ROOT`, default `~/.local/share/kaizen-flow/sps`) and vault stubs (`repo:` frontmatter); returns path, status, repo root and stub flag; duplicate slugs (vault + central) fail with both paths, missing slugs fail clearly, symlinked worktrees never loop. First step of the SPs-in-project-repo program. SP `kaizenflow-resolucao-slug-2026-12-12`.
- Test pinning that `kf sp-aprovar` on a never-committed SP is intentional: the redirect (`carry_file`) moves the untracked SP into its worktree, so it disappears from the main checkout; `kf sp-move --start` commits the SP in the main branch first (regression test `sp_move_start_untracked`), which avoids it.
- `kf push-guard` (PreToolUse hook, crate `kf-guard`) and `kf gate --full`: blocks `git push` when `origin/<base>` is not an ancestor of HEAD or the HEAD has no green full-gate seal (`gate.full` in `kaizen.config.json`), blocks `git commit` on the vault's main branch outside a merge, and blocks `cd <dir> && git commit|push` (use `git -C`); `kf gate --full` fetches the base, runs the gate commands and writes `<git-dir>/kf-gate-seal`; the chained-command splitter of `kf guard` now also splits `;`, `&&`, `||` glued to words.
- `kf sp-loop start|next|fail|unblock|status|resume|stop|add|check` (crate `kf-vault`): runs a selection of SPs (`--sps`, `--program`, `--count`) in dependency order until every one is Done in its file; retries, blocking with a reason, persistent state in `.kaizen/estado/`, cycle/duplicate/Done validation, and a Stop hook (`check`) that keeps the session going without questions. SP `kaizenflow-sp-loop-execucao-sps-2026-12-13`.
- `kf usage|report` (crate `kf-usage`): porte de `usage/kaizen_usage.py` — leitura de transcripts Claude/Codex, pricing com longest-prefix e `prices.json` embutido, agregação por dia/sessão/modelo/janelas de 5 h e relatório semanal; `kaizen usage|report` passa a despachar para o binário `kf`; paridade byte a byte com o Python (28 casos) e 26 testes cargo portados de `tests/test_usage*.py`. SP `kaizenflow-rust-fora-de-scripts-2026-11-30`.
- `kf ds-verify` (crate `kf-ds`, módulo `verify`): porte de `ds-verify.py`/`ds_core.py` — PNG decode/diff, config `design`, breakpoints, browser Node por subprocesso (driver embutido via `include_str!`, seam `KF_DS_DRIVER`), lighthouse shell, relatório `json.dumps(indent=1)`; paridade `test_kf_ds_verify_parity.py` (10 casos com driver Node falso) + 7 testes cargo; `sp_gates` passa a injetar `kf ds-verify`; `.py` mantido como fallback. SP `kaizenflow-rust-ferramentas-2026-11-30`.
- `kf open-doc`, `kf quality`, `kf ship-testes-guard` e `kf herdr-spike-agent` (crates `kf-core`, `kf-quality`, `kf-orq`): portes com paridade provada (`test_kf_open_doc_parity.py`, `test_kf_quality_parity.py`, `test_kf_herdr_spike_parity.py`); `.py` mantidos como fallback. SP `kaizenflow-rust-ferramentas-2026-11-30`.
- `kf loop-state` com fuso: `parse_end` passa a hora de parede pela `TZ` do sistema, com override `--tz` no `set`; comparação de hora de parede (naive) para o dia-alvo, `+1 day` de calendário (meio-dia + 1 dia, não 86400 s) e hora inexistente (salto de primavera) segue o Python (`fold=0`, offset pré-transição estimado 3 h antes); testes de fronteira DST/mudança de dia/fuso e paridade com `loop_estado.py` (9 testes cargo cobrem os 17 do `test_loop_estado.py`).
- `kf links-check [--root DIR] [--json]`: broken-wikilink scan of a vault in Rust (port of `_links_partidos` from `sb health`, same 33 results on the real vault, 178 ms against several seconds in Python).
- `kf phase-guard`: o log (`phase-guard.log`) passa de `.kaizen/estado/` da worktree para `~/.local/share/kaizen-flow/` (ou `KF_PHASE_GUARD_LOG`), com a worktree na última coluna, para sobreviver ao `wt-clean` e permitir medir a semana de sombra.
- `kf phase-guard`: hook PreToolUse (`Write`/`Edit`/`MultiEdit`) que impede escrever código nas fases `dr`, `dp`, `report` e `reflect` do SP da worktree (estado em `.kaizen/estado/<slug>.json`); modo sombra por omissão (`KF_PHASE_GUARD=shadow` regista em `phase-guard.log`), `enforce` devolve rc 2 com a fase na mensagem, `off` desliga; falha de leitura, ambiguidade e ramos fora de `agent/` permitem. SP, `proofs/`, `plans/` e `.kaizen/` nunca são bloqueados.
- `kf context-budget --hook`: hook PostToolUse que, após `Write`/`Edit` de `CLAUDE.md`, `AGENTS.md` ou `MEMORY.md`, avisa o agente (ficheiro e excesso em bytes) quando o limite de arranque é ultrapassado; nunca bloqueia e fica calado fora destes ficheiros.
- `pi.aviso` e `pi.handoff` (tokens absolutos) no `modelos.json`: `kf context-guard --tokens N --local` avisa a `pi.aviso` e marca `handoff` a `pi.handoff`; sem as chaves mantém 72,5 % e `max(80 %, limite-15K)`. Valores incoerentes (aviso >= handoff, handoff > contexto_efetivo) saem com rc 2. Perfil kz-basalt: `contexto_efetivo` 125000, aviso 90000, handoff 115000.
- Skill `/1000x` e crate `kf-1000x` (`kf 1000x status|step|corpus|prop|prune|speed|prove`): loop de melhoria com 4 modos decididos por gates. `corpus record|diff` (38 casos, diff 0 obrigatório); `prop check|guard` (registo bug→property test e hook pós-fix); `prune plan|gate` (corte só com cobertura, mutação e diff do corpus a rc 0); `speed record|compare` (hyperfine, ganho/regressão/gargalo); `prove check` (invariantes proven/refuted/property-tested/unproven, harness Kani `state_limit_dominates` em `kf-core` com `#[kani::unwind]`). `proptest` em `kf-core` (5 propriedades). `/auditar` documenta o encaixe.

### Changed
- `docs/feature-map.md`: linhas de `rust/kf`, `rust/kf-sp` e `rust/kf-test` actualizadas (tests e SP) após o merge de `kaizenflow-docs-skills-2026-12-16` (deriva detectada por `kf docs-check --changed`).
- Vault root resolution is now worktree-aware and single-sourced: canonical `kf_wt::root::vault_root` (`KF_ROOT` → `git rev-parse --show-toplevel` of the cwd without canonicalizing symlinks → `find_up` → cwd); `kf_vault::root::vault_root` and `kf_sp::pane_names::sb_root` delegate to it and the `~/Documents/Second Brain` default is gone (the real vault is `Second-Brain`). Running `kf sp-new` (incl. `--parent`), `sp-fechar`, `sp-estado`, `sp-move` or `sp-handoff` inside a vault worktree now writes only in that worktree and never touches the main checkout. Integration test `rust/kf-vault/tests/raiz_worktree.rs` (5 tests, temp repo + worktree with `core/` symlinks). SP `kaizenflow-insights-raiz-vault-worktree-2026-12-16`.
- `kf sp-gates` passa a resolver automaticamente para a worktree `agent/<slug>` do SP quando existir: novo `gates_repo_for_sp` (`kf-wt::gates_repo`) obtém o repo do frontmatter do SP (`repo_of_sp`) e procura a worktree registada para o slug via `sb_worktree::worktree_for_slug` (trata truncamento de nomes); encontrada, o cwd dos gates passa a apontar para a worktree em vez do checkout principal, senão mantém o comportamento anterior. Precedência: `repo:` explícito no frontmatter > worktree > checkout principal; ordem e cache de gates inalterados; `sp-report` mantém `repo_of_sp` (fora do âmbito). Teste `sp_gates_resolves_worktree_for_slug_before_main_checkout` (com e sem worktree). SP `improvement-backlog-sp-gates-resolve-worktree-2026-12-16`.
- `kf sp-move` e `kf sp-fechar` passam a resolver e alterar SPs apenas na pasta central (`KF_SP_ROOT`): call-sites saem de `all_sps`/`collect_with_central` para `central_sps()`; `redirect`/`doing_in_master` saem do sp-move e `redirect` do sp-fechar; slug ausente da central falha a apontar `kf sp-migrate`. No vault real: sp-move 62 s → 0,036 s, sp-fechar ~50 s → 0,518 s; nenhum ficheiro SP criado/movido/reescrevido no vault main nem nas worktrees. O dedupe de `merge_central` (`sp_find`) casa por slug + (project|path), para slugs repetidos entre projetos na central não se sobrescreverem; efeito assumido em `all_sps`/`collect_with_central` (sp-progresso/sp-list): o mesmo slug de projetos diferentes passa a ser listado duas vezes (resolve lista ambos em vez de o vault ganhar). `sp-handoff --write` avisa quando o SP alvo não está na central (o programa deixa de sincronizar em silêncio). Testes `slug_repetido_entre_projetos_mantem_ambas_as_copias` e `progresso_resolve_slug_repetido_entre_projetos_lista_ambos`. SP `kaizenflow-sp-move-fechar-apenas-central-2026-12-15`.
- `kf sp-new` (incl. `--program`, mãe e filhos) cria sempre em `<KF_SP_ROOT>/<projeto>/TODO/`, nunca no vault; o projeto tem de existir no vault, na central ou ter repo de código. SPs que ainda vivem no vault migram com `kf sp-migrate <projeto> --apply`. `kaizen demo` e os testes e2e isolam a central (`KF_SP_ROOT`). SP `kaizenflow-sp-move-fechar-apenas-central-2026-12-15`.
- `kf sp-fechar` sobre um SP já em `Done` passa a ser limpeza idempotente do estado órfão (`.kaizen/estado/<slug>.*`) e rc 0, em vez de erro «não em Doing»; `state_roots` passa a incluir também a worktree do slug (`worktree_for_slug`) além de root, commit_dir e main worktree. `kf sp-journal` sem `--raiz` resolve a raiz pela worktree do slug; fora de um repo git cai em cwd sem aviso (aviso só em erro real de resolução). SP `kaizenflow-journal-raiz-worktree-2026-12-05`.
- Todos os callers de `sp_find::locate` (`sp-list`, `sp-move`, `sp-fechar`, `sp-report`, `sp-handoff`, `resume`, michi) passam à resolução unificada `collect_with_central`: vault + pasta central (`KF_SP_ROOT`) + stubs (`repo:` frontmatter) resolvidos para o ficheiro real, slug duplicado ganha o vault. `sp-gates` e `sp-report --gates` correm os gates no cwd do repo do SP (`gates_repo` do frontmatter `project`/`repo`, ou `repo_of_path` para SPs centrais; cwd absoluto explícito mantém-se), sem rc=101 falso. `sp-new --project <projeto com repo>` cria em `<sp_root>/<proj>/TODO/` (só quando `code_root/<proj>` é dir com `.git`); projeto sem repo cria no vault. Testes `sp_resolve_callers` (4) e `sp_new_cli` (12). SP `kaizenflow-callers-kf-2026-12-12`.
- `.py` fora de `core/scripts` removidos (gate python-zero): `usage/kaizen_usage.py` (portado para `kf-usage`), `tests/test_usage.py` e `tests/test_usage_hardening.py` (portados para `rust/kf-usage/tests/`), `tests/test_orfaos.py` (portado para `rust/kf-quality/tests/orfaos.rs`), `docs/assets/build-diagrams.py` (removido: assets SVG versionados, CI não regenera; `CONTRIBUTING.md` atualizado) e `usage/prices.json` (embutido no crate); `quality-baseline.json` e `tests/core-consistency.test.js` alinhados; decisões em `docs/rust-migracao.md` §Fora de core/scripts. SP `kaizenflow-rust-fora-de-scripts-2026-11-30`.
- `kf_ponte.py` removido (ponte JSON v1 morre no python-zero): consumidores só os 2 testes CLI, repontados para `test_parity._kf_bin`; linha sai de `docs/rust-migracao.md` (padrão `kf_shim`), `python_legado.txt`/`strict_modules.txt` alinhados. Lote de ferramentas do SP `kaizenflow-rust-ferramentas-2026-11-30` fechado na tabela: `ds-verify.py`/`ds_core.py` `rust`; `parity.py` fica Python com nota (harness de paridade, sai no python-zero); `kf-bench.py`/`kf_rust_latencia.py`/`kf_rust_metricas.py` com nota ADR 0014 §4 (instrumento de medição).
- `loop_estado.py`, `kf_nomes.py`, `painel_backend.py`, `handoff_pane.py` e `handoff_spawn.py` marcados `rust` em `docs/rust-migracao.md` (sha256 + notas de paridade: mapeamento por testes, não 1:1; `Herdr::send` fica com o defeito do trait — envio confirmado vive em `handoff_pane::send_confirmed`, igual ao Python que roteia herdr por `_send_line`); os `.py` ficam como fallback até os consumidores Python fora do âmbito serem portados (`loop_estado.py`/`kf_nomes.py` sem importadores, removidos após CI verde); `docs/contratos-orquestracao.md` atualiza o grupo handoff/painel.
- ADR 0014 (`docs/adr/0014-tudo-para-rust.md`): tudo migra para Rust; a exceção de caminho quente dos ADR 0008/0009 fica revogada (marcados «Substituído por 0014», texto original intacto). `docs/rust-migracao.md` alinhado: as notas «fica python» trocadas por «a portar — SP <dono>» (`kaizenflow-rust-libs-quentes`, `kaizenflow-rust-ciclo-sp`, `kaizenflow-rust-paineis-handoff`, `kaizenflow-rust-ferramentas`), `grep -ci 'fica python'` = 0; nada marcado `rust` (SP `kaizenflow-rust-adr-emenda-2026-11-30`).
- `kf doc-list`/`kf doc-move`: sem `--root`, a raiz passa a resolver-se pela função partilhada `kf_wt::root::repo_root` (`KF_ROOT` → git toplevel → marcador do repo) + `docsRoot` de `kaizen.config.json` (defeito `knowledge/projects`, como no Python antigo), em vez de `cwd + docsRoot`, que partia de qualquer subdiretório; fora de um repositório, erro claro e rc 2 (igual a `kf sp-list`); `kf-sp::sp_report::repo_root` passa a delegar na função partilhada e o `toplevel()` duplicado é removido (`sp-estado`/`sp-find`/`sp-new`/`sp-report` usam `kf_wt::root::git_toplevel`); `repo_root` (com o fallback de marcador) passa a resolver também `kf sp-list` fora de git, com teste; os restantes chamadores de `kf-sp::sp_report::repo_root` (`sp-fechar`, `sp-move`, `sp-aprovar`, `sp-envelhecer`, `sp-execucao`) herdam o mesmo fallback de marcador fora de git (antes devolviam `None`/"." nesse caso), com teste em `sp_report` e `kf-wt::root`; fixtures de paridade ganham casos sem raiz (marcador, `KF_ROOT`, fora de repo, cwd em subdiretório), o runner `parity.py` ganha `cwd` e `isolar` (casos fora-de-repo correm fora de qualquer repo/marcador) e o skip obsoleto de `test_kf_doc_parity.py` desaparece.
- `kaizen catalog` delega no `kf catalog` (`dispatchRust("catalog", ...)`, sem Python nem `mise`): `catalog/kf_catalogo.py` e `tests/test_kf_catalogo.py` removidos, os 31 testes Python migrados para `rust/kf-catalog/tests/catalog_model.rs` (26, incl. execução real de pytest e node) e `repo_catalog.rs` (5, sobre o `docs/catalogo.json` real, substituem a paridade py-vs-rs); `tests/catalog.test.js` ganha o teste de delegação (argumentos e rc); cobertura mantida em EC 57/57 e UC 37/37; cabeçalho dos `.md` gerados passa a `kaizen catalog render`; `quality-baseline.json` e `testes_aposentados.txt` atualizados.
- `rust/kf-vault/src/spcore/` removido por inteiro (-5981 linhas, 16 módulos duplicados de `kf-orq`/`kf-sp`/`kf-config`): `sp_progresso` passa para `kf-orq`, `handoff`, `sp-handoff` e `handoff-resume` usam `kf_config`, `herdr_ops` usa `kf_orq::proc`, e `kf_sp::pytext::repr_laxo` guarda o `py_repr` sem escapar `<0x20`; saída da fixture idêntica à base e 73 testes duplicados apagados (todos com par homónimo).
- `kf auditar` deixa de marcar `fn eval(`/`fn exec(` como `eval/exec dinâmico` e de contar padrões de injeção dentro de literais de string em `.rs` (3+3 testes em `kf-quality/tests/exec_definition.rs`).
- `kaizen_engine.py`, `test_kaizen_engine.py`, `test_kf_engine_paridade.py` e `doc_ops.py` removidos (ADR 0013, autorização explícita do BMS em 2026-12-08): a API do motor já tinha porta completa em `kf engine` (`frontmatter`, `frontmatter-lines`, `campos`, `bloco`, `seccao`, `list`, `permitir`, `rewrite`, `autorizacoes`, `precisa`, `relocate`) e o contrato ficou congelado em `test_kf_engine_golden.py` + `fixtures/golden-kf-engine/` (118 casos gerados com o Python vivo e verificados contra `kf engine --json` no gerador); `doc_ops.py` não tinha importadores e já era coberto por `kf-doc` e `kf-vault::cmd::doc_ops`; `testes_aposentados.txt` ganha as duas entradas justificadas, `python_legado.txt`/`strict_modules.txt` perdem as linhas, `docs/rust-migracao.md` marca as duas `rust`, EC-013 reponta para `test_kaizen_loader.py::test_erro_no_modulo_nao_deixa_nome_registado` e `test_kaizen_loader.py` passa a negar a existência do motor e a ausência de importadores.
- `handoff_spawn.py` ficou só com as primitivas de painel (`_spawn_pane`, `_pronto`, `_wait_prompt`, `_send_line` + re-exports `HandoffError`/`detect_backend`/`run_hidden`, 220 → 54 LOC): o `spawn` de SPs em painéis (`_spawn_um`, `_spawn_herdr`, `_confirmar_submissao`, `_nomear`, `_adiado`, `_claude_cmd`, `_claude_base`, `_nivel_sp`) foi removido por já viver no `kf sp-handoff --spawn` (`rust/kf-vault/src/cmd/handoff_spawn.rs`, 20 `#[test]`, mesmo JSON e mesmo `/michi --auto`); o `pendentes.py` do vault passou a chamar `kf sp-handoff --spawn --json` e `test_handoff_spawn.py` foi podado às primitivas (o caso EC-017 continua vivo sobre `_send_line`), com entrada em `testes_aposentados.txt`.
- `handoff_resume.py` e `test_handoff_autoconsumo.py` removidos: a porta `kf handoff-resume` (`rust/kf-vault/src/cmd/handoff_resume.rs`, 7 testes, retoma de loop em `loop_state::resume_order`) já cobria o hook SessionStart, que o vault chama como `kf handoff-resume`; `python_legado.txt` e `strict_modules.txt` perdem a linha, `testes_aposentados.txt` ganha a entrada e o ADR 0012 é emendado (inversão autorizada pelo BMS em 2026-12-08).
- `load`, `load_path` e `_pastas_irmaos` saíram do `kaizen_engine` para o novo `kaizen_loader` (o importador dinâmico de `.py` irmãos não tem porta Rust): os 14 importadores do repo passam a importar o `kaizen_loader`, o motor fica só com frontmatter/leitura/`relocate`, e a remoção do `kaizen_engine` deixa de depender do carregador; `python_legado.txt`, `strict_modules.txt` e a tabela de `docs/rust-migracao.md` ganham a linha do módulo novo.
- `sp-envelhecer.py` e `auto_commit.py` portados para Rust (`kf sp-envelhecer`, módulo `kf-sp::sp_envelhecer`; `kf auto-commit`, módulo `kf-git`): subida de prioridade por idade (`STEP_DAYS=14`, `P3→P2→P1`) idempotente por `priority_base`, selo diário e commit automático no `--hook`, e os 4 caminhos de estado do `commit_push` com `Runner` injectável, argv congelado e prazo de 120 s só no `push`; `sp-envelhecer.py`, `auto_commit.py` e `test_sp_envelhecer.py` removidos, `python_legado.txt` perde as duas linhas por aprovação explícita do BMS, e os hooks de arranque do vault (`SessionStart`, `notes-hook.py`) passam a chamar o `kf`.
- `sp_leitura.py` removido: `bloco`, `frontmatter`, `campos`, `seccao` e `ler` passam para o `kaizen_engine` (testes em `test_kaizen_engine.py`), e `handoff_spawn.py` e `test_kf_engine_paridade.py` deixam de o importar; `da-stop` já era Rust-only. A porta do `kf` não muda (`kf engine frontmatter/campos/bloco/seccao`).
- `kf-vault::cmd::context_guard` removido (o duplicado inalcançável do `kf context-guard`, fora da `LISTA` e do dispatch desde o PR #364): o `obj` dos hooks passa para `kf-vault::json` e `ask-guard`, `ask-loop-block`, `ask-timeout`, `avisos-hook` e `skill-fase-aviso` passam a `crate::json::obj`; a linha de `context-guard.py` em `docs/rust-migracao.md` deixa de anunciar um fallback `.py` removido em `659c8ab`.
- `kf herdr <method> [json]` expõe o `HerdrOps` do `kf-orq` (protocolo JSON `{ok,result}`/`{ok:false,code,message}`); `painel_backend.py` e `handoff_spawn.py` chamam-no por `run_hidden`, e `herdr_ops.py`, `herdr_fake.py` e `test_herdr_ops.py` foram removidos (casos portados para Rust).
- `wez` portado para Rust (`kf wez`, módulo `kf-vault::cmd::wez`): paridade com golden do Python (94 casos: pane, send, read, layout, cfg) e `wez.py` e `test_wez.py` removidos.
- `sp-revisor` portado para Rust (`kf sp-revisor`, módulo `kf-vault::cmd::sp_revisor`): paridade com golden do Python (21 casos, rc 0/1/2/3) e `.py` e `test_sp_revisor.py` removidos.
- `sp-new.py`, `sp-validate.py`, `sp-resumo.py` e `kaizen_engine.forbidden` delegam no `kf` (`kf sp-new`, `kf sp-gates-parse`, `kf sp-forbidden`); `kf sp-new --date` para slugs reproduzíveis; paridade Python↔Rust em 28 casos; `sp-new.py` e `sp-fechar.py` mantêm `load("sp-gates")` até ao SP sp-fechar.
- `sp-provas` portado para Rust (`kf sp-provas`, módulo `kf-sp::sp_provas`): pacote `provas.json`, SVG de diagrama e gates, validação, `--imagem` e `--validar`; paridade byte a byte em 28 casos; o `.py` fica até ao fecho do SP sp-fechar.
- `sp-gates` portado para Rust (`kf sp-gates`, módulo `kf-sp::sp_gates`): gates do frontmatter com cache sha256 partilhada com o `.py`, `--repo`, `--perfil`, `--sugerir` e `--testes`; paridade byte a byte em 43 casos; o `.py` fica até ao fecho do SP sp-fechar.
- `sp_journal`, `sp-preflight` e `sp-resume` portados para Rust (`kf sp-journal`, `kf sp-preflight`, `kf sp-resume`, crate `kf-sp`) e removidos; `kaizen resume|preflight` chamam o `kf`; os handlers de sinal (SIGINT/SIGTERM/SIGHUP, fecho da consola Windows) vivem em `kf sp-journal hold`; o hook `skill-fase-aviso` reconhece `kf sp-journal inicio`.
- `dp`: portar um script exige ler o script completo e listar as dependências antes de dimensionar.
- `sp-move.py` e `sp-report.py` portados para Rust (`kf sp-move`, `kf sp-report`, raiz pelo git toplevel do cwd) e removidos, sem shim; `sp-fechar.py` chama `kf sp-move`. `kf link` (e `kf_link.py`) sem `--vault` liga a worktree do cwd, não o checkout principal.
- Os 12 scripts `em-migração` passam a `rust` (sha256 na tabela de `docs/rust-migracao.md`): o `.py` delega no `kf` por `core/scripts/kf_shim.py` e cai no corpo Python sem binário, com `KF_RS=0|off` ou argv não coberto; `sp_fila_*` (bibliotecas) só mudam de estado. O fallback Python sai no SP `remocao-fallback`.
- Bibliotecas `kaizen_config`, `modelos` e `sp_disco` ficam em Python por decisão registada (ADR 0008): a paridade dos crates `kf-config`/`kf-modelos`/`kf-disco` existe na fronteira CLI (`kf config|modelos|disco --json`, 12 casos), não na API dos módulos, e os ~31 importadores Python estão em caminho quente. Nenhuma linha da tabela de `docs/rust-migracao.md` passa a `rust`, nenhum `.py` vira shim do dispatcher e nenhuma remoção é feita sem autorização do BMS; `KF_RS=modelos` continua a delegar só `cli_args`.

### Performance
- `kf health` 2138,89 → 348,87 ms de mediana (x6,13; baseline 2026-12-06 vs 2026-12-16, hyperfine 100 runs na raiz do vault): dispatch in-process no `health` (context-budget, guard, links-check, config, sp-list e engine deixam de spawnar subprocessos; a seam `run_kf` KF_FALSO/KF_AUSENTE mantém-se e o subprocesso fica só como fallback), travessia única de `scripts/` partilhada entre `sem_teste` e `subprocess_direto`, leitura paralela dos `.md` do vault em chunks com output ordenado idêntico, `git config --get-regexp ^sbwt\.` em lote por inventário de worktrees, cache de listagem no `sp-list` e índice de links por ficheiro com invalidação mtime+size (`links-check` 79 → 64 ms warm), e profile release `lto = "fat"`, `codegen-units = 1`, `strip` (arranque 1,7 → 1,1 ms de mediana; daemon rejeitado por medição). `speed compare` rc 0 sem regressão: sp-list x5,29, doc-list-dp x1,45, context-budget x1,32, link-check same. Novo baseline datado 2026-12-16 em `rust/kf-1000x/corpus/speed-baseline.json`. `cargo mutants -p kf-1000x`: 310 caught, 8 unviable, 0 missed. O piso físico (arranque de processo + I/O do vault) fica documentado no SP: nenhum comando atinge 1000x; sb-health 325,74 ms de mínimo é o gargalo remanescente (git status em 40 worktrees). SP `kaizenflow-1000x-gargalos-velocidade-2026-12-09`.
- `kf sp-loop` faster by ~12x on a 36-worktree vault (`kf sp-loop status` 2.9 s → 0.24 s): `sp_resolve` reads only the frontmatter (`read_frontmatter`, capped at 64 KB) instead of whole files and scans the central SP folder in a single parallel pass (`std::thread::scope`, workers = cores×2); `sp_loop::load_sps` scans the `agent/` worktrees in parallel; and each worktree's SP list is cached in `.kaizen/estado/cache/` keyed by a hash of the `.md` listing (path + mtime + size), so unchanged worktrees skip all file reads. The cache is self-ignoring (`.gitignore` with `*`) and falls back to a fresh collect on any parse error or listing change. Central-only path (`--root`) 172 ms → 92 ms.

### Removed
- `kf sp-close` removed (catalog, dispatch and help entry in `rust/kf/src/main.rs`/`help.rs`, plus `run`/`USO` of `kf-sp::encadeamento`; the module and its shared helpers stay): chaining is covered by `kf sp-fechar SLUG --next` (`sp_move::advance`); UC-037 remapped to `rust/kf-orq/tests/sp_move.rs::next_closes_child_and_opens_next_eligible`, `docs/use-cases.md` regenerated and the `kf sp-close` row dropped from `docs/commands.md`; `rust/kf-sp/tests/encadeamento_cadeia.rs` deleted (coverage already in the `advance` tests). SP `kaizenflow-remover-sp-close-2026-12-13`.
- `kf sp-envelhecer`, `kf sp-envelhecer-plan`, the `kf-sp::sp_envelhecer` module, the `sp-list` aging warning and `sp-list --sem-envelhecer`: priority is now a manual decision only; `priority_base` is ignored.

- **Python removido por completo (python-zero).** SP `kaizenflow-nativo-python-zero-2026-11-29` (programa-mãe `kaizenflow-rust-nativo-2026-11-29`): todos os 40 `.py` de `core/scripts` (scripts, testes e `conftest.py`) e as listas `python_legado.txt`/`python_portado.txt`/`strict_modules.txt` removidos; política **zero `.py`** na guarda `kf-quality::rust_migracao` (falha com qualquer `.py` e com qualquer linha da tabela que não seja `rust`); `docs/rust-migracao.md` em estado final com a secção «Remoção do Python (python-zero)»; CI só-cargo (`cargo test`, `cargo clippy -D warnings`, `cargo fmt --check`) sem setup-python/pytest/ruff/mypy; preflight (`kf sp-preflight`) deixa de exigir Python no PATH; `kf release` usa clippy no lugar de ruff; `kf-testrun`/`kf-quality` toleram zero `.py`; catálogo (`docs/catalogo.json`) remapeado para testes Rust; testes portados para `cargo test` (6 de `test_kf_ship_testes_guard.py`, EC-003/013/016/055 com testes Rust novos) com entradas em `testes_aposentados.txt`; README/CONTRIBUTING sem Python; ADR 0014 emendado. O vault ficou dono de `kaizen_loader.py`, `painel_backend.py` (mínimos) e `conftest.py` fora do repo.

### Fixed
- `kf sp-new --project ..` (ou `.`/vazio) passava o check de existência (`root.join("..").is_dir()`) e escrevia o SP fora da raiz. `parse_cli --project` passa a rejeitar `..`, `.` e vazio após a normalização (último componente), com «valor inválido para --project» (rc 2). Teste `project_traversal_rejeitado` (`rust/kf/tests/sp_new_cli.rs`). Achado do pen test 2026-12-16 (SP `kaizenflow-kaizen-flow-pen-test-2026-12-02`); SP `improvement-backlog-sp-new-project-traversal-2026-12-16`.
- `kf sp-new --gate 'cargo test: fast'` gerava frontmatter YAML inválido (`  - cmd: cargo test: fast` sem aspas; parsers standard falham com «mapping values are not allowed here»). Os valores de `gates`, `permitir` e `prova` passam a ser citados com `frontmatter::yaml_citar` (aspas simples, `'` duplicada) quando preciso, e a leitura (`frontmatter::valor_limpo`/`desasparar` e `gates::comando_desasparado`, usada por `parse_gates` e `sp_gates`) faz o unescape coerente (`''`, `\"`, `\\`); comentários ` #` dentro de citação já não cortam o valor. Testes `yaml_citar_e_desasparar_round_trip`, `yaml_citar_so_cita_quando_preciso`, `desasparar_citacao_com_comentario_e_espacos` e `gates_com_especiais_geram_yaml_valido_e_round_trip`. Achado do pen test 2026-12-16 (SP `kaizenflow-kaizen-flow-pen-test-2026-12-02`); SP `improvement-backlog-sp-new-gates-yaml-2026-12-16`.
- A entrada de ajuda de `kf sp-loop` na tabela de `rust/kf/src/help.rs` listava só `start|resume|check|fail|status`; passa a listar todos os subcomandos reais (`start|next|fail|unblock|status|resume|stop|add|check|list|tick-arm`, como o USAGE de `rust/kf-vault/src/cmd/sp_loop.rs`) mais `[--id NAME]`. Detetado no handoff de 2026-12-16 (remoção do dashboard do loop default exigiu editar o estado diretamente por não existir `remove`; backlog: `improvement-backlog-sp-loop-remove-2026-12-16`).
- `kf sp-new` sem `--gate`/`--decisao` já não cria um SP que falha `sp-validate` em silêncio: as regras «novo» do validador (`rust/kf-sp/src/schema.rs`) ficam extraídas em `pub fn erros_novo(fm, texto)` (partilhada com `erros_gates`, uma regra um sítio) e `sp_new::run` re-parseia o ficheiro criado e acrescenta «aviso: ...» à saída quando faltam `gates:` ou `## Decisões` (aviso, não erro: o SP ainda vai ser preenchido pelo grill-me). Testes `erros_novo_partilhado_com_sp_new` (`rust/kf-sp`) e `sp_novo_avisa_gates_e_decisoes_em_falta` (`rust/kf/tests/sp_new_cli.rs`, helper `run_with_date`).
- `kf sp-revisor` lança o painel do revisor com o backend instável do herdr: `wait_prompt_io` e `send_confirmed` toleram erros de leitura até ao prazo (uma leitura falhada após envio confirmado já não reenvia o texto nem aborta), `send_prompt` verifica `backend.state(pane)` e reporta «painel fechou: o agente saiu» em vez do enganador «herdr inacessível», e `pane_launch::launch` recupera vagas de painéis mortos (`release_dead_panes`: só `state() == "dead"` liberta, `freed` conta só transições `Ok`); a varredura de `release_dead_panes` é global (todas as filas) porque as vagas de `MAX_PARALLEL` são globais entre filas, e `wait_prompt_io_dead` sai cedo quando o painel está morto em vez de esperar os 40 s. 7 testes de regressão novos em `rust/kf-vault/tests/sp_revisor.rs`. SP `kaizenflow-sp-revisor-painel-nao-lanca-2026-12-10`.
- `kf sp-loop check` já não fica silencioso (rc 0) quando o guard do loop está sem dono: `loops::session_id()` passa a usar o fallback `CLAUDE_CODE_SESSION_ID` → `PI_SESSION_ID` (a harness pi exporta `PI_SESSION_ID`, logo `arm_guard` grava dono na pi), e `loops::ownerless()` faz de um guard sem dono (legacy) dono de todas as sessões em vez de «estrangeiro» — o tick avança para o próximo SP em ambas as harnesses. Guards com dono real de outra sessão continuam estrangeiros; a exclusão mútua real mantém-se no claim hard-link por SP. Coberto por `owner_tests` (`rust/kf-vault/src/cmd/sp_loop.rs`) e pelo teste de integração `ownerless_guard_does_not_silently_block_check` (`rust/kf/tests/sp_loop_cli.rs`). SP `kaizenflow-sp-loop-tick-ownerless-guard-2026-12-14`.
- `kf sp-fechar` passa a remover também `<slug>.lock.json` do estado em cada root quando o lock não está vivo (`kf_disco::dono` ≠ `vivo`); locks vivos ficam intactos. Fecha a lacuna de órfãos `.kaizen/estado/` deixados por SPs fechados. Coberto por `clear_state_removes_orphan_lock` e `clear_state_keeps_live_lock`. SP `kaizenflow-journal-raiz-worktree-2026-12-05`.
- O parser de gates (`comando` em `rust/kf-sp/src/gates.rs`) passou a remover aspas externas pares do valor `cmd:`, coerente com `valor_limpo` do frontmatter: um gate YAML com aspas (ex.: `- cmd: "! git grep ..."`) chegava literal ao `sh -c` e falhava com rc 127 (a string inteira tratada como nome de programa). Coberto por `comando_remove_aspas_externas` e `parse_gates_remove_aspas_externas` (aspas duplas/simples, internas, sem aspas). SP `kaizenflow-parser-gates-aspas-2026-12-12`.
- Os testes de `kf-vault::spcore::sp_progresso` passaram a usar um diretório temporário único por chamada (`tmp(name)` com contador atómico além do pid): `progresso_ec_037_accented_title_and_path_written_as_utf8` e `progresso_utf8_crlf_bytes_preserved` partilhavam `tmp("utf8")` e o mesmo `coração-é.md` em threads do mesmo processo, o que dava falha intermitente («SP sem frontmatter») no `cargo test --workspace`.
- `kf context-guard` voltou a aceitar `--tokens N [--limit N | --local] [--handoff]` no `kf-core` (o ramo que os interpretava estava no duplicado inalcançável do `kf-vault`, fora da dispatch): o hook do pi (`core/pi/extensions/kf-context.ts`) recebia rc 2 (`opção não suportada: --tokens`) e os dois `catch {}` mudos engoliam-no, por isso o aviso de contexto e o steer do handoff aos 72,5 % nunca disparavam. A extensão passa a notificar uma única vez que o aviso ficou desligado. Perfis por limite: Claude Code (hook) `DEFAULT_LIMIT`/`LOOP_LIMIT` 125000 → 115000 com aviso a `max(80 %, limite − 15000)` = 100000; pi (`--tokens --local`) limite = `pi.contexto_efetivo` do `modelos.json` e `--handoff` marca `handoff` aos 72,5 % dele. `--local` sem `KF_MODELOS_JSON` resolve `<vault>/.claude/modelos.json`; config em falta ou inválida sai com rc 2 em vez de silencioso. Docs: `context-guard.py` → `kf context-guard`, e o `KAIZEN_CONTEXT_LIMIT` que o README anunciava nunca foi lido por ninguém (só `CLAUDE_CONTEXT_LIMIT`).
- `kf 1000x speed record` ganhou a seam `--hyperfine CMD` (default `hyperfine`), à imagem do `--cargo` do `prove check`, e a usage do `record` passou a mostrá-la: os testes de `speed` mediam com o `hyperfine` do sistema, por isso no CI (`rust (ubuntu-latest)`, sem hyperfine) `record_measures_with_hyperfine_and_compare_roundtrips` falhava com `No such file or directory (os error 2)` e `record_refuses_a_command_that_exits_nonzero` era verde por engano (a falta do binário também dava rc 1). Os dois passam um falso `#!/bin/sh` pela seam (o que escreve o JSON no `--export-json` e o que sai com rc 3, cuja stderr é agora verificada), `record_measures_through_the_hyperfine_seam` cobre o argv e o JSON gravado e `record_fails_when_the_hyperfine_binary_is_missing` cobre o binário em falta; o helper partilhado `rust/kf-1000x/tests/common/mod.rs` (usado também pelos falsos `cargo` do `prove`) executa o script até ele sair do estado `Text file busy` (`ETXTBSY`, raça do kernel entre o `write` e o `execve` com inodes reciclados, ~5 % dos runs a 8 threads). Um teste que só passa quando a ferramenta está instalada não é gate.
- `kf 1000x speed record` deixou de usar `--ignore-failure` do hyperfine: um comando com saída ≠ 0 (ex.: `kf sp-list` sem `--root`) gravava a mediana do erro rápido como se fosse trabalho real; agora é recusado com rc 1 e o nome do comando. Teste `record_refuses_a_command_that_exits_nonzero`.
- `kf sp-move --root` deixou de consultar o `KF_ROOT` do ambiente para escolher o repo: com `--root` explícito o repo passa a ser o toplevel do git desse caminho (ou o próprio caminho fora de um repo), como já fazia a cópia `kf-vault`; dentro do `kf sp-fechar`, que exporta o `KF_ROOT` da worktree, o `sp-move` lia a guarda de claims do vault real a partir de um fixture, criava `sb-claims/*.lock` no `.git` do repo e deixava `kf-orq/tests/sp_move.rs::cli_flags` vermelho com claims órfãos de ramos de sessões anteriores. Regressão em `rust/kf/tests/sp_move_agent.rs` (`explicit_root_ignores_kf_root_when_deciding_claims`).
- Os testes unitários de `kf-wt::redirect` deixaram de depender do `KF_WT_REDIRECT` do ambiente: chamam `redirect_in(…, already)` com a flag explícita, em vez do `redirect()` que a lê do ambiente; com o `kf sp-fechar` a exportar a flag nos gates, 5 de 13 testes do crate falhavam só dentro do fecho.
- Os testes de integração Rust que lançam o binário `kf` deixaram de herdar `KF_ROOT`, `KF_WT_REDIRECT` e `KF_BIN` do ambiente: com o `kf sp-fechar` a exportar o `KF_ROOT` da worktree nos gates, os `rust/kf/tests/*.rs` resolviam a raiz do vault fora do fixture e falhavam (`sp_move_agent`: 5 de 7 vermelhos só dentro do `sp-fechar`); cada `Command` faz agora `env_remove` dessas três variáveis.
- `kf sp-fechar`/`sp-move`/`sp-aprovar`/`sp-execucao` deixam de se redirecionar em ciclo quando o SP declara `repo:`: o filho passa a receber `KF_WT_REDIRECT=1` (o `redirect` sai logo se a flag já existir) e a raiz do vault passa a ser o `KF_ROOT` da worktree, senão o toplevel do git (`repo_root()`); antes o filho via o checkout principal e relançava-se a si próprio sem limite (fork-bomb de milhares de processos).
- Testes e2e no Windows deixaram de ver a causa tapada pela limpeza do sandbox: `limpar()` tenta 3× com `maxRetries: 10, retryDelay: 200` e só engole transitórios (`EBUSY`, `EPERM`, `ENOTEMPTY`, `EMFILE`, `ENFILE`), com aviso; `correr()`/`lancarPy()` escrevem `TIMEOUT <ms> <cmd> <args>` (ou `MORTO <sinal>`) na saída quando o filho não saiu por si; verba por chamada 30 s → 60 s e teto do teste 3× para o harness falar primeiro. O flake está registado em `docs/testes.md` e os três comportamentos têm regressão em `tests/sandbox-harness.test.js`.
- `kaizen sync --from-vault` já não apaga peças de `core/` que o vault não tem nem deixa dados pessoais em `core/`: atualiza só peças existentes nos dois lados (novas com `--only <caminho>`), recusa dados pessoais, árvore suja e o checkout principal, e `--dry-run` lista o que mudaria e as remoções evitadas.
- `kaizen audit` deixou de varrer `coverage/`: os relatórios gerados pelo `npm test` e pelo `kaizen quality` trazem nomes de testes entre parênteses retos duplos, que davam falsos `wikilink` no gate; a diretoria já está no `.gitignore` ao lado de `target/`.
- `kf sp-move <slug> --start` conclui ou reverte por inteiro quando o commit em `master` falha: o movimento e o stage fazem rollback (bytes originais do SP e das provas restaurados, ficheiros movidos removidos, `git reset` nos paths), push só se houve commit, e a mensagem de erro indica o passo seguinte (worktree primeiro). SP central fora do repo do vault arranca sem commit (nada no repo para commitar). Coberto por `rust/kf-orq/tests/sp_move_start_rollback.rs` (4 testes: falha de commit → TODO sem stage; retry após falha encontra o SP; SP central fora do repo; start falhado com ocupante em Doing). SP `kaizenflow-sp-move-start-guard-worktree-2026-12-06`.

### Added
- Fecho da migração Rust: `kf_rust_metricas.py` (loc, subprocess, refs, teste por script), `kf_rust_latencia.py` (mediana `.py` vs `kf`, 6×-57×), `docs/rust-migracao-relatorio.md` e 7 ADRs em `docs/adr/` (`painel_backend`, `wez`, `sp_vigia`, `kf_factory`, `handoff*`, `herdr_*`, `kf_term_*`: todos ficam em Python).
- Guarda de casos indesejados `core/scripts/kf_guard.py` (hook PreToolUse do adapter claude e `kf_guard.py diff` como gate): bloqueia, com a razão, alterar ficheiros de `protectedFiles` (`kaizen.config.json`; override só com `KAIZEN_ALLOW_PROTECTED=<razão>`, registado em `~/.claude/kaizen-guard.log`), ler segredos, force-push, `--admin`, merge com CI não verde, tag/publish locais e escrita fora do repo; `test_kf_guard.py` tem um teste por caso.
- `kaizen quality` (`core/scripts/kf_quality.py`): gate único local e CI (lint, ratchet, mypy strict, testes com cobertura, guarda de testes protegidos, cobertura do diff); o CI passa a ter um só job `quality` (substitui `lint`, `typecheck`, `quality` e `coverage`) e a branch protection do `main` está documentada em `docs/testes.md`.
- Skills `resume` (`/resume`: `kaizen resume [slug] [--from FASE]`, `--restart` só com confirmação) e `preflight` (`/preflight`: ler primeiro, `--fix` um comando seguro de cada vez), instaladas por todos os adapters (UC-046, UC-047).
- Skills `vision` (`/vision`: `kaizen vision init|validate|resumo|decompor` com aprovação do resumo antes de decompor) e `release` (`/release`: `kf_release.py plan|prepare`, merge por `kf-ship`, `publish --confirmo` só com o «sim» humano), instaladas por todos os harnesses e sincronizadas para o vault; a pausa `release` da factory aponta para a skill.
- Release assistida: `kf_release.py plan|prepare|publish` (bump semver pelos commits convencionais, CHANGELOG `[Unreleased]` -> `[x.y.z]`, branch `agent/release-x-y-z`, gates e PR sem merge); `publish` só com `--confirmo` e só empurra a tag (nunca reescreve tags, o npm publish fica no workflow); a factory pausa no marco com release e aponta para ele.
- Skill `kf-ship` (`/kf-ship`): leva o ramo ao merge com guarda «testes como contrato» (`core/scripts/kf_ship_testes_guard.py`: teste apagado ou com menos asserts = rc 1, sem testes = rc 3), review-ciclo, PR reutilizado ou aberto por `pr-fase` e merge por `pr_fechar` só com verde e método `worktree-pr`.
- `kaizen factory run|status|stop <projeto>` (`core/scripts/kf_factory.py`, `/factory`): loop autónomo VISION -> backlog -> fila -> gates -> merge (só CI verde) -> reflect, com orçamento, pausas limpas, retoma e lock por projeto.
- Gates de design para SPs `ui: sim`: `ds-lint.py` (literais de cor/espaçamento/tipografia fora dos tokens, `ficheiro:linha`) e `ds-verify.py` (axe WCAG 2.2 AA, screenshots em 3 breakpoints vs `design/baselines/`, orçamento Lighthouse opcional; rc 3 sem browser, nunca verde); `sp-gates --repo` injeta-os só com `ui: sim`; `kaizen ds lint|verify`.
- Perfil `qualidade` em `kaizen.config.json` (`bloqueantes`, `consultivos`, `fases`): `sp-gates --repo` junta-o aos gates do SP (consultivos só registam), `sp-gates --perfil` sugere-o por tipo de repo e `pr_fechar` não faz merge com gate bloqueante vermelho nem sem pentest/review verdes (SP `bloqueado` com motivo).
- Ratchet de tipos e complexidade: `kf quality-ratchet` (ruff C901/PLR + mypy vs `quality-baseline.json`), `mypy.ini`, `max-complexity = 12`, jobs CI `quality` e `typecheck`; `sp-gates.py --sugerir` inclui `ruff`, `mypy` e `tsc --noEmit --strict`

### Fixed
- `kf sp-loop status|resume|next` lê os SPs da pasta central (`KF_SP_ROOT`) via `collect_with_central`: um SP fechado no fecho (`sp-fechar` move-o para `Done` central) deixa de aparecer `pending` e o loop avança para o seguinte. SP `kaizenflow-sp-loop-pasta-central-2026-12-15`.
- `handoff --spawn` (herdr) confirma a submissão: se o `agent prompt` deixar o `/michi` no prompt sem Enter, repete o Enter e falha com erro claro se nunca submeter.

## [0.4.0] - 2026-11-23

### Added
- Motor herdr do `sp-fila`: núcleo sobre herdr (`--motor herdr`, subcomandos, retoma), vigia por eventos com metadata «fila n/N · vagas» (sem toasts nem prefixos) e e2e real em sessão isolada (2 projetos, 3 painéis, retoma).
- `herdr_ops` como único sítio da CLI herdr (`HerdrBackend` delega); spike `agent start/prompt/wait`.
- O motor herdr passa a defeito no `sp-fila`; o antigo fica como fallback (`--motor antigo`). `sp-fila` corre só em painel (sem ramo sequencial nem limite por orçamento).
- `sp-handoff --spawn` usa `herdr_ops` (agente + prompt); docs do `/sp-fila` herdr-first.
- `sync`: pastas em `dirs` no manifesto e `fakeVault` gerado dele; `avisos_caixa`, aviso do `sp-autor` e vigia por pasta da fila trazidos do vault.

### Changed
- Simplificação: `a + [b]` passa a `[*a, b]` (RUF005) e variáveis desempacotadas por usar levam `_` (RUF059); sem mudança de comportamento.
- Refactor sem mudança de comportamento: `main`/funções longas divididas em passos nomeados em `sp-handoff`, `sp-fila`, `sp-new`, `sp-move`, `sp-fechar`, `sp-resume`, `sp-preflight`, `sp-provas`, `sp-validate`, `sp-organize`, `sp_fila_execucao`, `kf_catalogo` e `wez` (menos avisos ruff PLR0912/PLR0915).
- Simplificações do `ruff` (`removeprefix`, variáveis por usar, espaços e linhas em branco).
- Removidos `sp-rever` e `sp_veredicto`; `sp-autor` e `sp-revisor` sincronizados com o vault; 5 exports sem uso tirados.
- Testes: `BIN` e `kaizen()` partilhados em `helpers/sandbox.js`, corrida de lock sem sleep, timeouts de 0,3 s nos gates.
- CI: `push` só em `main`, PRs correm uma vez, cancela corrida anterior, `audit` antes do PR; job `lint` com `ruff.toml`.
- CI: a combinação ubuntu/node 22/python 3.13 deixa a matriz `test` (já corre no job `coverage`).

### Fixed
- `handoff --spawn` repete o prompt até o agente ser detetado; o handoff espera que o painel fique livre antes de escrever `/clear`, ignora a sugestão «Try» do prompt vazio e regista erros do envio.
- Vigia usa o estado da fila-mãe, não o `fila.json` dos painéis; `sp-fila` sequencial com worktree e vigia; `--parar` limpa filas órfãs.
- Loops só afetam a sessão dona (`session_id` + `CLAUDE_PID`).
- `sync`: limites de palavra nas regras do `agentSlug`; testes de JSON inválido; portar peças do vault e ponto único de processos.
- Testes: temporários por execução em pasta própria (`/tmp` esgotava os inodes), `loadCore` ignora caches, EC-043 tolera leitura corrompida transitória no Windows.
- `SECURITY.md` e `.github/workflows/ci.yml` estavam em ISO-8859-1; passam a UTF-8.

## [0.3.0] - 2026-11-19

### Added
- `kaizen catalog [render|--check|--json|--no-run]`: catálogo numerado de edge cases (`EC-NNN`, 7 categorias) e use cases (`UC-NNN`) em `docs/catalogo.json`, cada um ligado ao teste que o cobre; gera `docs/edge-cases.md` e a coluna `ID` de `docs/use-cases.md` e mede a fração coberta (rc 0 só com EC ≥ 0,9 e UC = 1,0). Linha de base: EC 0,73, UC 0,65.
- `kaizen demo [--keep]`: corre o ciclo SP (init, sp-new, Doing, gates, Done, report) numa pasta temporária; gravação em `docs/assets/demo.cast`.
- Adapters `opencode`, `cursor` e `gemini` em `kaizen init/doctor --harness` (o `gemini` converte os comandos para `.gemini/commands/*.toml` e anuncia-se em `GEMINI.md`).
- `context-guard.py` mede rollouts do Codex (`event_msg/token_count`); `KAIZEN_CONTEXT_LIMIT` (alias `CLAUDE_CONTEXT_LIMIT`); sem `transcript_path` usa o rollout mais recente em `KAIZEN_CODEX_ROOT`. `kaizen doctor --harness codex` diz se o hook está ligado (`--codex-config`).
- Painéis por backend: interface única (`painel_backend.py`) com `wezterm`, `tmux` e `background` (processo com log, estado por PID), escolhida por `painelBackend` no `kaizen.config.json`; `sp-fila`, a vigia e `sp-handoff --spawn` só falam com ela.
- Sem backend utilizável, `sp-fila --concorrencia` avisa o que falta e corre em série.
- `sp-list --tipo dr|dp` e `sp-move --tipo dr|dp` (lógica em `doc_ops.py`); `sp-list` mostra no arranque, em dry-run, o que `sp-envelhecer` subiria (`--sem-envelhecer` desliga); `sp-new` aceita `--ficheiros/--horas/--risco` e usa `sp-escalao` quando falta `--priority`.
- `test_orfaos.py`: falha e lista todo script de `core/scripts` sem chamador fora de `commands.md`, `agent-commands.md` e CHANGELOG.

### Changed
- Simplificação: `try/except/pass` passa a `contextlib.suppress` em `sp-move`, `sp-rever`, `sp_escalada` e `sp_disco` (ruff SIM105), sem mudança de comportamento.
- Refactor do vault chega ao `core/`: regras das skills `da`, `dr`, `dp` e `super-prompt` passam a apontar para um só dono (`AGENTS.md`, `michi-modo-auto.md`); sync, testes e audit verdes.

### Deprecated
- `doc-list.py` e `doc-move.py` ficam como aliases finos obsoletos de `sp-list --tipo` e `sp-move --tipo`, durante pelo menos uma versão.

### Decided
- `sp-metricas` fica: é chamado por `sp-move` em `done` e por `sp-fila`. `skill-cut` fica: é ferramenta manual de refactor de skills, referida no `SKILL.md` do michi e coberta por testes; remover não reduz superfície útil.

## [0.2.0] - 2026-11-08

### Changed
- Refactor de `bin/`: um só predicado de seleção do sync (`plan()` e `owns()`), `SCRIPT_NAMES`/`SKIP` em `bin/sync-manifest.json`, lançamento do Python (`-I -B`, `PYTHONDONTWRITEBYTECODE`) e `homedir` em `bin/env.js`; sem mudança de comportamento (`core/` idêntico).
- CI: workflow reutilizável `test.yml` (matriz Node x Python 3.10/3.13, cache npm/pip) usado por `ci`, `publish` e `release`.

### Added
- `kaizen init` deteta o comando de testes do projeto-alvo (`npm test`, `pytest`, `cargo test`, `go test ./...`) e grava `test.cmd` em `kaizen.config.json`, sem sobrescrever valores manuais.
- Fase de testes do michi: `sp-gates --testes <repo> [--sp SP]` corre o `test.cmd` como gate, regista tentativas em `## Testes` e respeita `max_tentativas` (rc 3 sem `test.cmd`, rc 4 no limite); o sync inclui `da-stop.py`.
- Docs: `docs/testes.md` cobre deteção, fase de testes, CI e execução local; `docs/config.md` e `docs/commands.md` atualizados.
- CI: job `smoke` (`npm pack` + `kaizen init` + `kaizen audit` num diretório temporário) e artefacto de cobertura (JS nativo, Python `pytest-cov`; `KAIZEN_COVERAGE=1 npm test`), sem limiar bloqueante.

## [0.1.1] - 2026-11-05

### Added
- Publicação no npm (`npx kaizen-flow`): metadados do pacote e workflow `publish` por tag com provenance.


## [0.1.0] - 2026-11-05

Primeira release do kaizen-flow (histórico desde 2026-10-22).

### Added
- Pacote multi-harness com adapters e CLI `kaizen` (`init`, `sync`, `audit`, `usage`).
- Fases do ciclo michi no pacote: `pentest`, `review-ciclo` e `pr-fase` (skill, script e gate).
- Motor único `kaizen_engine`, parametrizado por `kaizen.config.json` (`userName`, `spRoot`).
- `sp-fila` com orquestrador de saída curta, execução paralela e orçamento por programa (`--programa`).
- `sp-estado`, `sp-fechar`, `sp-metricas` e `sp-escalao`; `sp-gates` salta gates verdes com inputs inalterados.
- Pré-aprovação no SP (`permitir`, Decisões, `precisa_perguntar`), escopo por SP e gates no frontmatter.
- Hooks de ciclo de vida (`kaizen_hooks`) e `kf_errlog`, que regista falhas dos `sp-*.py` em JSONL.
- `sync --check` para detetar um `core/` desatualizado.

### Fixed
- `kaizen sync` copia `.claude/modelos.json` para `core/.claude/` e os adapters instalam-no em `.claude/` do projeto: sem ele `sp-fila --concorrencia` parava com «sem modelo» (24 falhas em `test_sp_fila_paralelo.py`).
- Testes de handoff simulam o texto no prompt (o envio confirma-o antes do Enter).
- Runner de testes portável (Node 18 no Windows não expande globs).
- Handoffs sem consola a piscar no Windows (`CREATE_NO_WINDOW`).
- Testes e caminhos POSIX independentes do ambiente e do WezTerm no CI.
- `sync` copia as fixtures do `sp-fila`; fixture sem literais de caminho Windows.

[Unreleased]: https://github.com/BMSaiko/kaizen-flow/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/BMSaiko/kaizen-flow/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/BMSaiko/kaizen-flow/releases/tag/v0.1.0
