# michi — ciclo, fases e regras (detalhe)

**Fluxo:** entender → plano → fazer → verificar → ship. Obrigatórias: `fazer`, `verificar`, `ship`; `entender` e `plano` usam-se quando fazem falta, sem `skip`. O SP lista os cortes em `## Cortes` (item ou `- nenhum: <razão>`). **Regras duras:** gates, prova de done e autorizações (§Regras) em todos os escalões.

**Help:** `/michi help|-h|?` só mostra a Usage. Uso: `/michi [--auto] [<idea>|<SP>]`, `skip <fase>`, `go to DA`.

## Fases

| Fase | Skill / comando | Obrigatória em | Gate de saída |
|---|---|---|---|
| entender | `/dr` e `/grill-me` | opcional | decisões alinhadas; um SP de 8 secções já as traz |
| plano | `/dp` | opcional | plano com `## Cortes`; sign-off do BMS (em auto, sem pergunta) |
| fazer | `/da` | todas | testes do passo verdes |
| verificar | `kf sp-gates` → `/verify` → `/dogfood` → `/auditar` (review independente, `kf sp-revisor` em background) | todas; review salvo `"review": false` no repo | gates rc 0; review APROVADO, ESCALAR após 3 iterações |
| ship | docs (`michi-docs.md`) → `/kf-ship` → `/report` → `/reflect` → `/commit` | todas | docs ou `Docs: skip — <motivo>`; CI verde; `kf sp-fechar` |

- **Review por repo:** `"review": false` no `kaizen.config.json` dispensa o revisor independente; um veredicto não APROVADO continua a bloquear. `kf sp-escalao` só propõe partir SPs grandes.
- **Journal:** `kf sp-journal passo <fase>/<passo>` abre o passo e fecha o anterior; `fim` fecha. A review regista-se como `verificar/review`. Saltar: `kf sp-journal skip --slug S --fase F --motivo M`. Os 12 nomes antigos (`dr`, `da`, `gates`…) continuam válidos. `gate --full`, `auditar`, `ci-watch` e `pr-fechar` registam a própria fase no SP em Doing; `entender`, `plano`, `fazer`, `docs`, `report` e `reflect` com `kf sp-journal done --fase F --evidencia E` (`review`: E = veredicto JSON APROVADO).
- **Fecho:** `kf sp-fechar <slug> [--next]` exige só as fases obrigatórias (`kf fase-check --slug S` mostra as que faltam). `--sem-fases "motivo"` é só do BMS e conta em `kf sp-metricas --excecoes`.
- **Opcionais, nunca bloqueiam:** checkpoint e reflect por fase. Há um só reflect, no ship.
- `dr`, `dp` e `da` carregam-se com a ferramenta `Skill`. Com `spike: incerto`: `michi-spike.md`.

## Arranque

0. Após handoff/`/new`: `kf sp-handoff --ack <caminho-do-SP>`; com loop a correr, `kf sp-loop resume`.
1. `kf sp-estado <slug>` + `kf sp-preflight <slug> --sem-orfao`; ler `perfil`, `max_tentativas`, `parar_se`. SP vazio = começar em entender.
2. SP em TODO: em auto, `kf sp-aprovar <slug> --verificar` (rc 1 = mostrar `kf sp-resumo` e pedir o «sim»); depois `kf sp-move <slug> --start` ANTES da worktree (`kf sb-worktree ensure <slug>` no vault, `git worktree add` noutro repo).
3. `kf tab-title <slug>`; seguir nesta sessão, sem `Agent`.
4. Modo: `--auto` ou `modo: auto` = sem perguntas; `modo: manual` = sem auto; sem nenhum = auto. SP-mãe: programa completo em sequência (`michi-orquestracao.md` §Arranque), sem perguntar.
5. Retoma: `kf sp-journal estado` e correr `retomar.comando`.

Sessão suja, handoff, painéis, lock: `michi-orquestracao.md`.

## Regras transversais

- **Prova** observável do que foi entregue, em `proofs/` (`michi-prova.md`); **dogfood** (skill `dogfood`): usar o artefacto; difícil de usar = melhorar antes de entregar.
- **Pushback do BMS** («está errado»): recomeçar na fase a montante, por defeito entender.
- **Commit/push/merge**: `michi-modo-auto.md` §Proibições e §Autorizações; worktree para dev em `michi-worktree-merge.md`.
- **Log longo** de CI ou gate: `kf log-resumo --file <log>`, nunca colar inteiro.
- **Vários SPs**: `kf sp-loop start --sps a,b|--program <slug>|--count N`. Nunca omitir `PRÓXIMO FILHO`/`ÚLTIMO FILHO`: manual = perguntar, auto = seguir.
- **Passagem de sessão num SP**: só `sp-handoff`; com `sp-loop` ativo, `kf loop-handoff --loop sp-loop`.

## Ver também

`michi-gates.md`, `michi-style.md`, `michi-pitfalls.md` (índice `michi-pitfalls-index.md`): só a relevante · `michi-skip-grill-play.md`
