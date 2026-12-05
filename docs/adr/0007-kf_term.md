# ADR 0007: família `kf_term_*`: fica em Python (superado pelo ADR 0011: portado para `kf term`)

**Estado:** aceite (2026-11-28), parcial por [ADR 0010](0010-remover-factory-orquestracao.md) (2026-11-30) · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

> `kf_term_orq.py` e o subcomando `kaizen term orq` foram removidos (ADR 0010). A decisão mantém-se para `kf_term_arranque.py`, `kf_term_limpar.py` e `kf_term_ls.py`.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `kf_term_arranque.py` (176), `kf_term_limpar.py` (257), `kf_term_ls.py` (114), `kf_term_orq.py` (166); 3+3+3+2 menções a `subprocess`, 1+0+4+1 refs, todos com teste |
| Subprocess / dependência de terminal | Alta: `kaizen term ...` (arranque, limpeza, listagem, ORQ) sobre `wez`/`herdr`. |
| Testabilidade | Boa (todos com teste). |
| Ganho de latência | Comandos interativos de operador, um por ação humana; ~100 ms do Python não se sentem. |

## Porquê
São finos sobre `wez` e `herdr`: dependem das famílias 0002 e 0006, que ficam. Migrá-los antes deles inverteria a dependência.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
