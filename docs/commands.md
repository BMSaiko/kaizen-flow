# Command reference

`[repo]` defaults to the current directory. `--harness` defaults to `claude`. Errors stop with one line and a non-zero exit.

```sh
kaizen init [repo] [--harness claude|codex|agents-md|opencode|cursor|gemini]
kaizen doctor [repo] [--harness h] [--fix]
kaizen status [repo]                  # pending SPs
kaizen usage [--days N | --since YYYY-MM-DD] [--source claude,codex] [--top N]
kaizen report [--week YYYY-WNN] [--out DIR] [--print]
kaizen audit [dir]                    # fails if personal data leaks into the repo
kaizen catalog [render] [--check] [--json] [--no-run]  # edge case / use case coverage
kaizen demo [--keep]                  # runs the SP cycle in a temp repo
kaizen demo --factory [--keep]        # proves the software factory offline (fakes)
kaizen term ls [--json] [--fila X]|fila|michi|limpar|retomar|orq  # terminal panes
kaizen ds init <project>|validate|export  # design system (DESIGN.md + DTCG tokens)
kaizen vision init <project>|validate|resumo|decompor  # VISION.md: the factory's intake (goal, criteria, budget)
kaizen factory run|status|stop|step|approve|pause|resume|skip|takeover <project>  # the factory, autonomous or by hand: VISION -> backlog -> queue -> gates -> merge -> reflect
kaizen resume [slug] [--from PHASE] [--restart]  # resume an interrupted story (skill `/resume`)
kaizen quality [--base REF] [--so STAGE...] [--lista]  # the single quality gate (local and CI)
kaizen preflight [slug] [--repo DIR] [--json] [--fix]  # git/worktree/tools check before a run (skill `/preflight`)
```

