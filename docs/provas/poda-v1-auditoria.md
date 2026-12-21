# Prune v1 audit

Read-only measurement of what the repo really uses. Nothing was deleted or moved. Date: 2026-12-21.

## Method

- Transcript usage: tool-call metadata only (command name or skill name from Bash/Skill tool calls in local session logs); no conversation content was read or stored.
- Code dependents: number of non-doc files referencing `kf <command>` (docs/provas and CHANGELOG excluded), and number of Rust files naming the command.
- Verdict: `keep` (used), `review` (0 calls but referenced elsewhere), `delete` (0 calls and no meaningful dependents, or only dead callers).

## Summary

- Crates: 30 workspace members, none dead; the only 0-dependent crates are binaries (`kf`, `kf-testrun`), and `kf-testrun` is the `npm test` runner, so it stays.
- Commands: 127 in `kf --help`; 13 with 0 calls (table below).
- Skills: 22 in `core/skills`; 7 with 0 calls (cozinha and cozinhar are aliases of cook).
- Node layer: live. `node bin/kaizen.js` ran sync 335x, audit 215x, quality 62x, catalog 51x, so removal needs Rust parity for sync and audit first.
- Adapters: 6 directories, 97 lines in total; only the `claude` one has any usage signal.

## Crates

| Crate | Rust LOC | Dependent crates | Verdict | Target SP |
|---|---|---|---|---|
| kf-1000x | 1961 | 1 | keep | - |
| kf-bottlenecks | 676 | 1 | keep | - |
| kf-catalog | 1555 | 1 | keep | - |
| kf-config | 733 | 8 | keep | - |
| kf-core | 3362 | 8 | keep | - |
| kf-disco | 974 | 5 | keep | - |
| kf-doc | 1187 | 2 | keep | - |
| kf-ds | 2487 | 1 | keep | - |
| kf-engine | 640 | 5 | keep | - |
| kf-git | 828 | 1 | keep | - |
| kf-guard | 2685 | 2 | keep | - |
| kf-inflight | 243 | 1 | keep | - |
| kf-ligados | 173 | 2 | keep | - |
| kf-link | 895 | 2 | keep | - |
| kf-michi | 770 | 1 | keep | - |
| kf-modelos | 1708 | 3 | keep | - |
| kf-orq | 12588 | 2 | keep | - |
| kf-painel | 544 | 1 | keep | - |
| kf-parity | 1043 | 1 | keep | - |
| kf-pr | 1000 | 1 | keep | - |
| kf-projdocs | 7664 | 2 | keep | - |
| kf-quality | 3810 | 3 | keep | - |
| kf-sp | 25961 | 4 | keep | - |
| kf-test | 850 | 18 | keep | - |
| kf-testrun | 363 | 0 | keep | - |
| kf-usage | 1656 | 1 | keep | - |
| kf-vault | 27564 | 1 | keep | - |
| kf-wait | 433 | 1 | keep | - |
| kf-wt | 3075 | 6 | keep | - |
| kf | 8009 | 19 | keep | - |

Crates holding commands the audit marks for removal (`kf-orq` panes, `kf-wt`) are only trimmed by the SPs below, never deleted whole.

## Commands

