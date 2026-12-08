# ADR 0005: família `handoff*`: fica em Python

**Estado:** aceite em 2026-11-28, **substituído em parte** pelo [ADR 0012](0012-handoff-rust-emenda-0005.md) (2026-12-06): `handoff` e `sp-handoff` passaram a `kf handoff`/`kf sp-handoff` em Rust; `handoff_resume` seguiu o mesmo caminho (`kf handoff-resume`, `.py` removido em 2026-12-08); `handoff_pane` continua Python e `handoff_spawn` ficou reduzido às primitivas de painel (2026-12-08, SP `kaizenflow-port-rust-engine-callers-handoff-remocao-2026-12-05`): o `spawn` de SPs em painéis passou para `kf sp-handoff --spawn`. · **Contexto:** SP `kaizenflow-rust-orquestracao-decisao-2026-11-27`, fecho do programa de migração por fronteira de processo.

## Decisão
**Fica em Python** (estado `python` em `docs/rust-migracao.md`). Sem spike: nenhum critério dá ganho real. Revisitar só se mudar a premissa indicada em «Rever quando».

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `handoff.py` (194), `handoff_pane.py` (351), `handoff_spawn.py` (217, hoje 54 só com as primitivas de painel), `handoff_resume.py` (81); 3+6+2+0 menções a `subprocess`, 17+6+4+0 refs, todos com teste |
| Subprocess / dependência de terminal | Alta: teclas e envio ao multiplexer, área de transferência, `/clear`. |
| Testabilidade | Boa nos ficheiros de handoff; o envio de teclas só se valida num terminal real. |
| Ganho de latência | Passagem de sessão é um evento raro (1 por SP/fase); o custo é o do multiplexer e do `claude`. |

## Porquê
`handoff_resume.py` (0 subprocess, 81 loc) é folha pura mas tem 0 refs e um custo/benefício nulo: ficaria um `kf` para um ficheiro que corre uma vez por sessão. O resto é terminal. A família fica inteira para não partir o contrato entre `handoff.py` e `handoff_pane.py`.

Medições de referência (mesma máquina, ver `docs/rust-migracao-relatorio.md`): arranque `python -I -c pass` 17,6 ms vs `kf --version` 1,4 ms (mediana de 30). Os comandos já migrados ganham 6× a 57× porque são folhas puras chamadas em hooks e gates; estes não.

## Consequências
- Nenhum SP filho de migração para esta família.
- A tabela de `docs/rust-migracao.md` mantém `python`; features novas desta família continuam em Python.

## Rever quando
- Uma folha pura (sem terminal) for extraída desta família e entrar num caminho quente (hook de turno ou gate repetido), ou
- as dependências Python da família migrarem (ver ADRs 0001, 0002 e 0006), tornando a fronteira de processo neutra.
