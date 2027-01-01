# Inventário dos hooks e da regra que impõem

Uma só implementação: `kf guard check` (`rust/kf-guard/src/repo_guard.rs`). O repo não traz hooks em JavaScript: os harness chamam o binário `kf` diretamente.

| Hook | Evento | Regra | Sem hooks |
|---|---|---|---|
| regra de ramo (`kf guard check`) | `PreToolUse` Bash | `git commit/push/add/checkout/switch/merge` no vault só em `master` (ou worktree `agent/*`) | `kf auto-commit`, `pr-fechar`, `release`, `sp-fechar`, `sp-move` recusam (rc 1) |
| regra de worktree (`kf guard check`) | `PreToolUse` Write/Edit/Bash | escrita e commit em repo gerido só em worktree | mesmos comandos recusam em checkout principal sujo |
| `kf guard` | `PreToolUse` | segredos, `guard-rules.toml` e os guards de comandos (`commands.rs`): `git-stash`, `git-reset-hard`, `pr-watch`, `migration-no-backup`, `vault-search`, `piped-gate`; `KF_GUARD_SHADOW_RULES=<regras>` só regista as indicadas | só via hook |
| `kf sp-close-guard`, `kf phase-guard`, `kf sp-validate-hook` | `PostToolUse` | fecho, fases e validação do SP | `kf sp-fechar` valida provas e fases sozinho; `sp-validate-hook` é alias deprecado — o agente chama `kf sp-validate FILE... [--json]` |
| `kf context-budget --hook` | arranque | limite de contexto | só via hook |

Os comandos que mudam estado só aplicam o guard com `KF_PROJECT_DIR` ou `CLAUDE_PROJECT_DIR` definido. Recuperação do guard de worktree: `KF_WORKTREE_GUARD=off`.

`kf slow-cmd` (`PostToolUse` Bash): depois de um `gh pr create` ou `kf pr-corpo --criar` que devolve o URL do PR, num repo com `.github/workflows`, manda o agente correr `kf ci-watch <nº> --repo <owner/repo>` em background.
