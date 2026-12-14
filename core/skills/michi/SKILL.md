---
name: michi
description: Orquestra o ciclo de um projeto ou SP, do grill ao commit, com gates, prova e reflect por fase. Usar para executar um SP ou levar uma ideia até ao commit.
version: 2.8
model: sonnet
effort: low
---
## michi — orquestrador do ciclo de projeto

**Fluxo:** dr → grill → dp → da → gates → auditar → review → docs → ship → report → reflect → commit. **Regras duras:** prova e reflect por fase; commit, push e merge só com autorização (§Regras transversais).

**Help:** `/michi help|-h|?` só mostra a Usage. Uso: `/michi [--auto] [<idea>|<SP>]`, `skip <fase>`, `go to DA`.

## Fases

| # | Fase | Skill / comando | Gate de saída | Decide |
|---|---|---|---|---|
| 1 | Grill (DR antes, por defeito) | `/grill-me` | decisões alinhadas; SP de 8 secções salta 1-2 | {{userName}} |
| 2 | Deep Research | `/dr` | síntese de 1 ecrã | agente |
| 3 | Deep Planning (TDD) | `/dp` | auditoria por fase + pattern-fit; sign-off | {{userName}} |
| 4 | Deep Acting | `/da` | prova por fase + `/reflect fase` | agente |
| 5 | Gates | `kf sp-gates` | cada comando com RC; falha = corrigir e repetir tudo | agente |
| 6 | Auditoria | `/auditar` (rapido/normal) | sem achados abertos (ou decisão do {{userName}}) | agente / {{userName}} |
| 7 | Review | `/auditar` ciclo (`kf sp-revisor`, revisor independente) | APROVADO; ESCALAR após 3 iterações | agente / {{userName}} |
| 8 | Docs | `references/michi-docs.md` | README/MOC/CHANGELOG ou skip justificado; prova em `## Docs` | agente |
| 9 | Ship | `/kf-ship` (inclui `/pr-fase`) | PR + CI verde; merge só se o método e `merge:` permitirem | agente |
| 10 | Report | `/report` (`kf sp-report`) | 5 secções; «Dificuldades» preenchida | agente |
| 11 | Reflect | `/reflect final` | A/B/C proposto; o {{userName}} aplica | {{userName}} |
| 12 | Commit | `/commit-msg` → `/commit` | `COMMIT_*.md` aprovado | {{userName}} |

Fases `dr`, `dp`, `da`: carregar a skill com `Skill` (escrever `/dr` não a carrega; o hook `kf skill-fase-aviso` avisa). **2b Spike** (só com `spike: incerto`): `michi-orquestracao.md`, `michi-spike.md`.

`skip <fase>` salta a fase (`skip auditar|review`; nunca os gates). SP completo: `kf sp-fechar <slug>` com `## Prova de done`. Nunca omitir `PRÓXIMO FILHO`/`ÚLTIMO FILHO`: manual = `AskUserQuestion`, auto = sem perguntar (`kf sp-fechar --next` abre o próximo; a mãe fecha com todos os filhos Done, numa worktree `michi-lifecycle.md` §Fecho).

## Arranque

0. Após handoff/`/clear`: se `kf sp-loop status` mostra um loop a correr, `kf sp-loop resume` primeiro (volta a ser dona do guard) e seguir o SP que indicar, sem perguntas.
1. `kf sp-estado <slug>`, pré-voo e ler `perfil`/`max_tentativas`/`parar_se`. SP vazio = Grill; correr o Arranque todo e a «sessão suja» (`michi-orquestracao.md`) antes da fase 1. «SP não encontrado»: ramo atrás de `master` → `git merge master` e repetir.
2. **Obrigatório, sem `skip`:** SP em TODO: `kf sp-move <slug> --start` no checkout principal move o SP e as mães para Doing em `master`, comita (só o SP) e faz push ANTES de criar a worktree (senão ficam ocultos); falha de commit/push = parar, sem worktree. Só depois `kf sb-worktree ensure <slug>` se existir (senão `git worktree add`); editar pelo caminho absoluto da worktree; `merge` + `clean` só no fecho com o SP em Done.
3. `kf tab-title <slug>` e seguir nesta sessão, sem `Agent`. Painel só com `--painel`. Em painel ou `--handed`: não relançar.
3b. SP novo em auto: `kf sp-aprovar <slug> --verificar`; rc 1 = por aprovar: recusar e dar a instrução (`kf sp-resumo`, «sim» do user, `kf sp-aprovar`).
4. Modo: `--auto` ou `modo: auto` no frontmatter = sem `AskUserQuestion` (`modo: manual` = sem auto, sem pergunta); sem nenhum, perguntar «com/sem auto».
   Se o `sp-estado` diz `execução: por escolher` (SP-mãe com filhos), mesmo em `modo: manual`, `AskUserQuestion` «sequencial ou paralelo?» (sem defeito) e gravar antes de lançar: `kf sp-execucao <slug> sequencial|paralelo`; com `execucao:` preenchido, não perguntar. Depois `kf sp-handoff --spawn <slug>...` (um painel por SP, máx. `--max`).
5. Checkpoint: `kf michi-checkpoint save|restore` antes da DA e na paragem por gate.
6. Journal: em cada fase `kf sp-journal inicio --slug <slug> --fase <fase> --passo <fase>` e no fim `fim` (`estado` só lê; a retoma é do resume-orfaos).

Hooks, sessão suja, handoff, painéis: `michi-orquestracao.md`.

## Regras transversais

- **Prova por fase** de entrega antes de fechar e do handoff, em `proofs/` (`kf sp-prova`; `michi-prova.md`).
- **Reflect por fase** em `## Reflect` do SP; **final** antes de propor o commit (skill `reflect`).
- **Pushback do {{userName}}** («está errado»): recomeçar na fase a montante, por defeito Grill (`michi-orquestracao.md`).
- **Commit/push/merge**: regra única em `michi-modo-auto.md` §Proibições e §Autorizações; worktree para dev em `michi-worktree-merge.md`.
- **Vários SPs em sequência**: `kf sp-loop start --sps a,b|--program <slug>|--count N`; o hook Stop `kf sp-loop check` mantém o loop até todos em Done (sem perguntas; falha: `kf sp-loop fail <slug> --reason`).
- **Passagem de sessão num SP**: só `sp-handoff` (nunca `/handoff`/`/clear` à mão), com `Reflect <fase>` já em `## Reflect` do SP; com `sp-loop` ativo, `kf ronda-handoff --loop sp-loop` (grava o handoff pendente e liberta os hooks Stop).
- **Ciclo de vida** TODO → Doing → Done com `kf sp-move`; `/michi status`.

## Ver também

`michi-style.md`, `michi-pitfalls.md` (índice `michi-pitfalls-index.md`): só a relevante · `reflect` · `michi-skip-grill-play.md` · `kf skill-cut`
