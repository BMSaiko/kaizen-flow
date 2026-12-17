---
status: APPROVED
approved: 2026-12-06
project: kaizenflow
scope-gate: Delta
research-brief: knowledge/projects/kaizenflow/kaizenflow/dr/2026-12-06-1000x-skill-brief.md
created: 2026-12-06T12:00:00
---

# Plan: skill /1000x com subcomando Rust `kf 1000x` (modos speed, prune, prop, prove)

## Executive Summary
Scope Gate Delta: o DR cobre o encaixe, as ferramentas e o baseline. O entregável é a skill `/1000x` em `core/skills/1000x/` do kaizen-flow mais um crate Rust `kf-1000x` com os gates; este plano não otimiza o kaizenflow.

## Problem Statement
Não existe uma skill que, em loop, torne o kaizenflow mais rápido e mais pequeno sem perder funcionalidade, com bugs presos em property tests e invariantes provadas, tudo decidido por gates medidos.

## Context & Analysis
- Skills do workflow vivem em `core/skills/<nome>/SKILL.md` e são espelhadas em `.claude/skills/`; `manutencao` é o padrão de loop a copiar.
- Workspace Rust do kaizen-flow: 24 crates, ~64 mil linhas, sem `proptest`.
- Ferramentas instaladas (spike): hyperfine, cargo-mutants, cargo-llvm-cov, kani.
- Estado do loop em `.kaizen/estado/` escrito pelo binário Rust; sem Python.

## Assumptions
- ⚠️ `/auditar` aceita extensão por skill externa (por verificar na fase 7).
- ⚠️ Mutação sobre 64 mil linhas só é viável por crate com cache.
- Código novo só Rust, inglês, sem comentários.
- `kf --test engine_latency` fica fora do gate de cobertura e é gate do `speed`.

## Phases
### 1. Walking skeleton
- **What:** crate `kf-1000x` ligado ao `kf` (`kf 1000x status`), SKILL.md mínima, estado de loop em JSON.
- **Scope:** `rust/kf-1000x/`, `rust/kf/`, `rust/Cargo.toml`, `core/skills/1000x/SKILL.md`
- **Done when:** `kf 1000x status --json` devolve o estado e um teste de integração cobre ponta a ponta.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x && cargo clippy -p kf-1000x -- -D warnings`
- **Risco:** acoplamento ao `kf` partir outros crates | mitigação: crate isolado, sem deps do vault | gatilho: `cargo build --workspace` falha
- **Time-box:** 45 min
- **Parallel:** nenhuma

### 2. Corpus de comportamento e diff antes/depois
- **What:** `kf 1000x corpus record|diff`: grava saídas e RC de uma lista de comandos `kf` e compara.
- **Scope:** `rust/kf-1000x/src/corpus.rs`, fixtures do corpus
- **Done when:** diff vazio sobre o binário atual; diff não vazio e RC≠0 quando uma saída é alterada de propósito.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x corpus`
- **Risco:** saídas não determinísticas (datas, caminhos) | mitigação: normalização no harness | gatilho: diff não vazio entre duas gravações seguidas
- **Time-box:** 60 min
- **Parallel:** nenhuma

### 3. Modo prop e hook pós-fix
- **What:** `proptest` como dev-dependency; `kf 1000x prop` lista bugs do changelog/backlog sem property test e valida que o teste falha sem o fix; hook pós-fix só nos ficheiros alterados.
- **Scope:** `rust/kf-1000x/src/prop.rs`, `Cargo.toml` dos crates tocados
- **Done when:** lote inicial de bugs migrado, cada um com teste que falha sem fix e passa com ele.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x prop && cargo test --workspace --no-fail-fast`
- **Risco:** bug antigo sem seam testável | mitigação: refatorar o seam, nunca saltar | gatilho: bug sem teste após 2 tentativas
- **Time-box:** 90 min
- **Parallel:** [4, 5] depois da 2

### 4. Modo prune com gate completo
- **What:** `kf 1000x prune <crate>`: `cargo llvm-cov --no-fail-fast` (exclui `engine_latency`) + `cargo-mutants` + diff do corpus; só aprova corte com os três verdes; mede linhas removidas.
- **Scope:** `rust/kf-1000x/src/prune.rs`
- **Done when:** corte de teste aprovado com gate verde e corte que parte comportamento recusado; relatório com % de linhas removidas.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x prune`
- **Risco:** mutação lenta | mitigação: por crate, só ficheiros tocados, cache | gatilho: crate >20 min
- **Time-box:** 90 min
- **Parallel:** [3, 5]

