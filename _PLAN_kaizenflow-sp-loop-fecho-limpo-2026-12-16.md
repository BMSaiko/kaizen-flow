---
status: APPROVED
approved: 2026-12-16
project: kaizenflow
scope-gate: Delta
research-brief: /home/bms/.local/share/kaizen-flow/sps/kaizenflow/Doing/kaizenflow-sp-loop-fecho-limpo-2026-12-16.md
created: 2026-12-16T18:40:00
---

# Plan: fecho limpo do kf sp-loop quando termina

## Executive Summary
Scope Gate: Delta — mudança concentrada no mecanismo `kf sp-loop` (crate `kf-vault` + CLI `kf`). O SP de 8 secções substitui o DR; o contexto foi verificado no código (`sp_loop.rs`, `cmd/sp_loop.rs`, `sb_worktree.rs`, `pane_names.rs`). O loop fecha-se sozinho quando todas as entries ficam Done ou bloqueadas: relatório no vault, JSON removido só depois do relatório existir, worktrees/painéis libertados, notificação.

## Problem Statement
Quando todos os SPs de um loop ficam Done ou bloqueados, o JSON fica `phase=running`/`complete`, sem relatório, e worktrees/painéis ficam órfãos; `kf sp-loop list` continua a listar loops terminados.

## Context & Analysis
- `check_one` (cmd/sp_loop.rs) faz settle e para em Complete/Stuck sem fechar.
- `Phase` não tem variante `Done`; `list_ids` lê ficheiros `sp-loop.<id>.json` — apagar o JSON remove o loop do `list`.
- Worktrees do vault: `kf_wt::sb_worktree::worktree_for_slug` + `clean` (exige limpa e fundida). Painéis: registo `kf_sp::pane_names` (nomes.json) + `kf_orq::pane_backend::close`. Notificação: `notify-send` best-effort.
- Testes existentes que mudam de contrato: `loop_ends_only_when_every_selected_sp_is_done` (espera JSON/`next` COMPLETE após fecho) — atualizar para o novo contrato (JSON removido, `next` rc 1 «closed»).

## Assumptions
- ⚠️ O relatório vive em `<vault>/knowledge/infra/reports/sp-loop/<id>.md`; em testes usa-se `--report-dir` (flag nova) e `KF_ROOT` temporário.
- ⚠️ «Worktrees do loop» = worktrees do vault com branch `agent/<slug>` de cada entry; worktrees de outros repos ficam fora (fora de âmbito).
- `finish` é idempotente: sem JSON → rc 0, sem efeitos.

## Phases
### 1. Walking skeleton: finish com relatório e remoção do estado (RED→GREEN)
- **What:** novo passo `finish` (relatório → remover JSON → libertar claims/guard) chamado por `check` quando todas as entries Done/bloqueadas; subcomando `kf sp-loop finish` explícito; `Phase::Done`.
- **Scope:** rust/kf-vault/src/sp_loop.rs, rust/kf-vault/src/cmd/sp_loop.rs, rust/kf/tests/sp_loop_cli.rs
- **Done when:** teste CLI: fechar todos os SPs + `check` → rc 0, relatório existe com slugs/attempts/bloqueados, JSON removido, 2.ª chamada `finish` rc 0, `list` não lista o id.
- **Gate:** `cargo test -p kf sp_loop`
- **Risco:** testes antigos dependem do contrato velho | mitigação: atualizá-los na mesma fase | gatilho: falha no gate da fase 1.
- **Time-box:** 60 min
- **Parallel:** —

### 2. Worktrees e painéis do loop libertados no fecho
- **What:** no `finish`, para cada entry: worktree do vault limpa+fundida → remover; senão fica e é listada no relatório com razão; painéis registados com slug da entry → fechar e remover do registo.
- **Scope:** rust/kf-vault/src/cmd/sp_loop.rs (helpers com ports injetáveis), rust/kf-vault/src/sp_loop.rs (secções do relatório)
- **Done when:** teste unitário com repo git temporário: worktree fundida+limpa removida; suja e não fundida ficam com razão no relatório; painel registado fechado.
- **Gate:** `cargo test -p kf-vault sp_loop`
- **Risco:** `worktree_for_slug` falhar em repo não-git | mitigação: Ok(None) e «sem worktree» no relatório | gatilho: erro no teste.
- **Time-box:** 45 min
- **Parallel:** 3

### 3. Notificação e mensagens de fecho
- **What:** `notify-send` best-effort no fecho + uma linha de resumo por entry; `status`/`next` em id fechado dão mensagem clara («closed; report at <path>») em vez de erro mudo.
- **Scope:** rust/kf-vault/src/cmd/sp_loop.rs
- **Done when:** teste CLI: fecho imprime resumo; `next` após fecho rc≠0 com «closed».
- **Gate:** `cargo test -p kf sp_loop`
- **Risco:** notify-send ausente | mitigação: falha ignorada (best-effort) | gatilho: teste com notify ausente.
- **Time-box:** 20 min
- **Parallel:** 2

### 4. Skill e doc com o fecho
- **What:** atualizar `.claude/skills/sp-loop/SKILL.md` (secção Fim: fecho automático, relatório, rearmar) e o help do subcomando.
- **Scope:** Second-Brain/.claude/skills/sp-loop/SKILL.md, rust/kf/src/help.rs, USAGE
- **Done when:** SKILL.md descreve o fecho automático e o caminho do relatório; `kf sp-loop --help` lista `finish`.
- **Gate:** `cargo test -p kf sp_loop`
- **Risco:** divergir da skill canónica | mitigação: espelhar em .agents/skills se existir | gatilho: revisão.
- **Time-box:** 20 min
- **Parallel:** —

### 5. Gates completos + dogfood
- **What:** gates do SP e do repo; dogfood: loop `--id dogfood` com 2 SPs triviais até ao fim e verificar relatório/limpeza.
- **Scope:** —
- **Done when:** `cargo test` + `cargo clippy -D warnings` verdes; dogfood fecha sem intervenção e não deixa JSON/worktree/painel órfão.
- **Gate:** `cargo test --manifest-path /home/bms/Documents/code/kaizen-flow/rust/Cargo.toml`
- **Risco:** regressões noutros testes | mitigação: gate completo da fase 5 | gatilho: falha.
- **Time-box:** 40 min
- **Parallel:** —

## Risks
- Testes existentes com contrato velho falham após a mudança → atualizados na fase 1, gate por fase.
- `worktree_for_slug`/`clean` pressupõem vault git → testes com repo temporário próprio; produção com `Ok(None)` tratado.
- Fecho disparar cedo demais (entries «missing») → condição estrita: todas Done ou bloqueadas; missing sem block mantém o loop em Stuck.

## Out of Scope
- Worktrees de repos de código (code-wt) e merge automático no fecho.
- Remover o mecanismo sp-loop; alterar a ordem de execução dos SPs.
- Notificações fora de `notify-send` (Discord/Telegram).

## Rollback Plan
Reverter os commits da worktree (branch `agent/kaizenflow-sp-loop-fecho-limpo`); o estado em JSON é compatível (nova variante `done` só aparece transitória; `Phase::parse` mantém as anteriores).

## Open Questions
- Nenhuma em bloqueio; «painéis do loop» limitados ao registo `nomes.json` por slug da entry.