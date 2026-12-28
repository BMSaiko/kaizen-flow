---
name: michi
description: Orquestra o ciclo de um projeto ou SP em 5 fases (entender, plano, fazer, verificar, ship), com fazer, verificar e ship obrigatórias. Usar para executar um SP («executa o SP»), continuar o ciclo de um SP em curso ou levar uma ideia até ao merge.
version: 3.0
model: sonnet
effort: low
---

# michi

O binário decide o passo seguinte; não o deduzir de memória.

1. `kf next <SP>` (sem argumento: o do ramo atual, o único em Doing ou o próximo em TODO). Dá `cmd`, a fase e o porquê; `--json` para ler por programa.
2. Com `bloqueio`: resolver isso primeiro. Com EC, o próprio `cmd` repara ou mostra a causa.
3. Se o porquê nomear uma skill (`dr`, `dp`, `da`, `verify`, `dogfood`, `auditar`, `kf-ship`), carregá-la e fazer o trabalho **antes** do `cmd` que fecha o passo.
4. Correr o `cmd` tal e qual e voltar a 1, até «nada a fazer».

Regras: nunca fechar um passo sem prova; `merge`, `push` e PR só com a autorização do SP; mesmo `cmd` duas vezes sem progresso = parar e dizer a causa. SP com `## Progresso`: executar logo o `Próximo passo`, ler só os ficheiros de `Ler` e não explorar o repo; ler mais só quando o passo o exigir. Só há perguntas em `modo: manual` ou quando o `bloqueio` pede um humano.

Sem SP (só uma ideia): skill `super-prompt`. Opções (`--auto`, `skip <fase>`), escalões, modos, provas, programas e handoff: `references/michi-ciclo.md`; ler a secção de que precisas.

`/michi help` (ou `--help`, `-h`, `?`): responder com o bloco Usage de `references/michi-help.md`, sem iniciar o ciclo. Antes do sign-off do DP, confrontar o SP com o repo: `references/michi-sp-forks.md`.