### 5. Modo speed com benchmarks base
- **What:** `kf 1000x speed`: hyperfine por comando (`-N`, warmups, mediana), guarda baseline, compara e aponta o gargalo; `engine_latency` como gate.
- **Scope:** `rust/kf-1000x/src/speed.rs`
- **Done when:** baseline gravado para os comandos do SP; comparação acusa regressão e ganho.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x speed && cargo test -p kf --test engine_latency`
- **Risco:** ruído de medição | mitigação: mediana de 100 corridas, mínimo reportado | gatilho: variação >20 % entre duas corridas
- **Time-box:** 60 min
- **Parallel:** [3, 4]

### 6. Modo prove
- **What:** `kf 1000x prove`: inventário de invariantes por módulo; cada uma com proptest e, se couber, harness Kani com `#[kani::unwind(N)]`; estado provada/refutada/não provada.
- **Scope:** `rust/kf-1000x/src/prove.rs`, `rust/kf-core/`
- **Done when:** inventário gravado; `state_limit_dominates` provada via o comando; `state_is_monotonic` por proptest ou aritmética inteira.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test -p kf-1000x prove && cargo kani -p kf-core --harness state_limit_dominates`
- **Risco:** Kani não termina com `f64`/strings | mitigação: refatorar para inteiros/enums | gatilho: >300 s
- **Time-box:** 90 min
- **Parallel:** nenhuma

### 7. Skill completa e pontos de encaixe
- **What:** SKILL.md final (4 modos, loop sem `AskUserQuestion`, postura delirante, gates); ligar em `/auditar` (fases 5-7: prop+prove), pós-fix, `ronda`/`manutencao` (prune+speed) e `/x`; espelho em `.claude/skills/`.
- **Scope:** `core/skills/1000x/`, `core/skills/auditar/`, `.claude/skills/{1000x,manutencao,ronda}/`
- **Done when:** `kf skill-cut`/lint da skill rc 0; cada ponto de encaixe referencia a skill; relatório com ganho medido, % removida, bugs migrados e invariantes.
- **Gate:** `cd /home/bms/Documents/code/kaizen-flow/rust && cargo test --workspace --no-fail-fast && cargo clippy --workspace -- -D warnings`
- **Risco:** `/auditar` não aceita extensão | mitigação: ler a skill primeiro e adaptar | gatilho: sem ponto de extensão
- **Time-box:** 60 min
- **Parallel:** nenhuma

## Auditoria
| phase | existe hoje | muda depois | redundant? |
|---|---|---|---|
| 1 | nada | crate + skill + estado | no |
| 2 | nada | corpus + diff | no |
| 3 | sem proptest | prop + hook | no |
| 4 | `dead-code` (só deteção) | gate completo | no |
| 5 | `engine_latency` (5 ms) | baseline por comando | no |
| 6 | 1 harness revertido | inventário + Kani | no |
| 7 | auditar/manutencao sem 1000x | encaixes | no |

## Risks
- `prune` partir funcionalidade: mitigação gate triplo; gatilho: diff do corpus não vazio.
- Mutação/cobertura lentas: mitigação por crate e cache; gatilho: >20 min.
- Kani não termina: mitigação inteiros/enums + unwind; gatilho: >300 s.

## Out of Scope
Aplicar otimizações, cortes e provas ao kaizenflow (é o que a skill faz depois); reescrever noutra linguagem; provar I/O externo.

## Rollback Plan
Crate e skill novos e isolados: reverter os commits do ramo; nenhum código existente é alterado antes da fase 3.

## Open Questions
- Ponto de extensão do `/auditar` (fase 7).

## Cortes
- nenhum: fixture mínima
