---
name: michi
description: Orquestra o ciclo de um projeto ou SP, do grill ao commit, com gates, prova e reflect por fase. Usar para executar um SP ou levar uma ideia até ao commit.
version: 2.8
model: sonnet
effort: low
---
## michi — orquestrador do ciclo de projeto

**Fluxo:** dr → grill → dp → da → gates → auditar → review → docs → ship → report → reflect → commit. **Regras duras:** prova e reflect por fase; commit, push e merge só com autorização (§Regras transversais).

**Help:** `/michi help|-h|?` responde só com a Usage e pára. Uso: `/michi [--auto] [<idea>|<SP>]`, `skip <fase>`, `go to DA`.

## Fases

| # | Fase | Skill / comando | Gate de saída | Decide |
|---|---|---|---|---|
| 1 | Grill (DR antes, por defeito) | `/grill-me` | decisões alinhadas; SP de 8 secções salta 1-2 | {{userName}} |
| 2 | Deep Research | `/dr` | síntese de 1 ecrã | agente |
| 3 | Deep Planning (TDD) | `/dp` | auditoria por fase + pattern-fit; sign-off | {{userName}} |
| 4 | Deep Acting | `/da` | prova por fase + `/reflect fase` | agente |
| 5 | Gates | `sp-gates.py` | cada comando com RC; falha = corrigir e repetir tudo | agente |
| 6 | Auditoria | `/auditar` (rapido/normal) | sem achados abertos (ou decisão do {{userName}}) | agente / {{userName}} |
| 7 | Review | `/auditar` ciclo (`sp-revisor.py`, revisor independente) | APROVADO; ESCALAR após 3 iterações | agente / {{userName}} |
| 8 | Docs | `references/michi-docs.md` | README/MOC/CHANGELOG atualizados ou skip justificado; prova em `## Docs` | agente |
| 9 | Ship | `/kf-ship` (inclui `/pr-fase`) | PR + CI verde; merge só se o método e `merge:` permitirem | agente |
| 10 | Report | `/report` (`sp-report.py`) | 5 secções, «Dificuldades» não vazia | agente |
| 11 | Reflect | `/reflect final` | A/B/C proposto; o {{userName}} aplica | {{userName}} |
| 12 | Commit | `/commit-msg` → `/commit` | `COMMIT_*.md` aprovado | {{userName}} |

Fases `dr`, `dp`, `da`: carregar a skill com `Skill` (escrever `/dr` não a carrega; o hook `skill-fase-aviso.py` avisa). Sem a skill, faz-se à mão; **2b Spike** (só com `spike: incerto`): `michi-orquestracao.md`, `michi-spike.md`.

`skip <fase>` salta a fase (`skip auditar|review`; nunca os gates). SP completo: `sp-fechar.py <slug>` com `## Prova de done`. Nunca omitir a linha `PRÓXIMO FILHO`/`ÚLTIMO FILHO`: manual = `AskUserQuestion`, auto = sem perguntar (`sp-fechar.py --next` abre o próximo; a mãe fecha quando todos os filhos estão Done) e fechar a mãe numa worktree (`michi-lifecycle.md` §Fecho).

## Arranque

1. `sp-estado.py <slug>`, pré-voo e ler `perfil`/`max_tentativas`/`parar_se`. SP vazio = Grill; correr o Arranque todo e a «sessão suja» (`michi-orquestracao.md`) antes da fase 1. «SP não encontrado»: ramo atrás de `master` → `git merge master` e repetir.
2. **Obrigatório, sem `skip`:** SP em TODO: `python -I scripts/sp-move.py <slug> --start` no checkout principal move o SP e as mães para Doing em `master`, comita (só o SP) e faz push ANTES de criar a worktree (para não ficarem «ocultos» nas worktrees); falha de commit/push = parar, sem worktree. Só depois `python -I scripts/sb-worktree.py ensure <slug>` se existir (senão `git worktree add`); editar pelo caminho absoluto da worktree; `merge` + `clean` só no fecho com o SP em Done.
3. `python -I scripts/tab-title.py <slug>` e seguir nesta sessão, sem `Agent`. Painel WezTerm só com `--painel`. Já dentro de um painel ou `--handed`: seguir sem relançar.
3b. SP novo em auto: `python -I scripts/sp-aprovar.py <slug> --verificar`; rc 1 = por aprovar: recusar e dar a instrução (`sp-resumo.py`, «sim» do user, `sp-aprovar.py`).
4. Modo: `--auto` ou `modo: auto` no frontmatter = sem `AskUserQuestion` (`modo: manual` = sem auto, sem pergunta); sem nenhum, perguntar «com/sem auto».
   Se o `sp-estado` diz `execução: por escolher` (SP-mãe com filhos), mesmo em `modo: manual`, `AskUserQuestion` «sequencial ou paralelo?» (caso a caso, sem defeito) e gravar antes de lançar: `python -I scripts/sp-execucao.py <slug> sequencial|paralelo`; com `execucao:` preenchido não perguntar. Depois `python -I scripts/sp-handoff.py --spawn <slug>...` (um painel por SP, máx. `--max`).
5. Checkpoint: `michi-checkpoint.py save|restore` antes da DA e na paragem por gate.
6. Journal: em cada fase `python -I scripts/sp_journal.py inicio --slug <slug> --fase <fase> --passo <fase>` e no fim `fim` (`estado` só lê; a retoma é do resume-orfaos).

Hooks, sessão suja, handoff, painéis: `michi-orquestracao.md`.
## Regras transversais

- **Prova por fase** de entrega antes de fechar e do handoff, em `proofs/` (`sp-prova.py`) (`michi-prova.md`).
- **Reflect por fase** em `## Reflect` do SP; **final** antes de propor o commit (skill `reflect`).
- **Pushback do {{userName}}** («está errado»): recomeçar na fase a montante, por defeito Grill (`michi-orquestracao.md`).
- **Commit/push/merge**: regra única em `michi-modo-auto.md` §Proibições e §Autorizações; worktree para dev em `michi-worktree-merge.md`.
- **Passagem de sessão num SP**: só `sp-handoff` (nunca `/handoff`/`/clear` à mão), com `Reflect <fase>` já em `## Reflect` do SP.
- **Ciclo de vida** TODO → Doing → Done com `sp-move.py`; `/michi status`.

## Style e Pitfalls

`michi-style.md`, `michi-pitfalls.md` (índice `michi-pitfalls-index.md`): só a relevante.

## See also

`reflect` · `michi-skip-grill-play.md` · `kf skill-cut`
