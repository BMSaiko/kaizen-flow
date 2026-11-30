# ADR 0004: família `kf_factory`: fica em Python

**Estado:** substituído por [ADR 0010](0010-remover-factory-orquestracao.md) (2026-11-30) · **Aceite:** 2026-11-28 · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

> A fábrica foi removida (pouco usada, e sem fila desde o SP `kaizenflow-remover-sp-fila-2026-11-30`). O ADR fica como registo da decisão de não migrar; o código não existe.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `kf_factory.py` (611 loc, 2 menções a `subprocess`, 1 ref, com teste) |
| Subprocess / dependência de terminal | Média: encadeia `sp-fila`, gates, `gh`/PR, merge e reflect; corre horas. |
| Testabilidade | Boa (estado em JSON, passos injetáveis). |
| Ganho de latência | Loop autónomo de horas; o arranque (~18 ms) é desprezável face a cada volta (minutos). |

## Porquê
Poucas menções a subprocess mas a lógica é coordenação de outros scripts Python e do `gh`; o risco de regressão num loop com merge autónomo supera qualquer ganho. Fica Python.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
