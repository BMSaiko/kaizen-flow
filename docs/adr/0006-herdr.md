# ADR 0006: família `herdr_*`: fica em Python

**Estado:** aceite (2026-11-28) · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `herdr_ops.py` (195, 7 menções a `subprocess`, 4 refs), `herdr_fake.py` (86), `herdr-e2e-multiprojeto.py` (111, 8), `herdr-spike-agent.py` (87, 6) |
| Subprocess / dependência de terminal | Total: único sítio que fala com a CLI `herdr` 0.9.5. |
| Testabilidade | `herdr_ops`/`herdr_fake` com teste; os dois `herdr-*` são spikes/e2e sem teste. |
| Ganho de latência | Cada chamada paga a CLI `herdr` (JSON sobre processo); o Python não é o gargalo. |

## Porquê
O contrato é a CLI externa, fixada em spike (`docs/herdr-agent-spike.md`); `herdr_fake` é um dublê Python usado por `painel_backend`. Migrar só faz sentido depois de `painel_backend` (ADR 0001); os dois scripts sem teste são descartáveis, não migráveis.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
