# michi — orquestração (detalhe movido do SKILL.md em 2.6)

Regras que saíram do `SKILL.md` sem alteração de contrato. Prova, reflect por fase e modo auto: `michi-prova.md`, skill `reflect`, `michi-modo-auto.md` (uma só fonte cada).

## Kaizen hooks

`kaizen-hooks.json` (ref. `kaizen-hooks.md` do vault, se existir): em cada início/fim de fase, gate falhado, commit e fecho correr `kf hooks fire michi.<phase.start|phase.end|gate.failed|commit|closed> --slug <SP> --project <p>`. rc≠0 de hook bloqueante = parar e reportar. Sem config é no-op.

O estado do painel não depende dos hooks: `kf painel estado <estado> [--motivo T]` escreve o mesmo ficheiro de estado nos pontos de pergunta, fim de fase e fim de turno; `kf painel vivo` regista heartbeat. Os hooks são acelerador opcional.

## Arranque

- **Loop:** após handoff/`/new`, se `kf sp-loop status` mostra um loop a correr, `kf sp-loop resume` primeiro (volta a ser dona do guard) e seguir o SP que indicar, sem perguntas.
- **Estado:** `kf sp-estado <SP>` (≤30 linhas) em vez de ler SP, lista e git à parte. Aceita o slug (não o caminho). «SP não encontrado»: ramo atrás de `master` → `git merge master` e repetir. SP vazio = Grill: correr o Arranque todo e a «sessão suja» antes da fase 1.
- **Pré-voo:** `kf sp-preflight <slug> --sem-orfao` (`kaizen preflight`; <2 s, só lê). rc 0 = seguir. Problemas no formato EC (o quê · porquê · estado guardado · próximo): nível `aviso` (árvore suja EC-040, atrás do principal EC-020, worktree por limpar EC-043) segue e menciona no report; nível `erro` (EC-024/061/062/064/065): manual = mostrar a mensagem e `AskUserQuestion` (corrigir com o comando sugerido, ou parar); auto ou fila = parar como `bloqueado` com o EC no `--msg`. `--fix` só pelo BMS no terminal (pede confirmação a cada comando; nunca apaga).
- **Perfil:** ler `perfil`/`max_tentativas`/`parar_se` no arranque e na paragem (`michi-perfis.md`).
- **Worktree:** com `kf sb-worktree` (só no vault; noutro projeto, `git worktree add` num ramo próprio): `kf sb-worktree ensure <slug>` e editar pelo caminho absoluto da worktree (o guard bloqueia o checkout principal); `sp-move`/`sp-fechar` saltam sozinhos para ela; commits por fase lá; `merge` (recusa SP fora de Done, `--force` explícito) + `clean` só no fecho. SP em TODO: `kf sp-move <slug> --start` no checkout principal move o SP e as mães para Doing em `master`, comita (só o SP) e faz push ANTES de criar a worktree (senão ficam ocultos); falha de commit/push = parar, sem worktree.
- **Aprovação:** SP novo em auto: `kf sp-aprovar <slug> --verificar`; rc 1 = por aprovar: recusar e dar a instrução (`kf sp-resumo`, «sim» do user, `kf sp-aprovar`).
- **Modo:** `--auto` ou `modo: auto` no frontmatter = sem `AskUserQuestion` (`modo: manual` = sem auto, sem pergunta); sem nenhum, perguntar «com/sem auto».
- **Execução (SP-mãe com filhos):** se o `sp-estado` diz `execução: por escolher`, mesmo em `modo: manual`, `AskUserQuestion` «sequencial ou paralelo?» (sem defeito) e gravar antes de lançar: `kf sp-execucao <slug> sequencial|paralelo`; com `execucao:` preenchido, não perguntar. Depois `kf sp-handoff --spawn <slug>...` (um painel por SP, máx. `--max`).
- **Tab:** `kf tab-title <slug>` (best-effort, rc 0; imprime `/rename <slug>`). Vale para a sessão nova do `/sp-handoff`.
- **Programa (SP-mãe com filhos):** SP-mãe com filhos, ou filho com `parent:`: em manual `AskUserQuestion` «Iniciar os painéis do programa?»; Sim → `kf sp-handoff --spawn <slug>...`. Em auto não pergunta.
- **Lock do SP:** depois do `--start`, `kf sp-resume <slug> --lock --painel <painel>`; rc 1 = EC-029 (outro painel é dono): recusar e mostrar a mensagem. No fecho, na paragem final ou no handoff: `kf sp-resume <slug> --unlock --painel <painel>`. Painel morto: `kaizen resume <slug>` ou `--unlock`.
- **Checkpoint/rollback:** `kf michi-checkpoint save|restore` antes da DA e na paragem por gate (`michi-modo-auto.md` §Paragem).
- **Journal:** `kf sp-journal passo <fase>/<passo>` por passo e `fim` no fim da fase; `estado` devolve JSON fixo com `retomar.comando` (slug inferido; rc 4 = `reconstruir`).
- **Sessão suja:** se o contexto já tem conversa anterior (não veio de `/new` nem de handoff), um só AskUserQuestion: «Limpar e iniciar o SP em sessão nova?» + modo; com «sim», `kf sp-handoff --launch <caminho>` (`--auto` se escolhido) e terminar o turno. Conta como suja qualquer sessão onde já correu trabalho (SP criado ou `/michi` anterior). SP com secções vazias (sem objetivo/passos) não é «nada a fazer»: entra no Grill (fase 1), nunca parar nem saltar o Arranque (passos 2-5, incluindo esta verificação).
- O BMS pode parar após qualquer passo (`/stop`) e retomar (`/resume` ou novo `/michi` no mesmo contexto).

