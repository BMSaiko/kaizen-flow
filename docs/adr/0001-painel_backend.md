# ADR 0001: família `painel_backend`: fica em Python

**Estado:** aceite (2026-11-28) · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `painel_backend.py` (549 loc, 23 menções a `subprocess`, 45 refs, com teste) |
| Subprocess / dependência de terminal | Alta: abre, lê e fecha painéis de `wezterm`, `tmux` e `herdr` por CLI. |
| Testabilidade | Boa (`herdr_fake`, backends injetáveis), mas o contrato real é o dos multiplexers. |
| Ganho de latência | Cada chamada gasta o tempo do multiplexer (dezenas de ms a s); o arranque do Python (~18 ms) é ruído. Interface `Backend` consumida in-process por `sp_fila_*` e `sp-handoff`: portar obrigaria a fronteira de processo no meio de um loop em Python. |

## Porquê
É a família com mais subprocess e mais refs do repo; a regra «em dúvida é orquestração» aplica-se sem exceção. Os 45 importadores são Python; um `kf` teria de ser chamado por argv a cada `abrir/estado/fechar`, mais lento que a chamada direta.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
