# Inventário dos hooks e da regra que impõem

Uma só implementação: `kf guard check` (`rust/kf-guard/src/repo_guard.rs`). Os `.js` em `core/hooks/` chamam-no via `kf-bridge.js` (`KF_BIN` ou `kf` no `PATH`; sem `kf` falham abertos).

| Hook | Evento | Regra | Sem hooks |
|---|---|---|---|
| `guard-branch.js` | `PreToolUse` Bash | `git commit/push/add/checkout/switch/merge` no vault só em `master` (ou worktree `agent/*`) | `kf auto-commit`, `pr-fechar`, `release`, `sp-fechar`, `sp-move` recusam (rc 1) |
| `worktree-guard.js` | `PreToolUse` Write/Edit/Bash | escrita e commit em repo gerido só em worktree | mesmos comandos recusam em checkout principal sujo |
| `kf guard` | `PreToolUse` | segredos e regras de `guard-rules.toml` | só via hook |
| `kf sp-close-guard`, `kf phase-guard`, `kf sp-validate-hook` | `PostToolUse` | fecho, fases e validação do SP | `kf sp-fechar` valida provas e fases sozinho; `sp-validate-hook` é alias deprecado — o agente chama `kf sp-validate FILE... [--json]` |
| `kf context-budget --hook` | arranque | limite de contexto | só via hook |

Os comandos que mudam estado só aplicam o guard com `KF_PROJECT_DIR` ou `CLAUDE_PROJECT_DIR` definido. Recuperação do guard de worktree: `KF_WORKTREE_GUARD=off`.