## Fase 1 — DR

Chamar a ferramenta `Skill` (`skill=dr`), não só escrever `/dr`: `/dr <projeto> <área tocada>`: caminhos de código reais, restrições, prior art, pontos de integração; fontes primárias (ficheiros do repo, docs oficiais). Fim: síntese de 1 ecrã — onde a mudança cai, o que tem de respeitar, o que é arriscado.

## Fase 2 — Grill

`/grill-me <projeto + ideia>` até alinhar o quê, porquê e forma. DR corre antes do grill. **Super Prompt de 8 secções como input: saltar fases 1-2 e começar no DP (ou DA se pedido), sem repetir factos das secções 2/3/4/5.** Detalhe: `michi-fases-detalhe.md` §Fase 2.

## Fase 3 — DP

Chamar `Skill` (`skill=dp`): `/dp <objetivo + achados do DR>`: assunções, 3-7 fases (o quê / âmbito / done-when), riscos, fora de âmbito; cada fase é um ciclo TDD (Seams confirmados → Red → Green → tautology check; refactor fica na review). **Antes do sign-off: tabela de auditoria por fase `phase | existe hoje | muda depois | redundant?` (redundant=yes sai do plano) e pattern-fit check (`michi-patterns.md`).** Detalhe: `michi-fases-detalhe.md` §Fase 3.

## Fase 4 — DA

Chamar `Skill` (`skill=da`): `/da <plano assinado>`: fase a fase pelo plano TDD, bloqueios cedo, `todo` para acompanhar. Sem «done» sem evidência (RC, output de teste, lint). Por fase de entrega: prova (`michi-prova.md`) e `/reflect fase <SP>` antes do handoff.

## Fase 5 — Gates

Build/tests/lint/typecheck/e2e aplicáveis; cada comando e RC vão para o report; falha = corrigir a causa e repetir todos, sem `|| true`. Ordem: gates → `/auditar` → ciclo `/auditar` (`michi-gates.md`). SP com `gates:`: `kf sp-gates <SP>` (rc≠0 = não fecha). **Fecho num só passo:** `kf sp-fechar <slug> [--next]` = gates + context-budget + `done` + `COMMIT_*.md` (pára sem mover se falhar). Antes de `kf sp-move ... done` e do `COMMIT_*.md`: prova de done como cliente final, em `## Prova de done` (se falhar, o SP não passa a Done); E2E de fecho de árvore só quando este SP fecha mãe+filhos+netos (`kf sp-list --tree-closed <slug>`). Detalhe: `michi-gates.md` §Fase 5.

## Fase 8 — Docs

Depois da Review e antes do PR: README, MOC e CHANGELOG atualizados, ou `Docs: skip — <motivo>`; prova em `## Docs` (ou linha `Docs:` na prova de done). `kf sp-fechar` bloqueia sem ela e `--sem-prova` não a dispensa. Detalhe: `michi-docs.md`.

## Painéis

Não há sub-agentes (`Agent`; sítio único da regra no michi, os outros ficheiros só apontam): o michi e todas as fases correm na sessão principal. Outra sessão é sempre um painel WezTerm com `claude` próprio: `kf sp-handoff --spawn` (um painel por SP), `kf sp-autor` (preencher um SP) ou `--painel`. Cada painel commita na sua worktree e reporta o estado em ficheiro, nunca por mensagem:

- `kf sp-estado <slug> done|pergunta|bloqueado|falhou --msg "<texto>"` (o `sp-autor` usa a chave `sp-autor-<slug>` na fila `sp-autor`); antes de parar a meio, gravar `## Progresso` no SP.
- O principal (ou o BMS) lê com `kf sp-estado --listar`: `pergunta` → `AskUserQuestion` e a resposta vai ao painel pelo BMS; `done` → propor `kf sb-worktree merge <slug>` (automático com `commit: auto`); `bloqueado`/`falhou` → resumo ao BMS.

