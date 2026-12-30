---
name: sp-loop
description: "Executa SPs em sequência até Done, sem perguntas (`kf sp-loop`). Usar com «/sp-loop [--id <nome>] [--sps a,b|--program <slug>|--count N]» ou «--tick --id <nome>»."
version: 1.0.0
---
# sp-loop

Loop de execução de SPs: o estado vive em `kf sp-loop` (pasta global `~/.local/share/kaizen-flow/estado/`, igual a partir de qualquer repo) e o dono da sessão em `kf loop-state` (chave `sp-loop-<id>`; `sp-loop` para o id `default`). Vários loops em simultâneo: um `--id` por painel/sessão; `kf sp-loop next` reserva o SP com claim exclusivo (rc 4 = ocupado), libertado em fail/stop/Done e expirado se o dono morrer. `kf sp-loop list` mostra os loops ativos. Sem `--id` = `default`. Corre como o `/loop` dinâmico da harness, sem grill nem perguntas ao utilizador.

## Arranque
`/sp-loop [--id <nome>] <alvos> [até HH:MM]` (todos os `kf sp-loop`/`kf loop-state` abaixo levam o mesmo `--id`; `<chave>` = `sp-loop-<nome>`):
0. `/new` (pi e claude code): o loop corre sempre numa sessão nova; nunca continuar numa sessão com contexto velho.
1. `kf sp-loop start --sps a,b,c | --program <slug> | --count N` (sem alvos: `kf sp-list` e `--count` com os TODO/Doing por prioridade).
2. `kf loop-state set <chave> --fim <HH:MM|Nh> --perm "<permissões>" --alvos "<repos>"`; sem fim dado, 8 h. Permissões por defeito: as do SP (`commit/push/pr/merge`, modo auto do michi).
3. Entrar no ciclo.

## Ciclo (um tick = um passo do michi)
1. `kf sp-loop status`; `kf sp-loop next` dá o SP a executar (respeita `depends_on`).
2. Executar o SP com a skill `michi` em modo auto, na sessão principal, até Done ou à fase em curso.
3. Falha (gate, CI ou merge): primeiro achar a causa raiz e tentar corrigi-la; só depois `kf sp-loop fail <slug> --reason "<razão>"` (`--block` se depende de decisão humana); nunca parar nem perguntar. Desbloqueio: `kf sp-loop unblock <slug>`.
4. Fim do tick: `kf painel vivo --slug <slug>` regista o heartbeat do painel (sem hooks o `sp-loop` deteta painel parado por heartbeat/atividade) e `kf loop-state set <chave> --acao "<última ação>"` e, se `agora < FIM`, há SPs por fechar e `kf sp-loop tick-check` diz `active`, `ScheduleWakeup(60, "/sp-loop --tick --id <nome>", reason=<ação>)` (no pi: `kf sp-loop tick-arm --id <nome> --harness pi`, que por defeito envia o tick ao painel via `herdr pane run` quando `HERDR_PANE_ID` existe; `KF_PI_TICK_CMD` substitui o comando). Nunca terminar o turno sem armar o wakeup enquanto `agora < FIM`.
5. Contexto a 150K (`kf context-guard`; aviso a 135K): passar de sessão (§Passagem), sem armar wakeup; a sessão nova retoma e rearma.

À espera de trabalho em fundo (gate, CI, merge): `kf sp-loop wait --id <nome> --delay N` (N = duração esperada em segundos) cala o `check` até expirar, e o `ScheduleWakeup` usa o mesmo N em vez de 60.

## `--tick`
Primeiro passo: `kf sp-loop tick-check --id <nome>`; `closed; tick dropped` = terminar o turno já, sem `ScheduleWakeup`, sem ler mais nem `status`. Só `active` continua. Sem grill: `kf loop-state get <chave>` (sem estado = loop terminado, parar sem rearmar), `kf sp-loop status`, continuar na ação a seguir a `acao` com `perm` e `alvos` já gravados.

## Passagem
Numa fronteira natural (commit verde):
1. Gravar `kf loop-state set <chave> --acao "<última ação>"` e escrever o corpo (máx. 2000 caracteres: Objetivo, Próximo passo, Ler, Factos, Em aberto; caminhos absolutos e existentes).
2. `kf loop-handoff --loop <chave> --slug <chave> --file <corpo.md>`: escreve o handoff e lança `/sp-loop --retoma "<ficheiro>"` em sessão nova (sem painel: copia o prompt).
3. Parar o turno.

## `--retoma <ficheiro>`
Após a passagem ou `/new`:
1. `kf handoff --consume "<ficheiro>"` (lê e só depois apaga).
2. `kf loop-state adotar <chave>` (esta sessão passa a dona; o id vem só do ficheiro) e `kf sp-loop resume --id <nome>`.
3. Continuar na ação a seguir à última, sem grill nem perguntas, e rearmar `ScheduleWakeup(60, "/sp-loop --tick --id <nome>")`.

## Fecho, recuperação e watchdog
O binário trata disto: fecha o loop sozinho com relatório em `knowledge/infra/reports/sp-loop/<id>.md`, expira claims de donos mortos e passa a `stuck` um loop sem progresso, sempre com a razão no output. `stuck`/`stopped` reabre com `kf sp-loop resume --id <nome>`; `corrupt state` recupera-se com `kf sp-loop start` a partir da cópia indicada.

## Fim
Todos os SPs em Done, `agora ≥ FIM` ou usage esgotado: `kf sp-loop stop` (só se não estiverem todos Done), `kf loop-state clear <chave>`, `PushNotification` curta e relatório de uma linha por SP (Done, falhado, bloqueado). Cada Done leva a prova das condições que se aplicam ao destino: gate completo verde, PR merged, CI do ramo principal verde, SP fechado; condição sem prova declara-se em falta. Interrupção do {{userName}}: parar a ação em curso e não rearmar. Sem perguntas ao utilizador.
