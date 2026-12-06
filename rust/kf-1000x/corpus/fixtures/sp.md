---
status: Doing
created: 2026-12-02T00:00:00Z
updated: 2026-12-06T01:29:31Z
phase: SP
slug: kaizenflow-1000x-2026-12-02
date: 2026-12-02
project: kaizenflow
priority: P3
modo: manual
michi_modelo: simples
commit: pergunta
push: nunca
pr: nunca
merge: nunca
parent: kaizenflow-program-01-kaizenflow-2026-12-02
grill: 1
origem: future-sps/01-kaizenflow/1000x.md
---
# Super Prompt - kaizenflow-1000x-2026-12-02 (2026-12-02)

## Grill-me (antes de criar)
- Nota-origem: `future-sps/01-kaizenflow/1000x.md`. Confirmar âmbito, critérios de prova e linguagem (default: Rust para automação determinística).

## 1. Role
Agente responsável por executar a tarefa descrita na nota de origem `1000x`.

## 2. Context
Skill que deve

Melhorar otimizar minimizar e remover codigo do kaizenflow para  melhore em 1000× sem perder nenhum funcionalidade

Melhorar oq funciona e oq funciona parcialmente
Remover oq n funciona ou nunca foi usado
Minimiza tudo oq funciona
Otimizar tufo oq funciona

Isto tudo sem partir nada

Fazer o impossível possivel

Sempre em rust

### Adições (grill 2026-12-06)
A skill é loopável (como `/loop`, `ScheduleWakeup`) e tem 4 modos:
- `speed`: otimizar o que funciona, medido por benchmark
- `prune`: remover metade do código sem partir nada
- `prop`: cada bug encontrado e corrigido vira property test
- `prove`: invariantes implícitas explicitadas, provadas formalmente ou com contra-exemplo

## 3. Objective (single sentence)
Criar a skill `/1000x` (o entregável é a skill, que o user chama depois; este SP não otimiza o kaizenflow). Rust-first, do kaizen-flow, loopável, com os modos `speed`, `prune`, `prop` e `prove`, que torna o kaizenflow mais rápido e metade mais pequeno sem perder funcionalidade, com bugs fixados em property tests e invariantes provadas ou refutadas.

## 4. Success criteria (verifiable)
- `speed`: benchmark antes/depois (hyperfine/criterion) por comando `kf`; ataca o gargalo medido; meta 1000x em cada comando; não se aceita «não cabe»: se o limite é o arranque do processo, muda-se a arquitetura (daemon, binário único, cache, zero subprocessos) até o gate passar.
- `prune`: corte só passa o gate: cobertura (`cargo-llvm-cov`) + mutação (`cargo-mutants`) + diff de comportamento (mesmos outputs num corpus gravado antes/depois); código sem uso/sem prova de equivalência não é cortado. Meta: remover ≥50 % das linhas; abaixo disso a iteração não termina, repete com ataques mais fortes (mais testes para provar equivalência, não menos cortes).
- `prop`: um bug só fecha quando existe um property test (`proptest`) que falha sem o fix e passa com ele; bugs já corrigidos (changelog/improvement-backlog) migrados em lote.
- `prove`: invariantes implícitas listadas por módulo; cada uma com `proptest` (contra-exemplo) e, se couber, harness `Kani`; o que não cabe é refatorado (inteiros/enums, unwind) até caber; «não provado» só fica como estado transitório, nunca como resposta final.
- Loop: cada iteração faz um modo, corre o gate e termina com o estado em disco; sem `AskUserQuestion` (regra de loops); pára no orçamento/hora final ou sem ganho.
- Encaixe no workflow kaizen-flow só em: fases 5-7 (junto do `/auditar`: `prop` + `prove`), pós-fix de bug (`prop`), `ronda`/`manutencao` (`prune` + `speed`), e `/x` a pedido. Em mais nenhum ponto.
- Ferramentas instaladas e fixadas (hoje só cargo/clippy/miri): `cargo-llvm-cov`, `cargo-mutants`, `kani-verifier`, `hyperfine`, `proptest` como dev-dependency.

## 5. Constraints / invariants
- Não partir funcionalidade existente: nenhum corte sem o gate do `prune`.
- Automação em Rust, código e nomes em inglês, sem comentários; sem atribuição a agentes em commits.
- Corrigir na origem, nunca contornar a deteção de um erro.
- Fora de âmbito: reescrever o kaizenflow noutra linguagem; provar o que depende de I/O externo.

## 6. Seams (public interfaces to test / change)
- Skill `.claude/skills/<nome>/` (4 modos, args, estado de loop).
- Binário/subcomando Rust do kf para os gates (bench, coverage, mutants, behavior diff, kani).
- Pontos de encaixe: `/auditar`, hook pós-fix, `ronda`, `manutencao`.

