# Command reference

`[repo]` defaults to the current directory. Errors stop with one line and a non-zero exit.

```sh
kf init [repo] [--metodo worktree-pr|worktree-merge|direto]
kf doctor [repo] [--fix]
kf status [repo]                  # pending SPs
kf usage [--days N | --since YYYY-MM-DD] [--source claude,codex] [--top N]
kf report [--week YYYY-WNN] [--out DIR] [--print]
kf privacy-audit [dir]                    # fails if personal data leaks into the repo
kf catalog [render] [--check] [--json] [--no-run]  # edge case / use case coverage
kf demo [--keep]                  # runs the SP cycle in a temp repo
kf term-ls [--json] [--fila X]     # list terminal panes
kf term michi|limpar|retomar      # act on terminal panes
kf next [SP] [--json]             # the one command that comes next for a story
kf sp-resume [slug] [--from PHASE] [--restart]  # resume an interrupted story (skill `/resume`)
kf quality [--base REF] [--so STAGE...] [--lista]  # the single quality gate (local and CI)
kf docs-check [repo] [--nivel minimo|padrao|completo] [--json] [--changed BASE] [--hook] [--doc ID]  # verify project docs
kf docs-init [repo] [--nivel minimo|padrao|completo] [--only id,id] [--lingua en|pt] [--design] [--dry-run] [--json]  # create the missing project docs with detected facts
kf feature-map check [repo] [--json] [--changed BASE] [--hook]  # verify docs/feature-map.md
kf version                        # print the version
kf sp-preflight [slug] [--repo DIR] [--json] [--fix]  # git/worktree/tools check before a run (skill `/preflight`)
```

