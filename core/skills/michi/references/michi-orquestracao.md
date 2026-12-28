# michi — orquestração (detalhe movido do SKILL.md em 2.6)

Regras que saíram do `SKILL.md` sem alteração de contrato. Prova e modo auto: `michi-prova.md`, `michi-modo-auto.md` (uma só fonte cada).

## Kaizen hooks

`kaizen-hooks.json` (ref. `kaizen-hooks.md` do vault, se existir): em cada início/fim de fase, gate falhado, commit e fecho correr `kf hooks fire michi.<phase.start|phase.end|gate.failed|commit|closed> --slug <SP> --project <p>`. rc≠0 de hook bloqueante = parar e reportar. Sem config é no-op.

O estado do painel não depende dos hooks: `kf painel estado <estado> [--motivo T]` escreve o mesmo ficheiro de estado nos pontos de pergunta, fim de fase e fim de turno; `kf painel vivo` regista heartbeat. Os hooks são acelerador opcional.

## Arranque

- **Loop:** após handoff/`/new`, se `kf sp-loop status` mostra um loop a correr, `kf sp-loop resume` primeiro (volta a ser dona do guard) e seguir o SP que indicar, sem perguntas.
- **Estado:** `kf sp-estado <SP>` (≤30 linhas) em vez de ler SP, lista e git à parte. Aceita o slug (não o caminho). «SP não encontrado»: ramo atrás de `master` → `git merge master` e repetir. SP vazio = entender: correr o Arranque todo e a «sessão suja» antes de entender.
- **Pré-voo:** `kf sp-preflight <slug> --sem-orfao` (<2 s, só lê). rc 0 = seguir. Problemas no formato EC (o quê · porquê · estado guardado · próximo): nível `aviso` (árvore suja EC-040, atrás do principal EC-020, worktree por limpar EC-043) segue e menciona no report; nível `erro` (EC-024/061/062/064/065): manual = mostrar a mensagem e `kf perguntar` (corrigir com o comando sugerido, ou parar); auto ou fila = parar como `bloqueado` com o EC no `--msg`. `--fix` só pelo BMS no terminal (pede confirmação a cada comando; nunca apaga).
- **Perfil:** ler `perfil`/`max_tentativas`/`parar_se` no arranque e na paragem (`michi-perfis.md`).
- **Worktree:** com `kf sb-worktree` (só no vault; noutro projeto, `git worktree add` num ramo próprio): `kf sb-worktree ensure <slug>` e editar pelo caminho absoluto da worktree (o guard bloqueia o checkout principal); `sp-move`/`sp-fechar` saltam sozinhos para ela; commits por fase lá; `merge` (recusa SP fora de Done, `--force` explícito) + `clean` só no fecho. SP em TODO: `kf sp-move <slug> --start` no checkout principal move o SP e as mães para Doing em `master`, comita (só o SP) e faz push ANTES de criar a worktree (senão ficam ocultos); falha de commit/push = parar, sem worktree.
- **Aprovação:** SP novo em auto: `kf sp-aprovar <slug> --verificar`; rc 1 = por aprovar: recusar e dar a instrução (`kf sp-resumo`, «sim» do user, `kf sp-aprovar`).
- **Modo:** `--auto` ou `modo: auto` no frontmatter = sem perguntas ao utilizador (`modo: manual` = sem auto, sem pergunta); sem nenhum = auto.
- **Execução (SP-mãe com filhos):** sem `execucao:` = sequencial, sem perguntar; `paralelo` só se o SP o definir (`kf sp-execucao <slug> paralelo`). Sequencial: `kf sp-loop start --program <slug>` e o ciclo da skill `sp-loop`; corre os filhos pela ordem de `children:` e das dependências, fecha cada um e no fim a mãe (`kf sp-move <mãe> done`, depois de confirmar os critérios dela). Paralelo: `kf sp-handoff --spawn <slug>...` (um painel por SP, máx. `--max`).
- **Tab:** `kf tab-title <slug>` (best-effort, rc 0; imprime `/rename <slug>`). Vale para a sessão nova do `/sp-handoff`.
- **Programa (SP-mãe com filhos):** em `modo: manual`, `kf perguntar` «Iniciar o programa?» antes de lançar; em auto não pergunta.
- **Lock do SP:** depois do `--start`, `kf sp-resume <slug> --lock --painel <painel>`; rc 1 = EC-029 (outro painel é dono): recusar e mostrar a mensagem. No fecho, na paragem final ou no handoff: `kf sp-resume <slug> --unlock --painel <painel>`. Painel morto: `kf sp-resume <slug>` ou `--unlock`.
- **Checkpoint/rollback:** `kf michi-checkpoint save|restore` antes da DA e na paragem por gate (`michi-modo-auto.md` §Paragem).
- **Journal:** `kf sp-journal passo <fase>/<passo>` por passo e `fim` no fim da fase; `estado` devolve JSON fixo com `retomar.comando` (slug inferido; rc 4 = `reconstruir`).
- **Sessão suja:** se o contexto já tem conversa anterior (não veio de `/new` nem de handoff), uma só pergunta ao utilizador (`kf perguntar`, `michi-perguntas.md`): «Limpar e iniciar o SP em sessão nova?» + modo; com «sim», `kf sp-handoff --launch <caminho>` (`--auto` se escolhido) e terminar o turno. Conta como suja qualquer sessão onde já correu trabalho (SP criado ou `/michi` anterior). SP com secções vazias (sem objetivo/passos) não é «nada a fazer»: entra em entender, nunca parar nem saltar o Arranque (passos 2-5, incluindo esta verificação).
- O BMS pode parar após qualquer passo (`/stop`) e retomar (`kf sp-resume` ou novo `/michi` no mesmo contexto).

