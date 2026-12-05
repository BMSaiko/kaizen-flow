# Relatório final: migração Python → Rust

Programa `kaizenflow-rust-migracao-2026-11-27`, fecho pelo SP `kaizenflow-rust-orquestracao-decisao-2026-11-27` (2026-11-28).

## Resultado
- **Migrado:** 12 de 117 scripts não-teste (10,3 %) e 1900 de 21 652 loc Python (8,8 %) têm equivalente em `kf` (estado `em-migração` ou `rust`). Baseline 2026-11-27: 108 scripts; os +9 são scripts novos, não migrados.
- **Rust:** 6004 loc em 6 crates (`kf`, `kf-core`, `kf-config`, `kf-disco`, `kf-modelos`, `kf-sp`).
- **Subprocess restante em Python:** 134 menções (baseline: `painel_backend` 23, `ds-verify` 8, `herdr-e2e` 8, `herdr_ops` 7, `handoff_pane` 6).
- **Decisão:** as 7 famílias de orquestração **ficam em Python** (ADRs 0001-0007), sem spikes e sem SPs filhos «migra». A migração pára nas folhas puras.

Comandos de métricas: `python -I core/scripts/kf_rust_metricas.py` (JSON, reprodutível).

## Comandos no dispatcher Rust
Scripts com equivalente `kf` (tabela de `docs/rust-migracao.md`): `context-guard`, `da-stop`, `dr-check`, `plan-validate`, `sp-escalao`, `sp-list`, `sp-prova`, `sp-validate-hook`, `sp-validate`. Canário `KF_RS=<comando>`; sem binário ou sem `KF_RS`, corre o `.py`.

## Latências (mesma máquina, Python vs `kf`)
Comando: `cargo build --release --manifest-path rust/Cargo.toml` e `python -I core/scripts/kf_rust_latencia.py -n 20 --warmup 3 --json`. Tempo de parede (ms), mediana de 20 corridas após 3 de aquecimento, sobre o 1.º caso de `fixtures/parity-<cmd>` (ficheiros materializados numa pasta temporária por corrida).

| comando | `.py` p50 ms | `kf` p50 ms | ganho |
|---|---|---|---|
| `context-budget` | 39.18 | 2.05 | 19.1× |
| `context-guard` | 59.62 | 1.74 | 34.3× |
| `da-stop` | 76.89 | 1.74 | 44.2× |
| `dr-check` | 39.97 | 3.28 | 12.2× |
| `plan-validate` | 40.99 | 6.07 | 6.8× |
| `sp-escalao` | 95.01 | 1.92 | 49.5× |
| `sp-list` | 118.34 | 2.37 | 49.9× |
| `sp-prova` | 104.69 | 1.93 | 54.2× |
| `sp-validate` | 114.83 | 2.49 | 46.1× |

Arranque (`core/scripts/kf-bench.py -n 30 --warmup 3`): `python -I -c pass` 17,6 ms · `kf --version` 1,4 ms · `python -I core/scripts/wez.py --help` 100,4 ms (medição histórica; `wez.py` já foi portado para `kf wez`).

Leitura: o ganho (6× a 57×) vem do arranque do interpretador e dos imports, por isso só compensa em comandos curtos e frequentes (hooks, gates, `sp-*`). Em orquestração o tempo é do multiplexer, do `herdr`, do `gh` ou do `claude`.

## Decisões por família
| Família | Decisão | Razão curta |
|---|---|---|
| `painel_backend` | fica | 23 subprocess, 45 importadores Python, interface in-process |
| `wez` | fica | CLI interativa; ganho de ~99 ms irrelevante |
| `sp_vigia` | removido | removido com a fila que vigiava ([ADR 0010](adr/0010-remover-factory-orquestracao.md)) |
| `kf_factory` | removido | fábrica removida; sem fábrica não há loop ([ADR 0010](adr/0010-remover-factory-orquestracao.md)) |
| `handoff*` | fica | evento raro; terminal |
| `herdr_*` | fica | contrato é a CLI externa; migrar só após `painel_backend` |
| `kf_term_*` | fica | finos sobre `wez`/`herdr` |

## Dificuldades
- O baseline conta menções à palavra `subprocess`, não chamadas; a métrica segue a mesma regra para ser comparável.
- O binário `kf` não estava compilado; sem ele os testes de paridade saltam. Os números acima são de uma compilação `release` local.
- A medição inclui o arranque do processo e a criação da pasta temporária do caso (igual nos dois lados); varia com a máquina, por isso o relatório regista comando e n.

## Em aberto
- `/kaizen-sync` após o merge do BMS (merge: nunca neste SP).
- Remover os `.py` portados (hoje fallback) é decisão do BMS, fora deste SP.
- Rever os ADRs se uma folha pura sair destas famílias para um caminho quente.
