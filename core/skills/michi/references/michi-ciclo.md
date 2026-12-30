# michi — ciclo, fases e regras (detalhe)

**Fluxo:** preparar → fazer → fechar. Obrigatórias: `fazer`, `fechar`; `preparar` usa-se quando faz falta, sem `skip`. O SP responde em `## Cortes` a `requisitos:` (com dono), `eliminado:` e `simplificado:` (`super-prompt-detalhe.md` §Cortes). **Regras duras:** gates, prova de done e autorizações (§Regras) em todos os escalões.

**Help:** `/michi help|-h|?` só mostra a Usage. Uso: `/michi [--auto] [<idea>|<SP>]`, `skip <fase>`, `go to DA`.

## Fases

| Fase | Skill / comando | Obrigatória em | Gate de saída |
|---|---|---|---|
| preparar | `/grill-me` e `/dp` | opcional | decisões alinhadas e plano com `## Cortes`; um SP de 8 secções já traz as decisões; sign-off do BMS (em auto, sem pergunta) |
| fazer | `/da` | todas | testes do passo verdes |
| fechar | `kf sp-gates` → `/verify` (com dogfood) → docs (`michi-docs.md`) → `/kf-ship` (inclui `/auditar`; sem PR, `/auditar` no fim) → `kf sp-report <slug> --gates` → `/reflect` → `/commit` | todas | gates rc 0; docs ou `Docs: skip — <motivo>`; CI verde; `kf sp-fechar` |

- **Veredicto:** um veredicto `kf auditar ciclo` não APROVADO bloqueia o PR. `kf sp-escalao` só propõe partir SPs grandes.
- **Journal:** `kf sp-journal passo <fase>/<passo>` abre o passo e fecha o anterior; `fim` fecha. Saltar só fase obrigatória: `kf sp-journal skip --slug S --fase F --motivo M`; a opcional (`preparar`) não se abre nem se salta. Os nomes antigos (`entender`, `plano`, `verificar`, `ship`, `dr`, `da`, `gates`…) continuam válidos. `fechar` exige as duas provas: gate e entrega. `gate --full`, `auditar`, `ci-watch` e `pr-fechar` registam a própria fase no SP em Doing; `preparar`, `fazer`, `docs`, `report` e `reflect` com `kf sp-journal done --fase F --evidencia E`.
- **Fecho:** `kf sp-fechar <slug> [--next]` exige só as fases obrigatórias (`kf fase-check --slug S` mostra as que faltam). `--sem-fases "motivo"` é só do BMS e conta em `kf sp-metricas --excecoes`.
- **Alteração de comportamento** (SPs com `date` ≥ 2026-12-28, exceto `kind: program`): `sp-fechar` e `--check` exigem as duas provas abaixo. Só docs = todos os ficheiros alterados são `.md`, `.txt` ou imagens; `skills/`, `SKILL.md`, `AGENTS.md` e `CLAUDE.md` contam como comportamento. Os ficheiros vêm do PR em `## Report`; sem PR, do `git status` e do diff do ramo; lista vazia ou ilegível conta como comportamento. `--sem-prova "motivo"` dispensa.
  - tabela de `/verify` com dogfood: `kf sp-prova <slug>-verify --arquivo <tabela.md>` (fica em `<projeto>/proofs/`, ao lado do SP central);
  - teste e2e nos `gates:` (`e2e: true` no gate, ou comando com `e2e`, `playwright` ou `cypress`), ou `sem_e2e: <motivo>` no frontmatter.
- **Opcionais, nunca bloqueiam:** checkpoint e reflect por fase. Há um só reflect, no fecho.
- `dp` e `da` carregam-se com a ferramenta `Skill`. Com `spike: incerto`: `michi-spike.md`.

## Arranque

0. Após handoff/`/new`: `kf sp-handoff --ack <caminho-do-SP>`; com loop a correr, `kf sp-loop resume`.
1. `kf sp-estado <slug>` + `kf sp-preflight <slug> --sem-orfao`; ler `perfil`, `max_tentativas`, `parar_se`. SP vazio = começar em preparar.
2. SP em TODO: em auto, `kf sp-aprovar <slug> --verificar` (rc 1 = mostrar `kf sp-resumo` e pedir o «sim»); depois `kf sp-move <slug> --start` ANTES da worktree (`kf sb-worktree ensure <slug>` no vault, `git worktree add` noutro repo).
3. `kf tab-title <slug>`; seguir nesta sessão, sem `Agent`.
4. Modo: `--auto` ou `modo: auto` = sem perguntas; `modo: manual` = sem auto; sem nenhum = auto. SP-mãe: programa completo em sequência (`michi-orquestracao.md` §Arranque), sem perguntar.
5. Retoma: `kf sp-journal estado` e correr `retomar.comando`.

Sessão suja, handoff, painéis, lock: `michi-orquestracao.md`.

## Regras transversais

- **Prova** observável do que foi entregue, em `proofs/` (`michi-prova.md`); **dogfood** (skill `verify` §Dogfood): usar o artefacto; difícil de usar = melhorar antes de entregar.
- **Pushback do BMS** («está errado»): `michi-orquestracao.md` §Review restart.
- **Commit/push/merge**: `michi-modo-auto.md` §Proibições e §Autorizações; worktree para dev em `michi-worktree-merge.md`.
- **Log longo** de CI ou gate: `kf log-resumo --file <log>`, nunca colar inteiro.
- **Vários SPs**: `kf sp-loop start --sps a,b|--program <slug>|--count N`. Nunca omitir `PRÓXIMO FILHO`/`ÚLTIMO FILHO`: manual = perguntar, auto = seguir.
- **Passagem de sessão num SP**: só `sp-handoff`; com `sp-loop` ativo, `kf loop-handoff --loop sp-loop`.

## Ver também

`michi-gates.md`, `michi-style.md`, `michi-pitfalls.md` (índice `michi-pitfalls-index.md`): só a relevante · `michi-skip-grill-play.md`
