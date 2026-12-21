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
| 1 | Deep Research | `/dr` | síntese de 1 ecrã | agente |
| 2 | Grill | `/grill-me` | decisões alinhadas; SP de 8 secções salta 1-2; perguntas já respondidas pelas docs (`kf docs-for`) saltam-se e citam a doc | BMS |
| 3 | Deep Planning (TDD) | `/dp` | auditoria por fase + pattern-fit; sign-off | BMS |
| 4 | Deep Acting | `/da` | prova por fase + `/reflect fase` | agente |
| 5 | Gates | `kf sp-gates` | cada comando com RC; falha = corrigir e repetir tudo | agente |
| 6 | Auditoria | `/auditar` (rapido/normal) | sem achados abertos (ou decisão do BMS) | agente / BMS |
| 7 | Review | `/auditar` ciclo (`kf sp-revisor`, revisor independente) | APROVADO; ESCALAR após 3 iterações | agente / BMS |
| 8 | Docs | `references/michi-docs.md` | README/MOC/CHANGELOG ou skip justificado; prova em `## Docs` | agente |
| 9 | Ship | `/kf-ship` (inclui `/pr-fase`) | PR + CI verde; merge só se o método e `merge:` permitirem | agente |
| 10 | Report | `/report` (`kf sp-report`) | 5 secções; «Dificuldades» preenchida | agente |
| 11 | Reflect | `/reflect final` | A/B/C; quickfix/crítico aplicados já, resto em backlog | BMS |
| 12 | Commit | `/commit-msg` → `/commit` | `COMMIT_*.md` aprovado | BMS |

Fases `dr`, `dp`, `da`: carregar a skill com `Skill` (escrever `/dr` não a carrega; o hook `kf skill-fase-aviso` avisa). **2b Spike** (só com `spike: incerto`): `michi-orquestracao.md`, `michi-spike.md`.

`skip <fase>` salta a fase e regista no journal (`kf sp-journal skip --slug S --fase F --motivo M`; `inicio` recusa fase canónica anterior sem `fim` nem `skip`; `kf fase-check --slug S` lista as em falta; `sp-fechar` exige todas feitas/saltadas, `--sem-fases` é o escape). Nunca os gates sem motivo. Migração de SPs em curso com journal anterior à ordem: `kf sp-journal skip` em lote das fases anteriores em falta. SP completo: `kf sp-fechar <slug>` com `## Prova de done`. Nunca omitir `PRÓXIMO FILHO`/`ÚLTIMO FILHO`: manual = `AskUserQuestion`, auto = sem perguntar (`kf sp-fechar --next` abre o próximo; a mãe fecha com todos os filhos Done, numa worktree `michi-lifecycle.md` §Fecho).

## Arranque

0. Após handoff/`/new`: `kf sp-handoff --ack <caminho-do-SP>` (confirma a retoma; sem ele há alerta aos 60 s); `kf sp-loop resume` se houver loop a correr; seguir o SP que indicar, sem perguntas.
1. `kf sp-estado <slug>` + pré-voo (inclui `kf docs-check --json`: aviso, nunca bloqueia; propõe `kf docs-init` se faltam docs); ler `perfil`/`max_tentativas`/`parar_se`. SP vazio = Grill; «não encontrado»: `git merge master` e repetir.
2. SP em TODO: `kf sp-move <slug> --start` (comita + push em `master` ANTES da worktree); só depois `kf sb-worktree ensure <slug>`; editar pelo caminho absoluto da worktree.
3. `kf tab-title <slug>`; seguir nesta sessão, sem `Agent`; painel só com `--painel` (em painel ou `--handed`: não relançar). 3b. SP novo em auto: `kf sp-aprovar <slug> --verificar` (rc 1 = recusar e instruir).
4. Modo: `--auto`/`modo: auto` = sem perguntas; `modo: manual` = sem auto; sem nenhum, perguntar «com/sem auto». Mãe com `execução: por escolher`: perguntar «sequencial ou paralelo?» e gravar `kf sp-execucao`; depois `kf sp-handoff --spawn` (um painel por SP).
5. Checkpoint: `kf michi-checkpoint save --slug <slug>` no fim de cada fase (a seguir ao `sp-journal fim`), antes da DA e na paragem por gate; `restore` retoma a janela seguinte sem reler a conversa. Log de CI/gate longo: nunca colar inteiro, `kf log-resumo --file <log>` (N linhas = `janela.logLinhas`).
6. Journal: `kf sp-journal passo <fase>/<passo>` abre o passo e fecha o anterior; `kf sp-journal fim` fecha; `kf sp-journal estado` dá JSON fixo (correr `retomar.comando`). Slug inferido; rc 4 = `reconstruir`.
7. Estado do painel sem hooks: `kf painel estado <estado> [--motivo T]` nos pontos onde hoje dispara o hook (pergunta, fim de fase, fim de turno); `kf painel vivo` regista heartbeat no início do trabalho. Hooks ficam como acelerador opcional.

Hooks, sessão suja, handoff, painéis, detalhe dos passos: `michi-orquestracao.md`.

## Regras transversais

- **Prova por fase** de entrega antes de fechar e do handoff, em `proofs/` (`kf sp-prova`; `michi-prova.md`).
- **Dogfood**: depois de construir, usar o artefacto de facto; difícil de usar para o agente ou para humano = cozinhar solução melhor antes de entregar.
- **Reflect por fase** em `## Reflect` do SP; **final** antes de propor o commit (skill `reflect`); `reflect final` corre `kf docs-check --changed` e encaminha deriva de docs como quickfix (aplicar já).
- **Pushback do BMS** («está errado»): recomeçar na fase a montante, por defeito Grill (`michi-orquestracao.md`).
- **Commit/push/merge**: regra única em `michi-modo-auto.md` §Proibições e §Autorizações; worktree para dev em `michi-worktree-merge.md`.
- **Vários SPs em sequência**: `kf sp-loop start --sps a,b|--program <slug>|--count N`; o hook Stop `kf sp-loop check` mantém o loop até todos em Done (sem perguntas; falha: `kf sp-loop fail <slug> --reason`).
- **Passagem de sessão num SP**: só `sp-handoff` (nunca `/handoff`/`/new` à mão), com `Reflect <fase>` já em `## Reflect` do SP; com `sp-loop` ativo, `kf loop-handoff --loop sp-loop` (grava o handoff pendente e liberta os hooks Stop).
- **Ciclo de vida** TODO → Doing → Done com `kf sp-move`; `/michi status`.

## Ver também

`michi-style.md`, `michi-pitfalls.md` (índice `michi-pitfalls-index.md`): só a relevante · `reflect` · `michi-skip-grill-play.md` · `kf skill-cut`