| Command | Option | Meaning |
|---|---|---|
| `kaizen init [repo]` | `--harness claude\|codex\|agents-md\|opencode\|cursor\|gemini` | Which adapter to install. `claude`: `.claude/` skills, commands, hooks. `codex`: `.agents/skills/`, `.kaizen/commands/`, `AGENTS.md` block. `opencode`: `.opencode/skills/`, `.opencode/commands/`, `AGENTS.md` block. `cursor`: `.cursor/skills/`, `.kaizen/commands/`, always-on rule `.cursor/rules/kaizen-flow.mdc`. `gemini`: `.gemini/skills/`, `.gemini/commands/*.toml`, `GEMINI.md` block. `agents-md`: `AGENTS.md` block + scripts only. Never overwrites; re-running is safe. Also creates the example project folder `knowledge/projects/kaizen/_default/{sp,dr,dp}/{TODO,Doing,Done}`. |
| `kaizen doctor [repo]` | `--harness h` | Checks the install for that harness, that Python 3 runs the scripts, and that every SP has the 8 sections. Prints `handoff: cli\|app (backend)`. rc 0 = ok. |
| | `--fix` | Restores what is missing (same as `init`, nothing overwritten), then re-checks. |
| `kaizen status [repo]` | | Lists all SPs (TODO, Doing, Done) grouped by program. |
| `kaizen usage` | `--days N` | Last N days (N > 0). |
| | `--since YYYY-MM-DD` | From that date. Wins over `--days`. |
| | `--source claude,codex` | Transcript stores to read (default: config `sources`, then both). |
| | `--top N` | Sessions in the "top sessions" table (default 5). |
| | `--prices FILE` | Prices JSON (default: config `prices`, then the bundled file). |
| | `--repo DIR` | Where `kaizen.config.json` lives (default `.`). |
| | `--claude-root DIR`, `--codex-root DIR` | Override `~/.claude/projects` / `~/.codex/sessions` (other machines, backups, tests). |
| `kaizen report` | `--week YYYY-WNN` | ISO week to report (default: last closed week). |
| | `--out DIR` | Output folder (default: config `reportsDir`, then `reports/usage`). |
| | `--print` | Print instead of writing a file. |
| | `--source`, `--prices`, `--repo`, `--claude-root`, `--codex-root` | Same as `usage`. |
| `kaizen audit [dir]` | | Scans for personal data (names, local paths, wikilinks). rc 1 on any hit. |
| `kaizen catalog` | | Runs the tests linked in `docs/catalogo.json` and prints covered/total for edge cases (`EC-NNN`) and use cases (`UC-NNN`). rc 0 only at EC >= 0.9 and UC = 1.0. Run from the repo root. |
| | `--check` | Validates the catalog (unique IDs, no gaps, no empty category, linked test files exist) and that `docs/edge-cases.md` and `docs/use-cases.md` match it. rc 1 on any problem. |
| | `render` | Regenerates `docs/edge-cases.md` and `docs/use-cases.md` from the catalog. |
| | `--json`, `--no-run` | Machine-readable report; count linked tests without running them. |
| | `--file F`, `--root DIR` | Other catalog file or repo root (default `docs/catalogo.json` under `.`). |
| `kaizen demo` | `--keep` | Runs the whole cycle in a temp git repo: `init`, `sp-new` (gate `node --version`), `sp-move doing`, `sp-gates`, `sp-move done`, `sp-report`. The folder is deleted at the end unless `--keep`. Recording in `docs/assets/demo.cast`. `--factory` runs instead the software-factory proof (see [factory.md](factory.md)). |
| `kaizen term <sub>` | `ls`, `fila`, `michi`, `limpar`, `retomar`, `orq` | Drives WezTerm panes through `scripts/painel_backend.py` and `scripts/wez.py`: `ls` lists SPs with pane, michi phase, state and queue (see below), `fila` picks a program and runs its SP queue in a new pane, `michi` picks a SP and launches its michi in a new pane (both: see `kaizen term fila|michi` below). `limpar` closes orphan panes and state (dry-run unless `--apply`), `retomar` reopens the pane of a Doing SP that has none (both: see `kaizen term limpar` and `retomar` below). `orq` opens the orchestrator pane (see `kaizen term orq` below). Optional WezTerm keys: [term.md](term.md). |
| `kaizen vision <sub>` | `init <project> [--dir D] [--force]`, `validate <VISION.md>`, `resumo <VISION.md>`, `decompor <VISION.md> [--repo R] [--gate CMD] [--priority P] [--dry-run]` | The factory's intake: one `VISION.md` per target project (stdlib only). `init` writes `<project>/VISION.md` with frontmatter (`projeto`, `ui: sim\|nao`, `stack`, `design_system`, `orcamento`) and the sections Goal, Users, Success criteria, Constraints, Non-goals, Milestones, all as `TBD`. `validate` exits 0 only when nothing is a placeholder, `ui` is `sim` or `nao`, `ui: sim` names a `design_system`, `orcamento` has a number and every `- [ ]` criterion carries a command in backticks or starts with `Observação:`; rc 1 lists what is missing. `resumo` prints a one-screen summary of a valid file. `decompor` turns a valid file into a program of SPs in `sp/TODO` (mother + one child per milestone, acyclic dependencies, `modo: auto`, executable gates, `ui: sim` with a sketch; idempotent; see `references/decompor.md`). Guidance: skill `vision` and `core/skills/super-prompt/references/visao.md`. |
| `kaizen factory <sub> <project>` | `run [--visao F] [--repo R] [--dir D] [--release-feito] [--manual\|--auto]`, `status`, `stop`, `step`, `approve [--so a,b]`, `pause\|resume\|skip\|takeover <sp>` | The autonomous loop for one project (stdlib only): decomposes the `VISION.md` when there is no backlog, launches the queue, and per story waits for green `qualidade` gates, merges only with CI green (`pr_fechar`, never `--admin`), reflects at the end of each milestone and goes on. A red gate creates one correction story; a second red gate on it pauses. Pauses cleanly (rc 3, resumable with `run`) on `orcamento` (`kaizen.config.json`), `gate-bloqueado`, `release` (resume with `--release-feito`; never tags or publishes), `visao-invalida` or `parado` (`stop`). State in `.kaizen/factory/<project>.json`, log `factory.log.jsonl` (slugs, phases, numbers only), one factory per project (lock, rc 4). Manual mode (`run --manual`, recipes in `factory-manual.md`) keeps gates and budget and only drops the autonomy: pauses with `aguarda-aprovacao`, `passo` or `manual`. |
| `kf_release.py <sub>` (script) | `plan`, `prepare [--gate CMD]... [--data D] [--base B]`, `publish --confirmo` | Assisted release (stdlib only): `plan` proposes the semver bump from conventional commits since the last `v*` tag (`!`/`BREAKING CHANGE` major, `feat` minor, `fix`/`perf` patch) and the CHANGELOG promotion, read-only; `prepare` creates `agent/release-x-y-z`, bumps `package.json`, promotes `[Unreleased]`, runs the gates (default npm test, ruff, audit, catalog), pushes and opens the PR with the gate proof, never merging; `publish` refuses (rc 3) without the human's `--confirmo`, only creates and pushes the annotated tag (never rewrites a tag, never `npm publish`; the `publish.yml` workflow does it with provenance). The factory's `release` pause points here; guided by the skill `release`. |
| `kaizen ds <sub>` | `init <project> [--primaria #hex] [--neutra #hex] [--force]`, `validate [--dir D]`, `export [--dir D] [--out D]` | Per-project design system, stdlib only. `init` writes `DESIGN.md` and `design/tokens.json` (W3C DTCG: semantic colour roles for light and dark picked to pass contrast, type, 4/8 spacing, radii, shadows, motion, breakpoints). `validate` checks the DTCG schema, `{alias}` references, WCAG 2.2 AA contrast (4.5:1 text, 3:1 UI) on declared pairs and scale consistency; rc 1 lists failures. `export` writes `tokens.css` (custom properties, light and dark) and `tailwind.preset.js`, refusing invalid tokens. Guidance: the `design-system` skill. |
| `kaizen resume` | `[slug]`, `--from PHASE`, `--restart [--sim]` | Resumes a story interrupted mid-run (Ctrl+C, crash, closed pane) from its journal, never repeating a closed step. No slug: the single orphan, or a list to choose from (rc 2). `--from` restarts at a phase (rc 2 if unknown); `--restart` archives the state after confirmation. A second pane on the same story is refused with the owner named. Runs `scripts/sp-resume.py`. |
| `kaizen quality` | `--base REF`, `--so STAGE...`, `--lista`, `--repo R` | The single quality gate, same command locally and in CI. Runs in order: `lint` (ruff), `ratchet`, `strict` (mypy --strict list), `strict-diff`, `testes` (`npm test` with coverage and the `coverageThreshold` limits), `protegidos` (`kf_ship_testes_guard.py`: tests not deleted or weakened) and `cobertura-diff` (`sp-cobertura-diff.py`, `qualidade.coberturaDiff`). Runs every stage and lists the failures; rc 0 all green, 1 any stage red or a tool missing (never skipped silently), 2 usage. Diff stages need `--base` (default `origin/<ramo_principal>`; without any base they are skipped, with an explicit invalid `--base` they fail). Needs ruff, mypy, node and pytest/pytest-cov/hypothesis installed. Runs `core/scripts/kf_quality.py`. |
| `kaizen preflight` | `[slug]`, `--repo DIR`, `--ramo B`, `--sem-orfao`, `--json`, `--fix` | Read-only preflight: dirty worktree, wrong branch, missing or prunable worktree, merge/rebase half done, branch behind main, orphan story, git/Python missing; each with its `EC-NNN` and the safe fix (see [error-log.md](error-log.md#preflight)). rc 0 clean, 1 problems, 2 usage. `--fix` asks before each safe command and never deletes. Runs `scripts/sp-preflight.py`. |
| `kaizen sync` | `--to-vault [--check] [--force]`, `--from-vault [--check] [--dry-run] [--only <path>] [--stamp]` | Maintainers only. `--to-vault` writes `core/` into the vault (`KAIZEN_SOURCE`), filling the `{{...}}` markers from its `kaizen.config.json` and refusing pieces edited there since the last sync (`--force` overwrites); `--check` lists differences without writing. `--from-vault` is the old direction (vault → `core/`), kept for the transition with a warning: it never deletes from `core/`, only updates pieces present on both sides (new ones need `--only <path>`), restores the `{{...}}` markers, and refuses to run on the main checkout, with uncommitted `core/` changes, or if personal data would remain (`--dry-run` lists what would change). Not needed by users. |

## Workflow scripts (installed in `scripts/`)

Run with `python scripts/<name>.py`. Roots come from [`kaizen.config.json`](config.md).

| Script | Usage | Options |
|---|---|---|
| `sp-new.py` | create a story in `sp/TODO` | `--project P --priority P1..P3` (required; the project folder must exist, `init` creates `_default`), `--slug S`, `--modo auto|manual` (michi mode stored as `modo:` in the front matter; default `auto`), `--commit`/`--push`/`--pr auto\|pergunta\|nunca` and `--merge auto\|nunca` (authorizations stored in the front matter; the default comes from the project's destination — vault: commit+push, no PR/merge; kaizen-flow: all `auto`; code repo: commit+push+PR, no merge — overridable with `destinos` in `kaizen.config.json`; explicit flags win), `--permissoes all\|nenhuma\|commit,push,pr,merge` (the multiSelect answer of the authoring question: ticked = `auto`, rest = `nunca`; `all` = all four; incoherent sets such as `merge` without `pr` exit 2; wins over the single flags), `--restricoes "text"`, `--gate CMD` (repeatable, run by `sp-gates.py`), `--prova`, `--permitir CMD` (repeatable pre-approved command), `--decisao TEXT` (repeatable, goes to `## Decisões`), `--perfil cauteloso\|normal\|autonomo` with `--max-tentativas N`, `--max-requests N`, `--escalar sim\|nao` (relaunch once at the next model level on a red gate), `--parar-se gate-falha,ambiguidade,ficheiro-fora-de-escopo,custo`, `--escopo GLOBS` / `--fora-de-escopo GLOBS` (comma-separated, no `..`), `--parent SLUG` (the parent must be `kind: program`; the child is appended to its `children:`), `--depends-on A B`, `--program SLUG --children "a,b:a,c:a+b"` (parent + children; `b:a` = b depends on a; `--modo` and the authorizations apply to the parent and every child; `--modo manual` makes the queue stop at each question/commit) |
| `sp-list.py` | list pending stories | `--all` (include Done), `--status todo\|doing`, `--project P`, `--sort priority\|created\|status`, `--reverse`, `--flat`, `--tree`, `--tree-closed SLUG` (close checklist: rc 0 closed, 1 failures, 2 unknown slug), `--tipo dr\|dp` (lists DRs/DPs by state; replaces `doc-list.py`), `--sem-envelhecer` (on start it also prints, in dry-run, the stories `sp-envelhecer.py` would raise; skipped with `--root`) |
| `sp-move.py` | `<slug> todo\|doing\|done` | `--project P`, `--next` (with `done`: open the next eligible child), `--start` (moves the story and its TODO parents to Doing), `--tipo dr\|dp` (moves a DR/DP; replaces `doc-move.py`) |
| `sp-estado.py` | `<slug\|file.md> [estado]` | `--project P`. Without a state: read-only summary of one story in ≤30 lines: phase, steps, gates, dependencies, last `## Progresso` lines, branch and changed files. With a state (`pendente`, `a-correr`, `pergunta`, `done`, `bloqueado`, `falhou`): records it in the story's queue (`--msg TEXT` for the question or reason, `--fila ID` when the slug is in more than one queue). `--listar [--json]`: active queues and their stories by name (finished queues are hidden; `--todas` shows them). `--migrar [--antigo FILE]`: converts the old single `sp-fila-estado.json` into a queue. `--root DIR` (default `$SP_FILA_ROOT` or `~/.claude/sp-fila`) |
| `sp-execucao.py` | `<parent-slug> [sequencial\|paralelo]` | `--project P`. Reads or sets `execucao:` in a parent story (`kind: program`); without a value prints the current mode or `por escolher` |
| `sp-resumo.py` | `<slug>` | `--project P`. Read-only one-screen summary (≤40 lines, 100 columns) to approve a story: Quê · Porquê · Forma · Limites · Prova · Destino; a parent adds its children, `ui: sim` shows `## Esboço`. rc 1 when a section has no matter |
| `sp-aprovar.py` | `<slug> [--programa] --rondas N` | Writes `aprovado:` and `grill:` in the front matter (parent and children with `--programa`); idempotent. `--verificar`: rc 1 if the story is still *por aprovar*. `/sp-fila` and `/michi` in auto refuse stories dated 2026-11-13 or later without `aprovado:` (exception: `origem:`) |
| `sp-gates.py` | `<file.md>` | Runs the `gates:` from the front matter in order, stops at the first red. Each gate: `cmd`, optional `cwd`, `timeout` (default 300 s), `inputs` (globs; unchanged since the last green run = skipped). `--full` ignores the cache. rc 0 green or no gates, 1 red/timeout, 2 invalid or forbidden gate. Test phase: `--testes <repo> [--sp <SP>] [--timeout N]` runs the `test.cmd` from `<repo>/kaizen.config.json` as a gate (never a command from arguments or the SP body) and logs each attempt under `## Testes` in the SP; rc 0 green, 1 red/timeout, 2 forbidden command, 3 no `test.cmd` (nothing runs, ask the user), 4 `max_tentativas` consecutive failures with `gate-falha` in `parar_se` |
| `sp-fechar.py` | `<slug>` | Closes a story in one call: gates, context budget, `sp-move done`, then `COMMIT_*.md` with an explicit stage. Blocks (RC 1) without `## Prova de done` and `Reflect` lines unless `--sem-prova "reason"` (recorded in the SP). Never commits or pushes. `--project P`, `--next`, `--msg "subject"`, `--sem-budget`, `--sem-testes` (skip the fast tests when the story has no `gates:`), `--sem-commit`, `--commit-dir DIR`. rc 0 closed, 1 red gate/budget (story stays in Doing), 2 usage error |
| `sp-escalao.py` | propose the size of a task | `--project P --slug S --ficheiros N --horas H` (required), `--priority`, `--risco`, `--escalao` (override); prints the size (pequena, media, grande) and the matching `sp-new.py` command |
| `sp-envelhecer.py` | `[--apply] [--hook]` | Raises the priority of TODO/Doing stories idle for 14 days (P3 to P2) and 28 days (P2 to P1); never lowers it; skips stories blocked by unmet `depends_on`. Dry-run by default; `--hook` applies at most once a day (SessionStart) |
| `sp-metricas.py` | `<done-file.md>` | Appends one line per closed story (date, project, slug, hours, cost, reflects, gates on first try) to `knowledge/infra/reports/sp-metricas.md`; called by `sp-move.py` on `done`, no-op without that folder |
| `sp-validate.py` | `<file>...` | checks the 8-section contract (every section non-empty), rc 1 on failure |
| `sp-organize.py` | tidy stories into program folders | `--project P`, `--apply` (default is a dry run) |
| `sp-handoff.py` | move the story to a fresh context | `--resolve`, `--write`, `--launch [--nivel N]` (`--nivel`: sends `/model` of that michi level before `/michi`), `--spawn SLUG...` (one pane + worktree per story); see [handoff](handoff.md) |
| `handoff.py` | same for a free conversation | `--write`, `--launch`, `--consume`; see [handoff](handoff.md) |
| `handoff_resume.py` | SessionStart hook: after a manual `/clear`, resumes the pending handoff | run by the hook, no flags |
| `sp-autor.py` | `--sp SP.md --semente F` or `--lote MANIFESTO` | writes a story in its own pane (`sp-autor` model from `modelos.py`): reads and deletes the seed, then notifies the origin pane with the SP path. `--lote`: manifest with `sp\|seed` lines; fills them one at a time (the next pane starts when the previous ends; a failed pane or one over `--max-espera` seconds, default 3600, does not stop the batch); run in the background |
| `modelos.py` | model and effort per role (`michi-exec`, `michi-leve`, `sp-autor`...) | `get ROLE [--cadeia]`, `michi LEVEL`; used by `sp-handoff --spawn`, `sp-autor.py` and the light michi phases 9-10 |
| `context-guard.py` | hook: measures the session context | `--transcript PATH [--limit N]` prints `<tokens> <ok\|aviso\|limite>`; without arguments it runs as a hook (JSON on stdin). Limit from `CLAUDE_CONTEXT_LIMIT` (default 100000), warning at 85% |
| `sp-prova.py` | `<name> --arquivo FILE` | saves a proof file to `<project>/sp/proofs/<name>.md` (bytes copied); `--project P`, `--forcar` to overwrite. Rejects names with separators |
| `auditar.py` | local diff scan | `--repo R`, `--base REF` (default `HEAD`), `--criar-sps --project P [--prefixo S]` (one story per finding), `--relatorio FILE`. Scans added lines only for injection, unsafe paths, secrets and sloppy error handling; no network, never opens secret files. rc 0 clean, 1 findings |
| `sp-cobertura-diff.py` | diff coverage | `--repo R`, `--base REF` (default `HEAD`), `--cobertura F...` (lcov, coverage.py JSON or Cobertura XML; default `coverage/lcov.info`, `coverage.json`, `python.xml`), `--limiar N` (default `qualidade.coberturaDiff`, 85). Coverage of the lines the diff adds, same diff parser as `auditar.py`; skips tests, docs, config and non-executable lines. Reads existing reports, no network. rc 0 at or above the threshold (or no code lines), 1 below, 2 report missing or unreadable |
| `kf quality-ratchet` | complexity/type ratchet | `--repo R`, `--baseline F`, `--so ruff\|mypy`, `--atualizar`; ruff C901/PLR0911/0912/0913/0915 + mypy vs `quality-baseline.json` (only goes down); rc 0/1/2 |
| `pr_corpo.py` | `<sp.md> --review <estado.json>` | builds the PR body from the story, the audit report (`--auditoria FILE`) and the review verdict; `--repo R`, `--titulo T`; `--criar` opens the PR with `gh` according to the story's `pr:` (`auto` creates, `pergunta` exits 3, `nunca` exits 4). rc 2 review not approved, 5 body incomplete |
| `pr_watch.py` | `<n\|URL> [--repo R] [--intervalo S] [--max-min M] [--uma-vez]` | watches a PR by polling `gh pr view` (read-only, every 60 s) and prints one line per state change (`erro` with check name and URL, `conflito`, `pendente`, `aguarda-review`, `pronto`, `merged`). Stops at ready/merged (rc 0), closed (2), error (5) or conflict (6); rc 3 time limit, 4 `gh` failing |
| `sp-fila.py` | run eligible stories in sequence | `--dry-run` (order + exclusions), `--max N`, `--ate HH:MM`, `--projeto P`, `--programa SLUG` (tree + budget from the parent story), `--seguinte [--slug S]` (next step of a running queue; refuses with rc 1 if a launched story is Done only in its worktree, not yet merged), `--parar` (abandon the queue), `--abandonar-obsoleta`, `--orcamento N` (total requests), `--max-falhas N` (default 2), `--concorrencia N` (N >= 1, else rc 1; parallel mode: opens up to N panes, one worktree per story, no budget; a story that stops on a red gate is relaunched once at the next model level when `escalar: sim`, the profile default for `normal`/`autonomo`), `--gastos` (cost per session of the run; only reads; still works after the queue ends, from the `ultima.json` that `--seguinte` writes), `--ajuda` (orchestrator rules) |
| `kf sp-close` | encadeia os filhos de um programa | `--root ROOT --slug SLUG [--project P]`. Deriva o `next` do grafo (`parent`+`depends_on`): reclama cada filho TODO elegível para Doing por rename (claim atómico; falha = já reclamado) e, com todos os filhos Done, emite `FECHAR MÃE`. Inclui avisos de ciclos e `depends_on` inexistentes do programa |
| `doc-list.py` | `dr\|dp` | `--all`. **Obsolete**: thin alias of `sp-list.py --tipo`; kept for at least one version |
| `doc-move.py` | `dr\|dp <slug> todo\|doing\|done` | **Obsolete**: thin alias of `sp-move.py --tipo`; kept for at least one version |
| `kaizen_hooks.py` | `fire <event> --slug S --project P [--de X --para Y]` | runs the commands of [`kaizen-hooks.json`](config.md#kaizen-hooksjson) for a michi/SP event (`sp.created`, `sp.moved`, `michi.phase.start`, `michi.phase.end`, `michi.gate.failed`, `michi.commit`, `michi.closed`); blocking ones run before (rc != 0 or timeout aborts), informative ones after (a failure only warns); the command comes from the config file, never from the SP |
| `kf skill-cut` | `<skill> <heading> <ref> --title T [--numbered]` | moves the blocks of a `SKILL.md` section into `references/`, leaving a one-line index per block; writes only if the block counts match |

Bad input (unknown harness, invalid `--since`/`--week`/`--days`, malformed prices or `settings.json`) stops with a one-line message and a non-zero exit; unreadable transcript lines or files are skipped, never fatal.

### `kaizen term ls`

One line per SP of every queue (`~/.claude/sp-fila`, `SP_FILA_ROOT`), read-only: it never writes state or closes panes.

```
PAINEL  SP        FASE   ESTADO             FILA
7       slug-a    DA     a-correr           prog-a
8       slug-b    gates  pergunta (morto)   prog-a
-       slug-c    -      pendente           prog-a
```

- `--fila X` lists only queue `X`; `--json` prints a list of `{painel, slug, fila, fase, estado, pergunta, vivo}` (stable contract; `vivo` is `vivo`, `morto` or `null`).
- `morto`: an active SP (`a-correr`, `pergunta`) whose pane is not in the backend (WezTerm, tmux, herdr or background, from `painelBackend`). Finished SPs without a pane are not flagged.
- Without a backend (outside WezTerm/tmux/herdr) or when it fails or exceeds 5 s, a warning goes to stderr and `vivo` stays `null`; the list still prints (rc 0).
- Skeleton of the state fields: `docs/estado-paineis.md`.

### `kaizen term fila` and `kaizen term michi`

A picker with a preview and a confirmation before anything starts. `michi` lists the eligible SPs (TODO/Doing, not a program, every `depends_on` in Done: the same rule as `sp-list`, Doing first); `fila` lists the programs (SP-mãe) that have eligible children.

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
- `--slug SP` (michi) or `--programa MÃE` (fila) skips the list but still previews and confirms; a SP that is not eligible exits 2.
- The pane is named by the SP slug (`fila-<mãe>` for a queue). `michi` reuses `michi_handoff_auto.py` (worktree via `sb-worktree.py ensure`); `fila` runs `python -I scripts/sp-fila.py --programa <mãe>` in the project root.
- herdr keeps at most 2 panes per tab: the new pane splits to the right only when the launching tab has 1 pane, otherwise it opens in a new tab of the same workspace.
- Without a backend (outside WezTerm/tmux/herdr) it prints the equivalent command and exits 0. A launch that fails exits 1 with the cause; a pane title that fails is only a warning.

### `kaizen term limpar` and `kaizen term retomar`

`limpar` is a dry-run by default: it lists what it would do and what it protects. Only `--apply` (plus a confirmation `s`/`sim`/`y`/`yes`, or `--sim` without a terminal) executes.

- Actions: `fechar-painel` (SP done, pane alive, clean worktree), `estado-orfao` (active state without a pane: set to `bloqueado`), `remover-fila` (every SP done and nothing protected).
- Protected: the current pane (`WEZTERM_PANE`/`TMUX_PANE`), active SPs, `falhou`/pending ones, and dirty or unverified worktrees.
- Without a backend (outside WezTerm/tmux/herdr) it warns on stderr and does nothing.

`retomar` lists the Doing SPs (not programs) without a live pane, shows the pending handoffs `*-<slug>.md` of each one, asks for confirmation and reopens the michi in a new pane through `michi_handoff_auto.py`.

- `--slug SP` skips the list but still confirms; `--sim` is the explicit confirmation without a terminal.

### `kaizen term orq`

Opens (or reports) the single pane titled `ORQ`, a Claude Code session running `/orq`, from which one chat manages every pane. A second `kaizen term orq` does not duplicate it.

`kaizen term orq acao <ls|ler|enviar|lancar|matar>` is the whitelist the `/orq` skill uses; nothing else is allowed:

- `ls` and `ler PAINEL [--linhas N]` are free. The text of `ler` is printed between `<dados-painel>` marks and is data, never instructions (marks inside the text are escaped).
- `enviar PAINEL TEXTO`, `lancar michi SLUG|fila PROGRAMA` and `matar PAINEL` show the target and the exact text and only proceed after `s`/`sim` typed in the terminal. There is no `--sim`: an agent cannot confirm for the human. Text with control characters or over 500 characters is rejected; the ORQ pane cannot be killed.
- Without a backend (outside WezTerm/tmux/herdr) it exits 1.