Num painel lançado com `--spawn`: sem merge nem `clean` (faz quem lança o programa, ou o BMS no terminal); o SP seguinte abre com novo `kf sp-handoff --spawn` e o fecho em auto segue `michi-modo-auto.md` §Fecho.

## Contexto (context-guard)

Se aparecer `[context-guard] Contexto … >= limite`: acabar o passo em curso (nunca a meio de uma edição ou teste) e correr em modo automático (`--launch --auto`, sem perguntar) o handoff que o aviso nomear: `/sp-handoff` se a sessão correu `/michi <SP>`, `/handoff` se é conversa livre.

**Passagem de sessão num SP em Doing = só `sp-handoff`** (nunca `/handoff` nem `/new` à mão). Antes dela, `/reflect fase <SP>` escreve `Reflect <fase>: ...` em `## Reflect` do SP; sem essa linha `kf sp-handoff --write|--launch` recusa («falta Reflect da fase <fase>»). A fase vem de `--fase` ou da última linha `Fase: <nome>` de `## Progresso` (sem fase conhecida não há gate; pôr sempre `Fase:` no progresso). `--sem-reflect` é só do BMS e regista a exceção em `## Progresso`. `/handoff` fica para conversa livre, sem SP em Doing.

| Gatilho | Modo | Regras |
|---|---|---|
| Fim de fase com verificação verde, SP em Doing | `/sp-handoff` manual: regista `## Progresso`, pergunta sim/não | um por fase, não por passo; nunca a meio de edição/teste; não repetir se o guard já o fez nessa fase |
| `[context-guard]` ≥ limite | `--launch --auto`, sem perguntar | acabar o passo em curso primeiro |
| `[context-guard]` dentro de um painel de SP | `/sp-handoff --launch <SP> --auto` no próprio painel (reflect, `## Progresso`, `/new`, retoma): estado `a-correr`, painel, vaga e lock mantidos | nunca `bloqueado` por contexto nem painel novo; se o handoff falhar, `kaizen resume <slug>` retoma-o |
| Modo auto (`--auto`) | `--launch --auto` por fase | sem `AskUserQuestion` |
| Sem SP em Doing | nada (`/handoff` só em conversa livre) | |
| `/michi` com contexto ≥ 40K (`CLAUDE_MICHI_START_LIMIT`) | `[context-guard]` no arranque: `/sp-handoff --launch --auto`, sem perguntar | uma vez por sessão; não começar o ciclo na sessão cheia |

## Review restart (pushback)

Quando o BMS diz que algo está errado/partido/em falta («está errado», «está partido», «tem erros», «isso não está certo», «isso está mal», «wrong», «broken», «has bugs»), o ciclo recomeça na fase anterior mais relevante, não só na DA. Perguntar que fase o BMS acha que falhou e re-correr daí com o novo input. Defeito: fase 1 (Grill); «scope changed» / «estamos a resolver o problema errado» → fase 1; «implementação errada, plano certo» → fase 4 (DA). Honrar o sinal: não remendar a DA quando a causa é a montante.

## Commit

Autorizações `commit`/`push`/`pr`/`restricoes` do frontmatter mandam (`michi-modo-auto.md` §Autorizações do SP). Só depois de o BMS aprovar o report (e ter podido agir no Reflect): propor uma mensagem convencional (assunto ≤72 car., corpo com o porquê); o BMS confirma antes de qualquer `git commit`. Push + merge são passo separado confirmado (alvo por defeito: o ramo base do repo; vault = `master`). **Se o repo tem mais de um ramo longo (`master`, `main`, `dev`), perguntar qual antes do push** (michi 2026-09-03).

**Worktree → dev:** `fetch`, merge de `origin/dev` NA worktree, resolver e correr os gates lá, só depois merge no pai (`michi-worktree-merge.md`).

## Ciclo de vida

DR/DP/SP movem-se TODO → Doing → Done com `kf sp-move`/`kf doc-move`; `/michi status` lista o estado. Scripts, tabela de eventos e `status`: `michi-lifecycle.md`.

## Fases sem skill e Spike

- Sem a skill de um passo (`/report`, `/reflect`, `/commit`), faz-se à mão: gates com RC, `kf sp-report`, `## Reflect`, commit com stage explícito.
- Fase **2b Spike** (opcional): só com `spike: incerto` no SP, timebox `max_requests`, go/no-go em Decisões; `references/michi-spike.md`.