## Fases

- **entender:** `/dr <projeto> <área tocada>` primeiro (caminhos reais, restrições, prior art; síntese de 1 ecrã), depois `/grill-me` até alinhar o quê, porquê e forma. Pergunta já respondida pelas docs (`kf docs-for`) salta-se e cita a doc. SP de 8 secções: as secções 2-5 são contrato, não voltar a perguntar.
- **plano:** `/dp <objetivo + achados>`: 3-7 passos TDD (seams, teste que falha, código mínimo), riscos, fora de âmbito, `## Cortes`. Antes do sign-off: tabela `passo | existe hoje | muda depois | redundant?` (redundant=yes sai) e pattern-fit (`michi-patterns.md`). Refactor vive na review.
- **fazer:** `/da`: passo a passo, bloqueios cedo; sem «done» sem evidência (RC, output).
- **verificar:** `kf sp-gates <SP>`; vermelho = corrigir a causa e repetir, sem `|| true`. Com mudança de comportamento, `/verify` (inclui o dogfood). `/auditar` antes do ship. Detalhe: `michi-gates.md`.
- **ship:** docs (`michi-docs.md`), `## Prova de done` como cliente final, PR e CI (`/kf-ship`), `kf sp-report <slug> --gates` (dificuldades reais, sem as higienizar; em `modo: manual` o commit espera a aprovação do report), `/reflect`, `kf sp-fechar`.

## Painéis

Não há sub-agentes (`Agent`; sítio único da regra no michi, os outros ficheiros só apontam): o michi e todas as fases correm na sessão principal. Outra sessão é sempre um painel herdr com `claude` próprio: `kf sp-handoff --spawn` (um painel por SP), `kf sp-autor` (preencher um SP) ou `--painel`. Cada painel commita na sua worktree e reporta o estado em ficheiro, nunca por mensagem:

- `kf sp-estado <slug> done|pergunta|bloqueado|falhou --msg "<texto>"` (o `sp-autor` usa a chave `sp-autor-<slug>` na fila `sp-autor`); antes de parar a meio, gravar `## Progresso` no SP.
- O principal (ou o BMS) lê com `kf sp-estado --listar`: `pergunta` → `kf perguntar` e a resposta vai ao painel pelo BMS; `done` → propor `kf sb-worktree merge <slug>` (automático com `commit: auto`); `bloqueado`/`falhou` → resumo ao BMS.