## 7. Steps (numbered, ordered)
1. Spike: instalar as ferramentas e confirmar que correm no kaizen-flow (`spike: incerto` para Kani).
2. Corpus de comportamento gravado + harness de diff antes/depois.
3. Modo `prop` (migrar bugs já corrigidos) e hook pós-fix.
4. Modo `prune` com o gate completo, em loop.
5. Modo `speed` com benchmarks base por comando.
6. Modo `prove`: inventário de invariantes, proptest, Kani onde couber.
7. Ligar nos pontos de encaixe; provas anexadas.

## 8. Done-when
Os 4 modos correm em loop com os gates; relatório com ganho medido, % de código removido com diff de comportamento vazio, bugs migrados para property tests e lista de invariantes (provada/refutada/não provada).

## Decisões
- Uma skill com 4 modos, cada um loopável: partilha o corpus e os gates.
- Encaixe só em auditar (5-7), pós-fix, ronda/manutencao e `/x`: sem automatismo noutras fases.
- Gate do `prune` = cobertura + mutação + diff de comportamento: «sem partir nada» tem de ser provado, não suposto.
- Prova = proptest + Kani: contra-exemplos rápidos e prova limitada; o resto «não provado».
- `speed`: meta 1000x por comando, medida; mede-se para achar o gargalo e depois removê-lo, não para justificar o limite.
- Assunção: instalar cargo-llvm-cov, cargo-mutants, kani-verifier, hyperfine é aceitável.

## Spike (2026-12-06)
- Instaladas e a correr: hyperfine 2.0.0, cargo-mutants 27.1.0, cargo-llvm-cov 0.9.3, kani 0.68.0 (`cargo kani setup` feito).
- kaizen-flow Rust: 24 crates, ~64 mil linhas, sem `proptest` em nenhum `Cargo.toml`.
- `kf --test engine_latency` (mediana de 100 chamadas ≤ 5 ms) falha sob `cargo llvm-cov` por causa da instrumentação e passa sem ela.
- Kani: ainda sem harness corrido; o risco `spike: incerto` mantém-se até haver um.

## Decisões (spike)
- Gate de cobertura do `prune`: `cargo llvm-cov --no-fail-fast` a excluir `engine_latency`, para não falhar por instrumentação.
- `engine_latency` fica como gate do `speed`, sem instrumentação; o orçamento de 5 ms por chamada é o baseline.

## Spike Kani (2026-12-06)
- `kf-core::context_guard::state`: `state_limit_dominates` provado (para `limit > 0`, `tokens >= limit` dá `"limite"`).
- `state_is_monotonic` não terminou em 500 s: multiplicação `f64` com `limit` simbólico é pesada para o CBMC. Fica «não provado».
- Sem `#[kani::unwind(N)]` a comparação de strings (`memcmp`) não termina.
- Harnesses revertidos; o repo kaizen-flow ficou limpo.

## Decisões (Kani)
- Todo o harness Kani leva `#[kani::unwind(N)]` explícito.
- Funções com `f64` ou strings são refatoradas para inteiros ou enums antes de serem provadas; a monotonia de `state` usa proptest ou aritmética inteira.
- Risco `spike: incerto` do Kani: fechado, com este limite conhecido.

## Baseline speed (2026-12-06)
Hyperfine 2.0.0, `-N`, 5 warmups, 100 corridas, binário `target/release/kf` do kaizen-flow.

| Comando | Mediana | Mínimo |
|---|---|---|
| `kf engine frontmatter --file <sp> --json` | 4,45 ms | 2,38 ms |
| `kf engine list --valor '[a, b]' --json` | 4,02 ms | 2,28 ms |
| `kf context-budget` | 4,71 ms | 2,81 ms |

- `kf sp-list` sem argumentos sai com código 2: ficou de fora; o binário release pode estar desatualizado face ao instalado.
- As medianas já estão junto do orçamento de 5 ms do `engine_latency`; o custo dominante é o arranque do processo.

## Decisões (speed)
- Os ~4 ms por chamada são o ponto de partida, não o teto: o arranque do processo também se ataca (daemon residente, binário único, cache), até 1000x.
- Antes de qualquer otimização, medir também os comandos pesados (`sb health`, ship, michi) para achar o gargalo real.

## Postura da skill (2026-12-06)
- Ser delirante: fazer de tudo e tornar o impossível real. Proibido o raciocínio «não é realista»/«não cabe»/«não dá»; cada limite encontrado vira o próximo alvo.
- A ambição não dispensa o gate: o impossível só conta como feito quando o gate (benchmark, diff de comportamento, mutação, prova) o mostra.

## Entregável (2026-12-06)
- Este SP entrega a skill `/1000x`; o user chama-a depois, em loop, sobre o kaizenflow. Medições e provas do spike são só referência para a construir.
- Fora de âmbito deste SP: aplicar as otimizações, cortes e provas ao kaizenflow (isso é o que a skill faz quando chamada).
- Baseline de referência para a skill (hyperfine, saída 0): `sp-list` 188 ms, `sp-preflight` 155 ms, `doc-list dp --all` 94 ms, `link --check` 58 ms, comandos leves ~4 ms.
