---
name: sp-loop
description: "Executa SPs em sequência até Done, sem perguntas (`kf sp-loop`). Usar com «/sp-loop [--id <nome>] [--sps a,b|--program <slug>|--count N]» ou «--tick --id <nome>»."
version: 1.0.0
---
# sp-loop

Loop de execução de SPs: o estado vive em `kf sp-loop` (`.kaizen/estado/`) e o dono da sessão em `kf loop-state` (chave `sp-loop-<id>`; `sp-loop` para o id `default`). Vários loops em simultâneo: um `--id` por painel/sessão; `kf sp-loop next` reserva o SP com claim exclusivo (rc 4 = ocupado), libertado em fail/stop/Done e expirado se o dono morrer. `kf sp-loop list` mostra os loops ativos. Sem `--id` = `default`. Corre como o `/loop` dinâmico da harness, sem grill nem perguntas ao utilizador.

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
5. Contexto a 150K (`kf context-guard`; aviso a 135K): `kf loop-handoff --loop <chave>`, sem armar wakeup; a sessão nova retoma e rearma.

À espera de trabalho em fundo (gate, CI, merge): `kf sp-loop wait --id <nome> --delay N` (N = duração esperada em segundos) cala o `check` até expirar, e o `ScheduleWakeup` usa o mesmo N em vez de 60.

Claims: cada SP em execução tem um claim com dono e heartbeat. `kf sp-loop wait` renova o heartbeat. O claim expira quando o dono deixa de estar ativo ou quando o heartbeat passa o TTL (`KF_CLAIM_TTL`, 3600 s por defeito); outro loop pode então ficar com o SP.

## `--tick`
Primeiro passo: `kf sp-loop tick-check --id <nome>`; `closed; tick dropped` = terminar o turno já, sem `ScheduleWakeup`, sem ler mais nem `status`. Só `active` continua. Sem grill: `kf loop-state get <chave>` (sem estado = loop terminado, parar sem rearmar), `kf sp-loop status`, continuar na ação a seguir a `acao` com `perm` e `alvos` já gravados.

## `--retoma <ficheiro>`
Após `/loop-handoff` ou `/new`:
1. `kf handoff --consume "<ficheiro>"` (lê e só depois apaga).
2. `kf loop-state adotar <chave>` (esta sessão passa a dona; o id vem só do ficheiro) e `kf sp-loop resume --id <nome>`.
3. Continuar na ação a seguir à última, sem grill nem perguntas, e rearmar `ScheduleWakeup(60, "/sp-loop --tick --id <nome>")`.

## Fecho automático
Quando todas as entries ficam Done ou bloqueadas, `kf sp-loop check` (ou `fail`, ou `kf sp-loop finish` explícito) fecha o loop sozinho: relatório em `knowledge/infra/reports/sp-loop/<id>.md` (entries, tentativas, bloqueados e razão, worktrees e painéis), JSON de estado removido só depois do relatório existir, worktrees do vault limpas+fundidas removidas (as sujas ou não fundidas ficam e são listadas), painéis registados com slug da entry fechados, `notify-send` best-effort. `finish` é idempotente; `status`/`next` num id fechado dizem «closed; report at <caminho>». `fail` de uma entrada por max-attempts na 1.ª tentativa devolve rc 0 (soft-stuck); bloqueio explícito ou repetido devolve rc 3.

## Recuperação e watchdog
- Estado ilegível ou truncado: `load` guarda `sp-loop.<id>.json.corrupt` e falha com «corrupt state … (copy kept at …)»; recuperar com `kf sp-loop start` de novo a partir da cópia ou dos SPs.
- Watchdog: `check` sem progresso (nº de Done igual) durante `KF_LOOP_STALL_SECONDS` (defeito 10800) passa o loop a `stuck` com razão «stalled …», uma só vez; relógio para trás não dispara. `kf sp-loop resume --id <nome>` reabre e repõe o relógio.
- `check` num loop `stuck`/`stopped` imprime fase e razão (nunca rc 0 mudo); `resume` apaga `sp-loop.<id>.json.<pid>.tmp` de processos mortos (kill -9).
- Marcador de handoff ilegível ou com `ts` no futuro: `check` avisa, apaga-o e continua o loop. `tick-arm --harness pi` sem `KF_PI_TICK_CMD` nem `HERDR_PANE_ID` escreve aviso em stderr (rc 0).

## Fim
Todos os SPs em Done, `agora ≥ FIM` ou usage esgotado: `kf sp-loop stop` (só se não estiverem todos Done), `kf loop-state clear <chave>`, `PushNotification` curta e relatório de uma linha por SP (Done, falhado, bloqueado). Cada Done leva a prova das condições que se aplicam ao destino: gate completo verde, PR merged, CI do ramo principal verde, SP fechado; condição sem prova declara-se em falta. Interrupção do {{userName}}: parar a ação em curso e não rearmar. Sem perguntas ao utilizador.