Num painel lançado com `--spawn`: sem merge nem `clean` (faz quem lança o programa, ou o BMS no terminal); o SP seguinte abre com novo `kf sp-handoff --spawn` e o fecho em auto segue `michi-modo-auto.md` §Fecho.

## Contexto (context-guard)

Se aparecer `[context-guard] Contexto … >= limite`: acabar o passo em curso (nunca a meio de uma edição ou teste) e correr em modo automático (`--launch --auto`, sem perguntar) o handoff que o aviso nomear: `/sp-handoff` se a sessão correu `/michi <SP>`, `/handoff` se é conversa livre.

**Passagem de sessão num SP em Doing = só `sp-handoff`** (nunca `/handoff` nem `/new` à mão). Pôr sempre `Fase:` no progresso. `/handoff` fica para conversa livre, sem SP em Doing.

| Gatilho | Modo | Regras |
|---|---|---|
| Fim de fase com verificação verde, SP em Doing | `/sp-handoff` manual: regista `## Progresso`, pergunta sim/não | um por fase, não por passo; nunca a meio de edição/teste; não repetir se o guard já o fez nessa fase |
| `[context-guard]` ≥ limite | `--launch --auto`, sem perguntar | acabar o passo em curso primeiro |
| `[context-guard]` dentro de um painel de SP | `/sp-handoff --launch <SP> --auto` no próprio painel (`## Progresso`, `/new`, retoma): estado `a-correr`, painel, vaga e lock mantidos | nunca `bloqueado` por contexto nem painel novo; se o handoff falhar, `kf sp-resume <slug>` retoma-o |
| Modo auto (`--auto`) | `--launch --auto` por fase | sem perguntas |
| Sem SP em Doing | nada (`/handoff` só em conversa livre) | |

## Review restart (pushback)

Quando o BMS diz que algo está errado/partido/em falta («está errado», «está partido», «tem erros», «isso não está certo», «isso está mal», «wrong», «broken», «has bugs»), o ciclo recomeça na fase anterior mais relevante, não só em fazer. Perguntar que fase o BMS acha que falhou e re-correr daí com o novo input. Defeito: entender; «scope changed» / «estamos a resolver o problema errado» → entender; «implementação errada, plano certo» → fazer. Honrar o sinal: não remendar em fazer quando a causa é a montante.

## Commit

Autorizações `commit`/`push`/`pr`/`restricoes` do frontmatter mandam (`michi-modo-auto.md` §Autorizações do SP). Em auto, fechar por `michi-modo-auto.md` §Fecho, sem confirmação. Em `modo: manual`, só depois de o BMS aprovar o report (e ter podido agir no Reflect): propor uma mensagem convencional (assunto ≤72 car., corpo com o porquê); o BMS confirma antes de qualquer `git commit`. Push + merge são, em manual, passo separado confirmado (alvo por defeito: o ramo base do repo; vault = `master`). **Se o repo tem mais de um ramo longo (`master`, `main`, `dev`), perguntar qual antes do push** (michi 2026-09-03).

**Worktree → dev:** `fetch`, merge de `origin/dev` NA worktree, resolver e correr os gates lá, só depois merge no pai (`michi-worktree-merge.md`).

## Ciclo de vida

DR/DP/SP movem-se TODO → Doing → Done com `kf sp-move`/`kf doc-move`; `/michi status` lista o estado. Scripts, tabela de eventos e `status`: `michi-lifecycle.md`.

## Fases sem skill e Spike

- Sem a skill de um passo (`/reflect`, `/commit`), faz-se à mão: gates com RC, `## Reflect`, commit com stage explícito.
- **Spike** (opcional): só com `spike: incerto` no SP, timebox `max_requests`, go/no-go em Decisões; `references/michi-spike.md`.
