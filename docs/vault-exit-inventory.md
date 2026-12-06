# Vault exit inventory

Commands the vault hooks, skills and scripts call, and whether the PATH `kf` answers them (checked with `kf <cmd> --help` plus the `kf` usage list, 2026-12-06).

## Hook commands (`.claude/settings.json`, guarded by `KF_BIN`)

| command | in PATH kf |
|---|---|
| ask-guard | yes |
| ask-loop-block | yes |
| ask-timeout | yes |
| avisos-hook | yes |
| skill-fase-aviso | yes |
| handoff-resume | yes |
| context-guard | yes |
| kf-painel-hook | yes |
| sp-validate-hook | yes |

## Skill commands

| command | in PATH kf |
|---|---|
| handoff | yes |
| sp-handoff | yes |
| ronda-handoff | yes |
| michi-handoff-auto | yes |
| loop-state | yes |
| da-stop, context-budget, dr-check, sp-report, sp-move, sb-worktree, link, modelos, sp-escalao, sp-list, pr-watch, pr-corpo, michi-checkpoint, doc-list, doc-move | yes |
| doc-ops | no — and the vault no longer calls it (no skill, command, hook or script references it) |

## Python scripts still called by skills

`sp-metricas` (core `sp-metricas.py`), `reflect-gaps` and `test-fast` (vault-only, no core copy). Everything else previously listed here — `sp-gates`, `sp-new`, `sp-resume`, `sp-aprovar`, `sp-execucao`, `sp-preflight`, `sp-provas`, `sp-organize`, `sp-fechar`, `sp_journal`, `tab-title`, `auditar`, `loop_estado` — is answered by a `kf` command.

## Broken symlinks in vault `scripts/`

Seven links pointed at files removed from the clone: `sp-list.py`, `sp_indice.py`, `sp_list_mod.py`, `test_sp_list.py`, `test_sp_indice.py`, `test_michi_tree_close.py`, `test_sp_root_symlink.py`. `kf link --apply` removes them; `kf sp-list` replaces them.

## Dead pieces removed from the vault

`.claude/hooks/kaizen-drift.js` (it `require`d `bin/sync.js`, removed in #305) and its PostToolUse registration; four `Bash(python -I scripts/sp-{fechar,gates,prova,list}.py:*)` allow-list entries, all replaced by `kf` commands.

## Remaining port list

`doc-ops` and `sp-metricas` (python in `core/`, no `kf` command), `reflect-gaps` and `test-fast` (python only in the vault).
