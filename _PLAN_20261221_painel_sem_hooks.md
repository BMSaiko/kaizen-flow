---
status: APPROVED
project: kaizen-flow
scope-gate: Skipped
research-brief: (sem DR: SP de 8 secções, contexto fechado no repo; dependência contrato-sessao entregue em PR #559)
created: 2026-12-21T16:30:00
approved: 2026-12-21
---

# Plan: Painel sem hooks (estado por comando + heartbeat)

## Executive Summary
Scope Gate: Skipped (contexto fechado no repo). `kf painel estado <estado> [--motivo T]` passa a escrever o mesmo ficheiro de estado que o hook `kf-painel-hook`, reutilizando o mesmo núcleo (`transitar`); `kf painel vivo` regista heartbeat e a deteção de painel parado é lazy (no `sp-loop check` e no `sp-estado --listar`) por limite configurável sem heartbeat nem atividade em git/ficheiros do SP. Hooks ficam como acelerador opcional; michi e sp-loop passam a chamar os comandos.

## Problem Statement
O estado do painel só se atualiza via hooks Stop/Notification/UserPromptSubmit (`rust/kf-painel/src/lib.rs`); noutros harnesses não há hooks verificados e o `sp-loop` não sabe se um painel parou.

## Context & Analysis
- `rust/kf-painel/src/lib.rs`: `transitar`/`aplicar` já são núcleo puro (slug, estado, root, campos); o hook só faz parse do evento stdin e chama `aplicar`. Golden: `rust/kf/tests/golden_panel_hook.rs`.
- `rust/kf-vault/src/cmd/sp_loop.rs`: `check_one` decide parar/continuar sem noção de heartbeat; `interrompido` vive em `kf-sp` (`sp_journal_agent.rs`, `sp_state.rs`).
- Identidade do painel: `resolver_slug` (`KAIZEN_SLUG` > ramo `agent/<prefixo>`) já existe; contrato de sessão do filho `contrato-sessao` (`kf-core/src/session.rs`, `docs/session-contract.md`) dá pane/pid/session.
- Skills: `michi` canónica em `.claude/skills/michi/` (repo) instalada em `~/.kaizen-flow/core/skills/`; `sp-loop` só no vault (`.claude/skills/sp-loop/SKILL.md`).
- Feature map: linha `kf-painel` (l.22, `wip`, sem testes listados) e `kf-sp` (l.27).

## Assumptions
- «Atividade em git ou nos ficheiros do SP» = mtime do ficheiro do SP na fila e do último commit no ramo `agent/*` do painel; heartbeat explícito ganha a ambos.
- Limite configurável por env `KF_PAINEL_LIMITE_S` (default 900), sem esquema novo em `modelos.json`/config.
- O hook continua a escrever o mesmo ficheiro; nenhum campo existente muda de semântica (retrocompat).

## Phases

### 1. Skeleton: `kf painel estado` ponta a ponta sem hook
- **What:** testes de caracterização do `kf-painel-hook` por evento (Stop/Notification/UserPromptSubmit, já cobertos pelo golden — completar lacunas: `done` por sp_feito, transição inválida, teto de painéis); depois CLI `kf painel estado <estado> [--motivo T] [--slug S]` que chama o mesmo `transitar`, slug por `resolver_slug`; teste ponta a ponta: fila em temp dir + comando = ficheiro de estado escrito como o hook.
- **Scope:** `rust/kf-painel/src/lib.rs` (expor API), `rust/kf/src/main.rs`+`commands.rs`+`help.rs` (subcomando), `rust/kf/tests/golden_panel_hook.rs`.
- **Done when:** `kf painel estado a-correr` numa fila simulada escreve o mesmo JSON que o evento UserPromptSubmit do hook; golden verde.
- **Gate:** `cargo test -p kf-painel && cargo test -p kf --test golden_panel_hook`
- **Risco:** divergir do formato do hook | mitigação: partilhar `transitar` (não duplicar) + golden igual para os dois caminhos | gatilho: golden a divergir.
- **Time-box:** 50 min
- **Parallel:** -

### 2. Heartbeat `kf painel vivo` + deteção lazy de painel parado
- **What:** `kf painel vivo` escreve `vivo` (timestamp) no ficheiro de estado do SP; `kf painel parado [--slug S]` (ou campo no `sp-estado --listar`) classifica parado = sem `vivo` recente E sem atividade em git (`git log -1` do ramo) nem mtime do ficheiro do SP além de `KF_PAINEL_LIMITE_S`; `sp-loop check` usa essa classificação em vez de só do journal.
- **Scope:** `rust/kf-painel/src/lib.rs`, `rust/kf-vault/src/cmd/sp_loop.rs`, `rust/kf-sp/src/sp_state.rs`/`sp_journal_agent.rs` (campo `interrompido`), `rust/kf/src/commands.rs`.
- **Done when:** painel simulado sem heartbeat/atividade além do limite é classificado parado por `sp-loop check` e por `sp-estado --listar`; com heartbeat recente, vivo.
- **Gate:** `cargo test -p kf-painel && cargo test -p kf-vault && cargo test -p kf-sp`
- **Risco:** mudar rc do `sp-loop check` e partir o hook Stop | mitigação: caracterização do rc antes; só acrescentar condição, nunca remover | gatilho: golden do sp-loop falhar.
- **Time-box:** 50 min
- **Parallel:** -

### 3. Adaptar michi e sp-loop aos comandos
- **What:** `.claude/skills/michi/` (SKILL.md + `references/michi-orquestracao.md`): chamar `kf painel estado` nos pontos onde hoje dispara o hook (pergunta, fim de fase, fim de turno); skill `sp-loop` (vault worktree) e `kf sp-loop` chamarem `kf painel vivo` no tick. Hook `kf-painel-hook` inalterado (acelerador opcional).
- **Scope:** `.claude/skills/michi/*` (repo); `.claude/skills/sp-loop/SKILL.md` (worktree do vault).
- **Done when:** michi referencia `kf painel estado` nos três pontos; sp-loop referencia `kf painel vivo`; nenhuma instrução antiga do hook removida (retrocompat).
- **Gate:** `grep -c "kf painel estado" .claude/skills/michi/SKILL.md` ≥ 1 e diff só aditivo nos dois skills.
- **Risco:** skills divergirem entre repo e instalação (`~/.kaizen-flow/core/skills`) | mitigação: editar a fonte no repo e correr `kaizen init`/self-update no fim | gatilho: diff ≠ 0 após instalar.
- **Time-box:** 30 min
- **Parallel:** -

### 4. Teste hermético sem hooks + docs
- **What:** teste de integração: painel simulado só com comandos `kf` (estado → vivo → estado done) é detetado como vivo, parado (após limite com `KF_AGORA` adiantado) e concluído; fixtures em temp dirs únicos, sem tocar em `~/.local/share/kaizen-flow`; atualizar `docs/estado-paineis.md` (secção `kf painel estado`/`vivo`, heartbeat, limite) e linhas kf-painel/kf-sp em `docs/feature-map.md`.
- **Scope:** `rust/kf/tests/` (novo `panel_no_hooks.rs`), `docs/estado-paineis.md`, `docs/feature-map.md`.
- **Done when:** teste verde sem nenhum hook invocado; docs descrevem o comando e o heartbeat; feature map atualizado no mesmo commit.
- **Gate:** `cargo test -p kf --test panel_no_hooks`
- **Risco:** fixture tocar no estado real | mitigação: `SP_FILA_ROOT`/`KF_AGORA` por teste | gatilho: teste falhar fora do CI.
- **Time-box:** 40 min
- **Parallel:** -

### 5. Gates + ship
- **What:** os 2 gates do SP (`cargo test -q --workspace`, `cargo clippy -q --workspace -- -D warnings`); `/auditar`; PR; CI verde; merge.
- **Scope:** todo o repo.
- **Done when:** gates rc 0, PR mergeado.
- **Gate:** gates do SP rc 0.
- **Risco:** CI falhar por flake | mitigação: relançar o job; nunca enfraquecer teste | gatilho: job vermelho sem mudança no diff.
- **Time-box:** 20 min
- **Parallel:** -

## Auditoria por fase
| phase | existe hoje | muda depois | redundant? |
|---|---|---|---|
| 1 | só hook escreve estado | comando escreve o mesmo ficheiro | não |
| 2 | sem heartbeat; parado só por journal | heartbeat + deteção lazy | não |
| 3 | michi/sp-loop dependem do hook | chamam comandos explicitamente | não |
| 4 | teste golden só com hook | teste hermético sem hook | não |
| 5 | - | gates do SP | não |

## Risks
- Quebrar o hook atual → partilhar `transitar` e golden comum (fase 1); caracterização de rc do `sp-loop check` antes de mudar (fase 2).
- Divergência repo↔instalação de skills → editar fonte e reinstalar no fim da fase 3.
- Fixture não hermética → `SP_FILA_ROOT`+`KF_AGORA` sempre explícitos nos testes.

## Out of Scope
- Daemon/vigia residente (deteção é lazy); mudar o esquema do ficheiro de estado para além do campo `vivo`; reescrever `kf-hooks.ts` do pi (hook fica como está); harnesses novos.

## Cortes
- Sem daemon nem vigia residente: a deteção de painel parado é lazy (`sp-loop check`, `sp-estado --listar`), não se reintroduz o vigia removido pela ADR 0010.
- Sem tocar em `core/pi/extensions/kf-hooks.ts`: o hook permanece acelerador opcional com o mesmo comportamento.
- Sem comando `kf painel watch`/`list` novo: o estado lê-se com `kf sp-estado --listar` que já existe.

## Rollback Plan
- `git checkout` do ramo; nenhum estado externo muda além do campo `vivo` (aditivo, ficheiros antigos leem-se na mesma).

## Open Questions
- Nenhuma.