| Command | Option | Meaning |
|---|---|---|
| `kf init [repo]` | `--metodo worktree-pr\|worktree-merge\|direto` | Creates the SP, DR and DP folders and detects `test.cmd`; never overwrites. `--metodo` writes `desenvolvimento.metodo`. |
| `kf doctor [repo]` | | Checks the install for that harness and that every SP under the repo's `spRoot` has the 8 sections (not the central SP folder). Prints `handoff: cli\|app (backend)`. rc 0 = ok. |
| | `--fix` | Restores what is missing (same as `init`, nothing overwritten), then re-checks. |
| `kf status [repo]` | | Lists all SPs (TODO, Doing, Done) grouped by program. |
| `kf usage` | `--days N` | Last N days (N > 0). |
| | `--since YYYY-MM-DD` | From that date. Wins over `--days`. |
| | `--source claude,codex` | Transcript stores to read (default: config `sources`, then both). |
| | `--top N` | Sessions in the "top sessions" table (default 5). |
| | `--prices FILE` | Prices JSON (default: config `prices`, then the bundled file). |
| | `--repo DIR` | Where `kaizen.config.json` lives (default `.`). |
| | `--claude-root DIR`, `--codex-root DIR` | Override `~/.claude/projects` / `~/.codex/sessions` (other machines, backups, tests). |
| `kf report` | `--week YYYY-WNN` | ISO week to report (default: last closed week). |
| | `--out DIR` | Output folder (default: config `reportsDir`, then `reports/usage`). |
| | `--print` | Print instead of writing a file. |
| | `--source`, `--prices`, `--repo`, `--claude-root`, `--codex-root` | Same as `usage`. |
| `kf privacy-audit [dir]` | | Scans for personal data (names, local paths, wikilinks). rc 1 on any hit. |
| `kf catalog` | | Runs the tests linked in `docs/catalogo.json` and prints covered/total for edge cases (`EC-NNN`) and use cases (`UC-NNN`). rc 0 only at EC >= 0.9 and UC = 1.0. Run from the repo root. |
| | `--check` | Validates the catalog (unique IDs, no gaps, no empty category, linked test files exist) and that `docs/edge-cases.md` and `docs/use-cases.md` match it. rc 1 on any problem. |
| | `render` | Regenerates `docs/edge-cases.md` and `docs/use-cases.md` from the catalog. |
| | `--json`, `--no-run` | Machine-readable report; count linked tests without running them. |
| | `--file F`, `--root DIR` | Other catalog file or repo root (default `docs/catalogo.json` under `.`). |
| `kf demo` | `--keep` | Runs the whole cycle in a temp git repo: `init`, `sp-new` (gate `node --version`), `sp-move doing`, `sp-gates`, `sp-move done`, `sp-report`. The folder is deleted at the end unless `--keep`. Recording in `docs/assets/demo.cast`. |
| `kf term <sub>` | `michi`, `limpar`, `retomar` | Drives herdr panes: `michi` picks a SP and launches its michi in a new pane (see `kf term michi` below). `limpar` closes orphan panes and state (dry-run unless `--apply`), `retomar` reopens the pane of a Doing SP that has none (both: see `kf term limpar` and `retomar` below). The list of SPs and panes is `kf term-ls`. More: [term.md](term.md). |
| `kf release <sub>` | `plan`, `prepare [--gate CMD]... [--data D] [--base B]`, `publish --confirmo` | Assisted release: `plan` proposes the semver bump from conventional commits since the last `v*` tag (`!`/`BREAKING CHANGE` major, `feat` minor, `fix`/`perf` patch) and the CHANGELOG promotion, read-only; `prepare` creates `agent/release-x-y-z`, bumps `package.json`, promotes `[Unreleased]`, runs the gates (default npm test, ruff, audit, catalog), pushes and opens the PR with the gate proof, never merging; `publish` refuses (rc 3) without the human's `--confirmo`, only creates and pushes the annotated tag (never rewrites a tag, never `npm publish`; the `publish.yml` workflow does it with provenance). Guided by the skill `release`. |
| `kf sp-resume` | `[slug]`, `--from PHASE`, `--restart [--sim]` | Resumes a story interrupted mid-run (Ctrl+C, crash, closed pane) from its journal, never repeating a closed step. No slug: the single orphan, or a list to choose from (rc 2). `--from` restarts at a phase (rc 2 if unknown); `--restart` archives the state after confirmation. A second pane on the same story is refused with the owner named. Runs `kf sp-resume`. Also accepts `--painel` (`kf sp-resume --help`). |
| `kf quality` | `--base REF`, `--so STAGE...`, `--lista`, `--repo R` | The single quality gate, same command locally and in CI. Runs in order: `lint` (ruff), `ratchet`, `strict` (mypy --strict list), `strict-diff`, `testes` (`npm test` with coverage and the `coverageThreshold` limits), `protegidos` (`kf ship-testes-guard`: tests not deleted or weakened) and `cobertura-diff` (`kf sp-cobertura-diff`, `qualidade.coberturaDiff`). Runs every stage and lists the failures; rc 0 all green, 1 any stage red or a tool missing (never skipped silently), 2 usage. Diff stages need `--base` (default `origin/<ramo_principal>`; without any base they are skipped, with an explicit invalid `--base` they fail). Needs ruff, mypy, node and pytest/pytest-cov/hypothesis installed. Runs `core/scripts/kf_quality.py`. |
| `kf sp-preflight` | `[slug]`, `--repo DIR`, `--ramo B`, `--sem-orfao`, `--json`, `--fix` | Read-only preflight: dirty worktree, wrong branch, missing or prunable worktree, merge/rebase half done, branch behind main, orphan story, git/Python missing; each with its `EC-NNN` and the safe fix (see [error-log.md](error-log.md#preflight)). rc 0 clean, 1 problems, 2 usage. `--fix` asks before each safe command and never deletes. Runs `kf sp-preflight`. |
| `kf context-budget` | `--hook` | PostToolUse hook: reads the hook JSON on stdin and, only after `Write`/`Edit` of a file named `CLAUDE.md`, `AGENTS.md` or `MEMORY.md`, runs the startup budget (root: `KF_BUDGET_ROOT`, else the hook `cwd`). Over the limit it prints `additionalContext` naming each file and the excess in bytes; otherwise prints nothing. Never blocks, rc 0 always. Without `--hook`: report and rc 1 on any failure. |
| `kf phase-guard` | (stdin) | PreToolUse hook for `Write`/`Edit`/`MultiEdit`: reads the hook JSON, resolves the current SP from the `agent/<slug-prefix>` branch of the worktree at `cwd` and its `.kaizen/estado/<slug>.json` phase, and denies code files (`rs`, `py`, `js`, `ts`, `toml` outside `knowledge/`, `proofs/`, `.kaizen/`, `plans/`) while the phase is `dr`, `dp`, `report` or `reflect`. `KF_PHASE_GUARD=shadow` (default) appends `<epoch>\t<mode>\t<phase>\t<file>\t<worktree root>` to `~/.local/share/kaizen-flow/phase-guard.log` (override with `KF_PHASE_GUARD_LOG`; it survives worktree cleanup) and returns 0; `enforce` prints the reason on stderr and returns 2; `off` disables it. Missing, corrupt, interrupted or ambiguous state, a non-`agent/` branch and unknown phases allow the write (fail-open). |
| `kf links-check` | `--root DIR`, `--json` | Lists the broken wikilinks of a vault (Obsidian resolution: stem, path relative to the file, path suffix; code spans and placeholder targets ignored). One `file<TAB>target<TAB>fix` line per link, `fix` being the only same-stem path (empty if none); `--json` prints `[[file, target, fix\|null], ...]`. Always rc 0 on a readable root, rc 2 on a bad argument or missing root. Used by `sb health` instead of its Python scan. |

## Workflow commands

Roots come from [`kaizen.config.json`](config.md).

| Command | Usage | Options |
|---|---|---|
| `kf sp-new` | create a story in `sp/TODO` | `--project P` and either `--priority P1..P4` or `--ficheiros N --horas H` (required; the project folder must exist, `init` creates `_default`), `--slug S`, `--modo auto|manual` (michi mode stored as `modo:` in the front matter; default `auto`), `--commit`/`--push`/`--pr auto\|pergunta\|nunca` and `--merge auto\|nunca` (authorizations stored in the front matter; every new story is full auto: all four `auto`, whatever the project; a project listed in `destinos` in `kaizen.config.json` as `vault`, `repo` or an unknown value gets `merge: nunca`, and the method in `desenvolvimento` may restrict commit, push and PR; explicit flags win), `--permissoes all\|nenhuma\|commit,push,pr,merge` (the multiSelect answer of the authoring question: ticked = `auto`, rest = `nunca`; `all` = all four; incoherent sets such as `merge` without `pr` exit 2; wins over the single flags), `--restricoes "text"`, `--gate CMD` (repeatable, run by `kf sp-gates`), `--prova`, `--permitir CMD` (repeatable pre-approved command), `--decisao TEXT` (repeatable, goes to `## Decisões`), `--perfil cauteloso\|normal\|autonomo` with `--max-tentativas N`, `--max-requests N`, `--escalar sim\|nao` (relaunch once at the next model level on a red gate), `--parar-se gate-falha,ambiguidade,ficheiro-fora-de-escopo,custo`, `--escopo GLOBS` / `--fora-de-escopo GLOBS` (comma-separated, no `..`), `--parent SLUG` (the parent must be `kind: program`; the child is appended to its `children:`), `--depends-on A B`, `--program SLUG --children "a,b:a,c:a+b"` (parent + children; `b:a` = b depends on a; `--modo` and the authorizations apply to the parent and every child; `--modo manual` makes the queue stop at each question/commit) Also accepts `--date`, `--docs`, `--michi`, `--origem`, `--passos`, `--sem-aviso-janela`, `--ui` (`kf sp-new --help`). |
| `kf sp-list` | list pending stories | `--all` (include Done), `--status todo\|doing`, `--project P`, `--sort priority\|created\|status`, `--reverse`, `--flat`, `--tree`, `--tree-closed SLUG` (close checklist: rc 0 closed, 1 failures, 2 unknown slug), `--tipo dr\|dp` (lists DRs/DPs by state; replaces `doc-list.py`) Also accepts `--tudo` (`kf sp-list --help`). |
| `kf sp-move` | `<slug> todo\|doing\|done` | `--project P`, `--next` (with `done`: open the next eligible child), `--start` (moves the story and its TODO parents to Doing), `--tipo dr\|dp` (moves a DR/DP; replaces `doc-move.py`) |
| `kf sp-estado` | `<slug\|file.md> [estado]` | `--project P`. Without a state: read-only summary of one story in ≤30 lines: phase, steps, gates, dependencies, last `## Progresso` lines, branch and changed files. With a state (`pendente`, `a-correr`, `pergunta`, `done`, `bloqueado`, `falhou`): records it in the story's queue (`--msg TEXT` for the question or reason, `--fila ID` when the slug is in more than one queue). `--listar [--json]`: active queues and their stories by name (finished queues are hidden; `--todas` shows them). `--migrar [--antigo FILE]`: converts the old single `sp-fila-estado.json` into a queue. `--root DIR` (default `$SP_FILA_ROOT` or `~/.claude/sp-fila`) |
| `kf sp-execucao` | `<parent-slug> [sequencial\|paralelo]` | `--project P`. Reads or sets `execucao:` in a parent story (`kind: program`); without a value prints the current mode (`sequencial` when unset) |
| `kf sp-aprovar` | `<slug> [--programa] --rondas N` | Writes `aprovado:` and `grill:` in the front matter (parent and children with `--programa`); idempotent. `--verificar`: rc 1 if the story is still *por aprovar*. `/michi` in auto refuses stories dated 2026-11-13 or later without `aprovado:` (exception: `origem:`) |
| `kf sp-gates` | `<file.md>` | Runs the `gates:` from the front matter in order, stops at the first red. Each gate: `cmd`, optional `cwd`, `timeout` (default 300 s), `inputs` (globs; unchanged since the last green run = skipped). `--full` forces a run and still records the result. A green result is reused (shown as `cache`) while the command, directory, HEAD, diff and untracked files are identical (gates with `inputs`: while those files are unchanged); a red result is never reused. rc 0 green or no gates, 1 red/timeout, 2 invalid or forbidden gate. Test phase: `--testes <repo> [--sp <SP>] [--timeout N]` runs the `test.cmd` from `<repo>/kaizen.config.json` as a gate (never a command from arguments or the SP body) and logs each attempt under `## Testes` in the SP; rc 0 green, 1 red/timeout, 2 forbidden command, 3 no `test.cmd` (nothing runs, ask the user), 4 `max_tentativas` consecutive failures with `gate-falha` in `parar_se` |
| `kf sp-reflect` | `--sp S --fase F --causa C [--patch FILE]` | One Reflect line without prose: applies the patch with `git apply` (only in an `agent/*` worktree, never on `master`/`main`) and records one `Reflect <fase>: <cause> · patch aplicado · <files>` line in `## Reflect`; without `--patch` records `sem patch` (never blocks). A cause seen twice without a patch is flagged `recorrente 2x` with a warning. rc 0 recorded, 1 patch rejected (SP untouched), 2 usage error |
| `kf sp-fechar` | `<slug>` | Closes a story in one call: gates (after checking the required phases), context budget, `sp-move done`, then `COMMIT_*.md` with an explicit stage. Reuses the green results of `sp-gates` and `kf gate --full` for an identical tree (gates with `inputs` always run). Blocks (RC 1) without `## Prova de done` and `Reflect` lines unless `--sem-prova "reason"` (recorded in the SP). Never commits or pushes. `--project P`, `--next`, `--msg "subject"`, `--sem-budget`, `--sem-testes` (skip the fast tests when the story has no `gates:`), `--sem-fases "reason"` (user-only waiver, recorded in `## Dispensa de fases`), `--sem-commit`, `--commit-dir DIR`. `--check` runs every close check without stopping at the first and without writing to the story, then ends in `READY` (rc 0) or `BLOCKED` (rc 1); gates do run. rc 0 closed, 1 red gate/budget (story stays in Doing), 2 usage error Also accepts `--auto-evidencia`, `--sem-reflect` (`kf sp-fechar --help`). |
| `kf next` | `[SP] [--json]` | Read-only. Says the one command that comes next for an SP, its phase and why. No SP: the one of the current branch, else the only one in Doing (several = rc 1 with the list), else the top TODO, else `nada a fazer` (rc 0). A program answers for its next child. `bloqueio` is what to settle before running the command, with an EC when the repository or the pull request needs repair. JSON keys: `sp`, `fase`, `cmd`, `porque`, `bloqueio{ec,texto}`. rc 1 = unknown SP. |
| `kf fase-check` | `--slug S [--raiz DIR] [--sp FILE]` | Lists the michi phases still missing. Phases: `entender`, `plano`, `fazer`, `verificar`, `ship`. Only `fazer`, `verificar` and `ship` are required; the independent review is dropped with `"review": false` in `kaizen.config.json`. |
| `kf sp-escalao` | propose the size of a task | `--project P --slug S --ficheiros N --horas H` (required), `--priority`, `--risco`, `--escalao` (override); prints the size (pequena, media, grande) and the matching `kf sp-new` command. It writes nothing to the story |
| `kf sp-tempos` | `[--raiz R] [--json]` | Reads the central and local `*.journal.jsonl` (only the root given by `--raiz`) and prints runs, total, share, median and max minutes per phase, plus journals read and open steps; read-only |
| `kf sp-metricas` | `<done-file.md>`, `--reprocessar <date>` | `--reprocessar` recomputes cost, gates and phase hours of the rows since the date; it is idempotent. Otherwise appends one line per closed story (date, project, slug, hours, cost, reflects, gates on first try) to `knowledge/infra/reports/sp-metricas.md`; called by `kf sp-move` on `done`, no-op without that folder. `--excecoes` lists the Done stories closed with `--sem-fases` and their share |
| `kf sp-validate` | `<file>... [--json]` | checks the 8-section contract (every section non-empty), rc 1 on failure; `--json` prints the agent schema `{ok, reason, next}` |
| `kf sp-handoff` | move the story to a fresh context | `--resolve`, `--write PATH --file BODY`, `--launch PATH [--nivel N] [--auto]` (`--nivel`: sends `/model` of that michi level before `/michi`), `--spawn SLUG... [--max N] [--harness claude\|codex\|pi] [--json]` (one pane + worktree per story); see [handoff](handoff.md) |
| `kf sp-loop` | run several SPs in a loop until all are Done; `--program` follows the order of `children:` and the dependencies, and ends with the parent | `start (--sps a,b|--program SLUG|--count N) [--max-attempts N]`, `next`, `fail SLUG [--reason T] [--block]`, `next` also moves an approved TODO SP to Doing, `unblock SLUG`, `status`, `resume`, `stop`, `add SLUG[,SLUG]` or `add --sps a,b`, `check` (Stop hook); `--root`, `--state-dir` Also accepts `--delay`, `--report-dir` (`kf sp-loop --help`). |
| `kf handoff` | same for a free conversation | `--write --slug S --file BODY`, `--launch PATH [--auto] [--dry-run] [--agent claude\|pi]` (default from `PI_CODING_AGENT`; pi sends `/new`), `--consume PATH` (prints, then deletes), `--stats [--days N]` (cost of resuming); see [handoff](handoff.md) |
| `kf handoff-resume` | SessionStart hook: after a manual `/new` (or `/clear`), gives the session the handoff of its own pane and only names the others | run by the hook, no flags; ignores `*-pendentes.md` and handoffs older than 12 h |
| `kf sp-autor` | `--sp SP.md --semente F` or `--lote MANIFESTO` | writes a story in its own pane (`sp-autor` model from `kf modelos`): reads and deletes the seed, then notifies the origin pane with the SP path; `--cwd DIR` defaults to the vault root. `--lote`: manifest with `sp\|seed` lines; fills them one at a time (the next pane starts when the previous ends; a pane that ends in a failed state or one over `--max-espera` seconds (default 3600, must be >= 0) does not stop the batch, but a launch error such as a missing seed stops it, as in the Python original); each line is printed as it is produced; run in the background Also accepts `--modelos`, `--papel`, `--sem-aviso-janela` (`kf sp-autor --help`). |
| `kf modelos` | model and effort per role (`michi-exec`, `michi-leve`, `sp-autor`...) | `get ROLE [--cadeia]`, `michi LEVEL`; used by `sp-handoff --spawn`, `kf sp-autor` and the light michi phases 9-10 |
| `kf context-guard` | hook: measures the session context | `--transcript PATH [--limit N]` prints `<tokens> <ok\|aviso\|limite>`; `--tokens N [--limit N \| --local] [--handoff]` measures a token count directly (`--local` reads `local_limits.context` from `.claude/modelos.json`, `--handoff` prints `handoff` at `local_limits.handoff` tokens, default 72.5% of the limit; `local_limits.warn` sets the warning; `KF_LOCAL=1` makes the hook use the same limits); without arguments it runs as a hook (JSON on stdin). Harness-neutral input: `--tokens N` or `--stdin-json` (stdin `{"tokens": N}`); `--transcript` is one adapter. With no measurement, `--estimar [--slug S] [--ficheiro FILE]` divides by 4 the bytes of the session journal plus the touched files (git changes by default) and appends `estimado`. Limit order: `--limit`/`--limite`, `pi.contexto_efetivo` with `--local`, `KF_CONTEXT_LIMIT` (then `CLAUDE_CONTEXT_LIMIT`), `context.limit` in `.claude/modelos.json`, default 300000 (115000 with an active loop, 150000 when it is `sp-loop`), warning at `max(80% of the limit, limit − 15000)`; `--json` prints the agent schema `{ok, reason, next}` (always rc 0; the `ok` field carries the state) |
| `kf ask-guard` | `(--message TEXT \| --transcript PATH) [--json]` | blocks a turn ending in a yes/no question without `AskUserQuestion`; rc 0 ok, 1 block; `--json` prints the agent schema `{ok, reason, next}`; without arguments it runs as a deprecated Stop hook (JSON on stdin) |
| `kf perguntar` | `--pergunta T --opcao A --opcao B [--recomendada A] [--default A] [--multipla] [--auto] [--esperar]` | asks a decision in plain text and registers it as pending (`KF_QUESTION_DIR`, else `$XDG_STATE_HOME/kaizen-flow/questions`); the recommended option is listed first. A question never expires: without an answer it stays pending. In a loop or with `--auto` it takes the default or the recommended option at once; rc 3 when neither exists, rc 2 usage |
| `kf resposta` | `<value> [--id ID]`, `--ler [--id ID]`, `--listar` | records the answer (option number or free text), reads it (rc 1 while pending) or lists pending questions; `--id` is required when several are pending |
| `kf auditar` | local diff scan | `--repo R`, `--base REF` (default `HEAD`), `--criar-sps --project P [--prefixo S]` (one story per finding), `--relatorio FILE`. Scans added lines only for injection, unsafe paths, secrets and sloppy error handling; no network, never opens secret files. rc 0 clean, 1 findings Also accepts `--no-baseline` (`kf auditar --help`). |
| `kf sp-cobertura-diff` | diff coverage | `--repo R`, `--base REF` (default `HEAD`), `--cobertura F...` (lcov, coverage.py JSON or Cobertura XML; default `coverage/lcov.info`, `coverage.json`, `python.xml`), `--limiar N` (default `qualidade.coberturaDiff`, 85). Coverage of the lines the diff adds, same diff parser as `kf auditar added-lines`; skips tests, docs, config and non-executable lines. Reads existing reports, no network. rc 0 at or above the threshold (or no code lines), 1 below, 2 report missing or unreadable |
| `kf quality-ratchet` | complexity/type ratchet | `--repo R`, `--baseline F`, `--so ruff\|mypy`, `--atualizar`; ruff C901/PLR0911/0912/0913/0915 + mypy vs `quality-baseline.json` (only goes down); rc 0/1/2 Also accepts `--diff`, `--strict-lista` (`kf quality-ratchet --help`). |
| `kf pr-corpo` | `<sp.md> --review <estado.json>` | builds the PR body from the story, the audit report (`--auditoria FILE`) and the review verdict; the Proof section also gets a `Docs-check: ...` line from `kf docs-check --changed <base> --json` (pending when the base is missing or the tool is unavailable, never fails); `--repo R`, `--titulo T`; `--criar` opens the PR with `gh` according to the story's `pr:` (`auto` creates, `pergunta` exits 3, `nunca` exits 4). rc 2 review not approved, 5 body incomplete Also accepts `--pacote`, `--sem-review`, `--url-base` (`kf pr-corpo --help`). |
| `kf pr-watch` | `<n\|URL> [--repo R] [--intervalo S] [--max-min M] [--uma-vez]` | watches a PR by polling `gh pr view` (read-only, every 60 s) and prints one line per state change (`erro` with check name and URL, `conflito`, `pendente`, `aguarda-review`, `pronto`, `merged`). Stops at ready/merged (rc 0), closed (2), error (5) or conflict (6); rc 3 time limit, 4 `gh` failing |
| `kf doc-list` | `dr\|dp` | `--all`, `--root R`. Lists DR/DPs by state; without `--root` the root resolves via `KF_ROOT` → git toplevel → repo marker; outside a repository, rc 2 |
| `kf doc-move` | `dr\|dp <slug> todo\|doing\|done` | `--root R`. Moves a DR/DP and rewrites its frontmatter; same root resolution as `kf doc-list` |
| `kf hooks` | `fire <event> --slug S --project P [--de X --para Y]` | runs the commands of [`kaizen-hooks.json`](config.md#kaizen-hooksjson) for a michi/SP event (`sp.created`, `sp.moved`, `michi.phase.start`, `michi.phase.end`, `michi.gate.failed`, `michi.commit`, `michi.closed`); blocking ones run before (rc != 0 or timeout aborts), informative ones after (a failure only warns); the command comes from the config file, never from the SP |
| `kf skill-cut` | `<skill> <heading> <ref> --title T [--numbered]` | moves the blocks of a `SKILL.md` section into `references/`, leaving a one-line index per block; writes only if the block counts match |

Bad input (invalid `--since`/`--week`/`--days`, malformed prices or `settings.json`) stops with a one-line message and a non-zero exit; unreadable transcript lines or files are skipped, never fatal.

## Other commands

`kf <command> --help` shows every option.

### Stories and plans

| Command | What it does |
|---|---|
| `kf sp-report` | Build the final report of an SP from gates and git |
| `kf sp-resumo` | Print the approval summary of an SP |
| `kf sp-gates-parse` | Parse the gates of an SP file as JSON |
| `kf sp-forbidden` | Check a command against the forbidden-command list |
| `kf sp-provas` | List the proofs recorded for an SP |
| `kf sp-prova` | Record a proof file for an SP (copies bytes into sp/proofs/) |
| `kf sp-migrate` | Migrate a project's SPs to the central folder |
| `kf sp-arquivar` | Archive named Done SPs to the vault |
| `kf sp-organize` | Organize SP folders by project and state |
| `kf sp-janela` | Measure SP window thresholds from handoff history |
| `kf dr-check` | Check that a Research Brief has sources |
| `kf plan-validate` | Validate a plan file (phases, Risks, Out of Scope, Cortes) and its gates |

### Sessions and loops

| Command | What it does |
|---|---|
| `kf michi-checkpoint` | Save or restore a work checkpoint |
| `kf michi-handoff-auto` | Automatic handoff between michi sessions |
| `kf loop-handoff` | Hand a loop over to a new session |
| `kf loop-state` | Read or write the state of a loop |
| `kf painel` | Set the panel state or record a heartbeat without hooks |
| `kf pane` | Open, list, send to and close panes |
| `kf herdr` | Drive herdr panes and workspaces |
| `kf herdr-spike-agent` | Spike agent launcher for herdr |
| `kf tab-title` | Set the terminal tab title |

### Quality and measurement

| Command | What it does |
|---|---|
| `kf perf` | Measure kf command latency and guard against regressions |
| `kf test` | Run the test suites of the repo |
| `kf pr-fechar` | Close out a pull request |
| `kf ci-watch` | Watch a PR CI: cancel stuck jobs, classify REAL/FLAKY, stop at --max-iter |
| `kf ci-watch <pr> --flakes FILE` | Known flaky jobs come from `flakes.toml` and are rerun up to 2 times; a real failure stops at once |
| `kf 1000x` | Improvement loop with speed, prune, prop and prove modes |
| `kf eval` | Measure skill activation on fixed phrases |
| `kf eval --ativacao [skill]` | Runs the fixed phrases of `casos/ativacao.toml` against the repository skills and reports which skill each one opens; rc 1 below the threshold |
| `kf ship-proof` | Fail when a Done SP of a code repo has no merged PR in its Report |
| `kf ship-testes-guard` | Fail when the owner's tests were weakened in a diff |
| `kf neutralidade` | Fail when the core names a harness or model |
| `kf parity` | Check CLAUDE and AGENTS parity |
| `kf error-log` | Show or summarise the local script failure log |
| `kf bottlenecks` | Bottleneck report from session transcripts |
| `kf wait` | Block until a file, pid, PR checks or command is ready |
| `kf log-resumo` | Summarise a CI log to the configured window |

### Vault and repo upkeep

| Command | What it does |
|---|---|
| `kf link` | Link the kaizen-flow core into a vault, or check it |
| `kf health` | Vault health summary |
| `kf pendentes` | List pending items of the vault |
| `kf closeout` | Verified end-of-session check: done, pending and decisions |
| `kf config` | Read project configuration |
| `kf estado-migrar` | Copy vault .kaizen/estado to the global state dir |
| `kf engine` | Edit structured fields of vault files |
| `kf disco` | Disk usage and cleanup of agent sessions |
| `kf deploy-commit-hook` | Deploy the commit-msg hook to all vault repos |
| `kf sb-worktree` | Manage vault worktrees |
| `kf wt-curator` | Review and clean stale worktrees |
| `kf auto-commit` | Stage and commit with an explicit message |
| `kf secret-scan` | Scan staged changes or a range for secrets |
| `kf env-scrub` | Scrub secrets from the environment of a command |
| `kf self-update` | Update the kf binary |

### Project docs

| Command | What it does |
|---|---|
| `kf docs-spec` | List the project docs standard by level or detect the project kind |
| `kf docs-for` | List the docs and line ranges to read for a task, SP or paths |
| `kf docs-profile` | Show gates, hard rules, out-of-scope and the suggested profile of a repo |
| `kf docs-bench` | Measure files read before the first edit and compare A/B runs of the docs experiment |

### Hooks (run by the harness, not by hand)

| Command | What it does |
|---|---|
| `kf guard` | Guard against dangerous git operations |
| `kf push-guard` | Hook that blocks unsafe pushes |
| `kf skills-mirror` | PostToolUse hook that warns when .claude/skills differs from core/skills |
| `kf sp-validate-hook` | Deprecated alias: PostToolUse hook that validates an edited SP (reads JSON on stdin); use kf sp-validate |
| `kf sp-close-guard` | PreToolUse hook that blocks kf sp-fechar while the SP lacks phases, proof, reflect, docs or decisions |
| `kf skill-fase-aviso` | Hook that warns when a phase skill was not loaded |
| `kf notes-hook` | Hook that updates the daily notes |
| `kf ask-loop-block` | Hook that blocks questions inside loops |
| `kf avisos-hook` | Hook that surfaces pending warnings |
| `kf kf-painel-hook` | Hook that tracks the state of the agent panel |
| `kf da-stop` | Stop handling for the deep-acting phase |
| `kf inflight` | Record running Bash commands and report the ones a closed session left unfinished |
| `kf slow-cmd` | Hook that flags commands slower than 90 s |
| `kf herdr-panes-check` | Check herdr pane sprawl against the tab limit |

### Personal study helpers

| Command | What it does |
|---|---|
| `kf amata-ai` | AMATA AI exam helper |
| `kf amata-cas-lint` | Lint CAS solver output |
| `kf amata-et` | AMATA ET step-by-step helper |
| `kf amata-pi` | AMATA PI step-by-step helper |
| `kf amata-sessao` | AMATA study session helper |

### `kf term-ls`

One line per SP of every queue (`~/.claude/sp-fila`, `SP_FILA_ROOT`), read-only: it never writes state or closes panes.

```
PAINEL  SP        FASE   ESTADO             FILA
7       slug-a    DA     a-correr           prog-a
8       slug-b    gates  pergunta (morto)   prog-a
-       slug-c    -      pendente           prog-a
```

- `--fila X` lists only queue `X`; `--json` prints a list of `{painel, slug, fila, fase, estado, pergunta, vivo}` (stable contract; `vivo` is `vivo`, `morto` or `null`).
- `morto`: an active SP (`a-correr`, `pergunta`) whose pane is not in the backend (herdr or background, from `painelBackend`). Finished SPs without a pane are not flagged.
- Without a backend (outside herdr) or when it fails or exceeds 5 s, a warning goes to stderr and `vivo` stays `null`; the list still prints (rc 0).
- Skeleton of the state fields: `docs/estado-paineis.md`.

### `kf term michi`

A picker with a preview and a confirmation before anything starts. `michi` lists the eligible SPs (TODO/Doing, not a program, every `depends_on` in Done: the same rule as `sp-list`, Doing first).

```
1) slug-a
2) slug-b
número (q cancela): 2
--- slug-b ---
## 1. Role ...            (SP body without frontmatter, first 30 lines)
lançar michi de slug-b num painel novo? [s/N] s
lançado michi de slug-b no painel 42
```

- Only `s`/`sim`/`y`/`yes` launches; empty, `n`, `q` or anything else cancels and touches nothing. `--sim` is the explicit confirmation when there is no terminal.
- `--slug SP` skips the list but still previews and confirms; a SP that is not eligible exits 2.
- The pane is named by the SP slug.
- herdr keeps at most 2 panes per tab: the new pane splits to the right only when the launching tab has 1 pane, otherwise it opens in a new tab of the same workspace.
- Without a backend (outside herdr) it prints the equivalent command and exits 0. A launch that fails exits 1 with the cause; a pane title that fails is only a warning.

### `kf term limpar` and `kf term retomar`

`limpar` is a dry-run by default: it lists what it would do and what it protects. Only `--apply` (plus a confirmation `s`/`sim`/`y`/`yes`, or `--sim` without a terminal) executes.

- Actions: `fechar-painel` (SP done, pane alive, clean worktree), `estado-orfao` (active state without a pane: set to `bloqueado`), `remover-fila` (every SP done and nothing protected).
- Protected: the current pane (`HERDR_PANE_ID`), active SPs, `falhou`/pending ones, and dirty or unverified worktrees.
- Without a backend (outside herdr) it warns on stderr and does nothing.

`retomar` lists the Doing SPs (not programs) without a live pane, shows the pending handoffs `*-<slug>.md` of each one, asks for confirmation and reopens the michi in a new pane through `kf michi-handoff-auto`.

- `--slug SP` skips the list but still confirms; `--sim` is the explicit confirmation without a terminal.

`kf gate --full` always runs the `gate.full` commands and records each result for `sp-gates` and `sp-fechar` to reuse. With one SP in Doing for the checkout, a green `gate --full`, `auditar --base <ref>`, `ci-watch` or `pr-fechar --sp <slug>` also records its own phase in the SP journal; phases without a proving command use `kf sp-journal done --fase F --evidencia E`. Without `--raiz`, `kf sp-journal` writes in the SP worktree, else at the root of the current git repo, and in the current folder only outside one; `KF_ROOT` is ignored.

`kf sp-revisor --sp S --achados F [--base B] [--cwd D]` runs the independent review in a read-only `claude -p` process and blocks until it ends (default `--timeout 900`), so run it in the background. Without `--base` it compares with the main branch of the repo in `--cwd` (or the current folder): `desenvolvimento.ramo_principal` from the main checkout's config, else a local `main`, else `master`; when there is none it exits 2 and asks for `--base`. The model is fixed: any `revisor` role other than `claude-opus-5-6` / `medium` without fallback is refused. The session id is printed at the start; open it later with `claude --resume <id>`. rc 0 = valid review (findings in F, empty when clean), 1 = the review failed, 2 = usage or config, 3 = timeout; on any failure an earlier F is deleted, so it can never read as an approval. A path that holds anything other than findings is refused with rc 2 and left alone. Run `kf auditar ciclo` only after rc 0.

`kf gate --mutate <sp> [--budget S] [--max-mutants N] [--json]`: mutation check dos gates do SP sobre o seu `escopo:`; rc 2 = gate fraco (bloqueia `kf sp-fechar`). Ver `docs/testes.md`.
