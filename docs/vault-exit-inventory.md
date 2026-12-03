# Vault exit inventory

Commands the vault hooks, skills and scripts call, and whether the PATH `kf` answers them (checked with `kf <cmd> --help`, 2026-12-03).

## Hook commands (`.claude/settings.json`, guarded by `KF_BIN`)

| command | in PATH kf |
|---|---|
| ask-guard | no |
| ask-loop-block | no |
| ask-timeout | no |
| avisos-hook | no |
| skill-fase-aviso | no |
| handoff-resume | no |
| context-guard | yes |
| kf-painel-hook | yes |
| sp-validate-hook | yes |

## Skill commands

| command | in PATH kf |
|---|---|
| handoff | no |
| sp-handoff | no |
| ronda-handoff | no |
| michi-handoff-auto | no |
| doc-ops | no |
| loop-state | no |
| da-stop, context-budget, dr-check, sp-report, sp-move, sb-worktree, link, modelos, sp-escalao, sp-list, pr-watch, pr-corpo, michi-checkpoint, doc-list, doc-move | yes |

## Python scripts still called by skills (no kf equivalent)

sp-gates, sp-new, sp-resume, sp-aprovar, sp-execucao, sp-preflight, sp-provas, sp-organize, sp-metricas, sp-fechar, sp_journal, tab-title, auditar, kf_release, reflect-gaps, test-fast, loop_estado.

## Seven broken symlinks in vault `scripts/`

pr_fechar.py, pr_fechar_ponte.py, sp-estado.py and four test files point to removed files in the clone; `kf pr-fechar` and `kf sp-estado` replace them.

## Phase 2 and 3 port list

Hooks: ask-guard, ask-loop-block, ask-timeout, avisos-hook, skill-fase-aviso, handoff-resume.
Handoff and docs: handoff, sp-handoff, ronda-handoff, michi-handoff-auto, doc-ops, loop-state.
Out of the SP list but still Python and called by skills: the script list above.