| Command | Transcript calls | Doc/code files referencing | Rust files naming it | Verdict |
|---|---|---|---|---|
| amata-et | 0 | 1 | 4 | delete |
| amata-pi | 0 | 1 | 4 | delete |
| ask-loop-block | 0 | 3 | 7 | review |
| deploy-commit-hook | 0 | 1 | 4 | delete |
| ds-export | 0 | 3 | 3 | review |
| ds-init | 0 | 3 | 3 | review |
| env-scrub | 0 | 2 | 3 | review |
| herdr-panes-check | 0 | 1 | 4 | delete |
| open-doc | 0 | 4 | 3 | review |
| report | 0 | 1 | 17 | delete |
| selog-clean | 0 | 1 | 4 | delete |
| setup-git-author | 0 | 1 | 4 | delete |
| sp-cobertura-diff | 0 | 8 | 5 | review |
| amata-ai | 2 | 1 | 4 | keep |
| ds-lint | 2 | 4 | 3 | keep |
| ds-verify | 2 | 5 | 3 | keep |
| herdr-spike-agent | 2 | 4 | 3 | keep |
| sp-janela | 2 | 2 | 3 | keep |
| sp-tempos | 2 | 3 | 4 | keep |
| auto-commit | 3 | 5 | 4 | keep |
| ds-validate | 3 | 3 | 3 | keep |
| sp-arquivar | 3 | 3 | 4 | keep |
| log-resumo | 6 | 5 | 3 | keep |
| secret-scan | 6 | 2 | 4 | keep |
| michi-handoff-auto | 7 | 4 | 4 | keep |
| sp-preflight | 7 | 9 | 4 | keep |
| doc-move | 8 | 8 | 4 | keep |
| disco | 9 | 5 | 3 | keep |
| feature-map | 10 | 3 | 10 | keep |
| notes-hook | 10 | 3 | 5 | keep |
| release | 10 | 12 | 5 | keep |
| sp-escalao | 10 | 6 | 6 | keep |
| sp-provas | 11 | 5 | 3 | keep |
| da-stop | 12 | 9 | 4 | keep |
| herdr | 12 | 5 | 21 | keep |
| modelos | 13 | 11 | 6 | keep |
| ship-proof | 13 | 4 | 3 | keep |
| sp-validate-hook | 13 | 3 | 5 | keep |
| sp-forbidden | 14 | 4 | 5 | keep |
| sp-gates-parse | 14 | 3 | 3 | keep |
| term | 14 | 4 | 5 | keep |
| wez | 14 | 8 | 4 | keep |
| quality | 15 | 15 | 3 | keep |
| sp-close-guard | 16 | 1 | 6 | keep |
| sp-execucao | 16 | 7 | 5 | keep |
| links-check | 17 | 6 | 6 | keep |
| push-guard | 17 | 4 | 5 | keep |
| hooks | 18 | 10 | 12 | keep |
| quality-ratchet | 18 | 14 | 5 | keep |
| skill-cut | 18 | 8 | 5 | keep |
| term-ls | 18 | 1 | 3 | keep |
| usage | 18 | 5 | 13 | keep |
| docs-init | 20 | 17 | 5 | keep |
| config | 21 | 11 | 33 | keep |
| estado-migrar | 21 | 2 | 4 | keep |
| doc-list | 22 | 8 | 5 | keep |
| ship-testes-guard | 23 | 5 | 4 | keep |
| amata-cas-lint | 24 | 1 | 5 | keep |
| retomar | 24 | 4 | 7 | keep |
| sp-organize | 24 | 4 | 3 | keep |
| version | 24 | 4 | 11 | keep |
| amata-sessao | 27 | 2 | 5 | keep |
| sp-metricas | 28 | 8 | 8 | keep |
| phase-guard | 29 | 3 | 6 | keep |
| pr-watch | 29 | 5 | 3 | keep |
| dossier | 31 | 4 | 3 | keep |
| pane | 31 | 6 | 31 | keep |
| sp-resume | 39 | 13 | 5 | keep |
| guard | 40 | 8 | 10 | keep |
| loop-handoff | 42 | 7 | 6 | keep |
| test | 42 | 2 | 19 | keep |
| inflight | 43 | 2 | 3 | keep |
| bottlenecks | 46 | 4 | 3 | keep |
| sp-prova | 48 | 8 | 4 | keep |
| docs-bench | 52 | 4 | 3 | keep |
| parity | 55 | 3 | 5 | keep |
| catalog | 62 | 4 | 3 | keep |
| plan-validate | 62 | 11 | 5 | keep |
| sp-migrate | 62 | 9 | 7 | keep |
| docs-profile | 67 | 6 | 4 | keep |
| skill-fase-aviso | 68 | 3 | 5 | keep |
| dr-check | 70 | 8 | 5 | keep |
| fase-check | 73 | 6 | 4 | keep |
| michi-checkpoint | 76 | 11 | 3 | keep |
| docs-check | 80 | 13 | 7 | keep |
| engine | 83 | 13 | 8 | keep |
| wait | 104 | 4 | 7 | keep |
| sp-report | 124 | 9 | 3 | keep |
| handoff-resume | 146 | 8 | 5 | keep |
| docs-for | 147 | 11 | 4 | keep |
| pr-corpo | 149 | 10 | 4 | keep |
| pr-fechar | 158 | 16 | 3 | keep |
| tab-title | 159 | 10 | 3 | keep |
| 1000x | 166 | 14 | 4 | keep |
| sp-resumo | 171 | 7 | 4 | keep |
| docs-spec | 177 | 6 | 3 | keep |
| self-update | 193 | 3 | 4 | keep |
| auditar | 198 | 15 | 10 | keep |
| slow-cmd | 202 | 3 | 4 | keep |
| context-budget | 211 | 10 | 11 | keep |
| sp-revisor | 235 | 7 | 4 | keep |
| ci-watch | 261 | 4 | 3 | keep |
| sp-gates | 275 | 16 | 6 | keep |
| gate | 296 | 7 | 14 | keep |
| health | 316 | 5 | 7 | keep |
| sp-validate | 318 | 18 | 4 | keep |
| wt-curator | 342 | 3 | 6 | keep |
| link | 442 | 11 | 6 | keep |
| sp-aprovar | 460 | 9 | 7 | keep |
| handoff | 509 | 29 | 14 | keep |
| sp-autor | 538 | 16 | 10 | keep |
| loop-state | 550 | 8 | 9 | keep |
| sp-move | 564 | 24 | 8 | keep |
| sp-list | 658 | 21 | 11 | keep |
| sp-journal | 660 | 17 | 10 | keep |
| sp-handoff | 950 | 28 | 8 | keep |
| sp-new | 979 | 47 | 9 | keep |
| sp-estado | 987 | 24 | 5 | keep |
| pendentes | 1120 | 2 | 6 | keep |
| sp-fechar | 1141 | 22 | 7 | keep |
| ask-timeout | 1242 | 4 | 6 | keep |
| kf-painel-hook | 1726 | 7 | 5 | keep |
| avisos-hook | 1733 | 2 | 6 | keep |
| ask-guard | 1978 | 4 | 6 | keep |
| sb-worktree | 2052 | 16 | 8 | keep |
| context-guard | 2144 | 18 | 7 | keep |
| sp-loop | 2240 | 9 | 11 | keep |

