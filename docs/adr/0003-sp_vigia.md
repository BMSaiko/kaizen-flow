# ADR 0003: família `sp_vigia`: fica em Python

**Estado:** substituído por [ADR 0010](0010-remover-factory-orquestracao.md) (2026-11-30) · **Aceite:** 2026-11-28 · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

> A família morreu com a fila que vigiava (`sp-fila-vigiar.py` removido em `a4d4a8f`, PR #275; SP `kaizenflow-remover-sp-fila-2026-11-30`). O ADR fica só como registo da decisão de não migrar; não há peça a revisitar.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `sp_vigia.py` (698 loc) + `sp_vigia_reacao.py` (188 loc); 4+0 menções a `subprocess`, 6+1 refs, com teste |
| Subprocess / dependência de terminal | Alta: lê painéis e agentes `herdr`, faz merge (lock `sb-agent`), limpa worktrees, lança o SP seguinte. |
| Testabilidade | Boa (ticks puros `passo(ctx, mem)`), mas depende de `sp_fila_*`, `painel_backend`, `herdr_ops` (todos Python). |
| Ganho de latência | Processo de longa duração: um arranque por fila, tick a cada evento do herdr. O custo de arranque amortiza-se em zero. |

## Porquê
A lógica de decisão (puro) é a parte portável, mas só ganha com a fila inteira em Rust; migrar o vigia sozinho cria fronteira de processo por tick. Revisitar se `sp_fila` e `painel_backend` migrarem.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
