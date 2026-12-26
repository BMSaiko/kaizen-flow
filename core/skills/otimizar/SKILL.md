---
name: otimizar
description: "Loop até uma hora final que otimiza e limpa um repo com medição antes/depois, um commit por alteração e um PR com CI verde. Usar com «/otimizar <repo> <hora final>»."
version: 1.0.0
---
# otimizar

`/otimizar <repo> <fim> [ações]`: `<repo>` é um nome em `<code_root>` ou um caminho; `<fim>` é `06:00`, `2h` ou `90m` (defeito `1h`); ações `otimizar`, `limpar`, `simplificar` (defeito: todas, por esta ordem). Um repo por loop.

## Perfil do repo
Ler `<vault>/knowledge/projects/<repo>/otimizar.md`: base do PR, gate, o que medir, intocável, permissões por defeito. Sem perfil: derivá-lo de `kaizen.config.json`, do CI e das docs do repo, confirmar no grill e gravá-lo.

## Grill (uma vez, antes do loop)
Uma só ronda com `kf perguntar` (protocolo: `michi/references/michi-perguntas.md`): permissões (`commit`, `push`, `PR`), com a do perfil à frente; duração se faltar. Sem resposta: só `commit`. Depois do grill não há mais perguntas: na dúvida escolher o menos destrutivo e registar «dúvida: X → Y».

## Arranque
1. `kf loop-state set otimizar --fim <HH:MM|Nh> --perm "<permissões>" --alvos "<repo>" --acoes "<ações>"` e `kf loop-state lock otimizar <repo>` (rc 1 = outro loop tem o repo: parar e dizer).
2. `kf sb-worktree ensure otimizar-<data> --repo <repo>`; escrever só na worktree. Ramo a partir da base do perfil.
3. Baseline: correr o gate do perfil e medir os alvos (≥ 10 execuções por comando). Gate vermelho antes de mudar: registar as falhas; não as contar como regressão.

## Ciclo
1. `agora ≥ fim`: ir a «Fecho». Senão escolher **um** alvo: o que a medição mostra pesar mais no uso diário.
2. Mudar e provar:
   - `otimizar`: medição antes/depois e saída igual (diff); sem ganho fora do ruído ou mais lento, reverter.
   - `limpar`: só apagar sem nenhuma referência (`Grep`); nunca apagar testes para o gate passar.
   - `simplificar`: mais curto ou mais claro, com os mesmos testes.
3. Um commit por alteração. Falha 2 vezes: reverter na worktree, registar e passar ao alvo seguinte. Entregar já, se as permissões derem `push` e `PR`: depois do 1.º commit verde, push e PR em draft; push a cada commit seguinte. Sem essas permissões, nada sai do local.
4. `kf loop-state log otimizar "<alvo>: <antes> → <depois>"` e `set ... --acao <ação>`; com `agora < fim`, `ScheduleWakeup(60, "/otimizar --tick")` e acabar o turno.
5. Sem alvo com valor depois de procurar em comandos, hooks, testes lentos, build e código sem referências: ir a «Fecho» antes da hora e dizer o que foi medido. Não inventar trabalho.

`--tick`: sem grill; `kf loop-state get otimizar` (sem estado ativo: parar). Contexto cheio: skill `loop-handoff`; `/otimizar --retoma <ficheiro>` segue a secção «Retoma» dela.

## Fecho
Acabar a alteração em curso, mesmo passada a hora. Conforme as permissões: gate completo, push, **um** PR para a base do perfil (o draft, se já existe, passa a pronto) com medições, decisões, tentativas revertidas e o que ficou por fazer; `kf ci-watch <pr>` (sem `--merge`) até verde. O PR fica aberto para o utilizador rever e decidir se aplica. Depois `kf loop-state unlock otimizar <repo>`, `kf loop-state clear otimizar`, `ScheduleWakeup stop`, `PushNotification` curta e relatório, com os efeitos colaterais (logs, ficheiros fora da worktree).

## Nunca
Fazer merge de um PR ou para a branch principal, nem com CI verde, nem com permissão ou resposta por timeout: o merge é sempre do utilizador. `--force`, `reset --hard`, `clean`, `stash`, `--no-verify`; o que o perfil marca intocável; migrations ou dados em produção; mexer em `.env*` ou segredos; mudar o que o utilizador vê ou o resultado de um comando.