Hook commands show high counts because the harness runs them on every turn; they are kept while hooks stay. `delete` rows with an `amata-` prefix are personal helpers: confirm with the owner before removing.

## Skills

| Skill | Calls | Verdict |
|---|---|---|
| 1000x | 0 | review |
| cozinha | 0 | delete (alias of cook) |
| cozinhar | 0 | delete (alias of cook) |
| design-system | 0 | review |
| preflight | 0 | review |
| release | 0 | review |
| bottlenecks | 2 | keep |
| brainstorm | 3 | keep |
| swot | 8 | keep |
| resume | 16 | keep |
| report | 31 | keep |
| pr-fase | 36 | keep |
| grill-me | 45 | keep |
| super-prompt | 61 | keep |
| auditar | 64 | keep |
| kf-ship | 66 | keep |
| dr | 87 | keep |
| dp | 128 | keep |
| cook | 135 | keep |
| reflect | 139 | keep |
| da | 344 | keep |
| michi | 400 | keep |

## Target lists

### kaizen-flow-remover-adapters-harness

Delete `adapters/{agents-md,claude,codex,cursor,gemini,opencode}` and `adapters/util.js`; the `adapters` entry in `package.json` `files`; `bin/commands/adapters.js`; the `.cursor/rules/kaizen-flow.mdc` entry of `kaizen.config.json`; the one Rust test mention in `kf-quality/tests/orphans.rs`.

### kaizen-flow-remover-camada-node

Delete `bin/` (audit, core, env, kaizen, kf-dispatch, markers, mode and commands: adapters, audit, demo, doctor, ds, erros, init, status, term) and `core/hooks/{guard-branch,lib,worktree-guard}.js`, after porting `sync` and `audit` to `kf` (`quality` and `catalog` already exist as `kf quality` and `kf catalog`). Node total: 26 files, 1235 lines.

### kaizen-flow-paineis-delegar-herdr

Keep: `herdr` CLI usage (800 `herdr pane` calls), `kf pane` (31), `kf term-ls` (18), `kf term` (14). Remove: `kf wez` (14 calls, WezTerm backend) and the own pane orchestration that `kf-orq/src/pane_backend.rs` duplicates; `kf herdr-spike-agent` (2) and `kf herdr-panes-check` (0) are review candidates.
