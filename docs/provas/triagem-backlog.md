# Triagem do backlog (2026-12-21)

Triagem manual dos SPs pendentes conduzida com o BMS («cozinha tudo o que fizer mais sentido»).
Regra aplicada: Doing ≤ 3; ideias importadas cortadas ou adiadas com razão; cortes nunca apagados, movidos para `_backups/cortados-2026-12-21/` com `status: Cancelled`.

## Totais

| | N |
|---|---|
| TODO antes | 365 |
| Cortados | 12 |
| Adiados (stale, >30 dias sem atividade) | 83 |
| Mantidos | 270 |
| Doing antes → depois | 7 → 3 |

## Por grupo (manter | cortar | adiar)

| Grupo | Manter | Cortar | Adiar | Razão |
|---|---|---|---|---|
| kaizen-flow | 114 | 0 | 0 | projeto ativo |
| improvement-backlog | 28 | 0 | 39 | 39 stale (>30 d) |
| infra | 10 | 0 | 20 | 20 stale |
| shrike-fleet | 28 | 0 | 0 | projeto ativo |
| skills | 24 | 0 | 0 | projeto ativo |
| act-of-god | 10 | 0 | 7 | 7 stale |
| foodlister | 15 | 0 | 1 | 1 stale |
| pap-gym | 11 | 0 | 0 | projeto ativo |
| atlas | 2 | 0 | 7 | 7 stale |
| foco | 8 | 0 | 0 | projeto ativo |
| kaizenflow (legacy) | 6 | 0 | 0 | recentes (12-20/21); manter, renomear projeto depois |
| heimdall-core | 2 | 0 | 3 | 3 stale |
| blender | 0 | 0 | 4 | 4 stale |
| michi | 4 | 0 | 0 | projeto ativo |
| heimdall | 3 | 0 | 0 | projeto ativo |
| side-hustle | 3 | 0 | 0 | projeto ativo |
| rota86 | 0 | 0 | 2 | 2 stale |
| _default | 1 | 0 | 0 | manter |
| pi-agent | 1 | 0 | 0 | manter |
| **importada:ponytail** | 0 | **5** | 0 | ideia importada, P4, cortar |
| **importada:arquitetura** | 0 | **4** | 0 | ideia importada, P3/P4, cortar |
| **importada:skills-anthropic** | 0 | **2** | 0 | ideia importada, cortar |
| **importada:matt-pocock** | 0 | **1** | 0 | ideia importada, P4, cortar |
| TOTAL | 270 | 12 | 83 | |

## Cortados (12)

Movidos para `~/.local/share/kaizen-flow/sps/_backups/cortados-2026-12-21/` com `status: Cancelled`:

- ponytail (5): `kaizenflow-ponytail-auditar-teste-lean`, `kaizenflow-ponytail-bench-reuso`, `kaizenflow-ponytail-escada-reuso`, `kaizenflow-ponytail-kf-map`, `kaizenflow-ponytail-reuso`
- arquitetura (4): `kaizenflow-arquitetura-estado-da-arte`, `kaizenflow-arquitetura-profunda`, `kaizenflow-skills-arquitetura`, `kaizenflow-teste-arquitetura-crates`
- skills-anthropic (2): `kaizenflow-skills-anthropic`, `kaizen-flow-harness-anthropic-padroes`
- matt-pocock (1): `kaizenflow-workflow-matt-pocock`

## Adiados (83)

Stale (>30 dias sem atividade, criados antes de 2026-11-21), mantidos em TODO sem execução até reavaliação. Concentração: improvement-backlog (39), infra (20), act-of-god (7), atlas (7), blender (4), heimdall-core (3), rota86 (2), foodlister (1).

## Doing ≤ 3

- Mantidos (3): `kaizen-flow-kaizenflow-poda-v1`, `kaizen-flow-kaizenflow-neutro-harness`, `kaizen-flow-gates-so-quando-mudou`
- Fechado: `foodlister-redesign-mockups-e-icones` (3/3, Doing → Done)
- Adiados para TODO: `doom-wasm-browser-clone` (P3), `infra-kf-test-basetemp-cleanup` (P3), `side-hustle-kf-side-hustle` (P2)

## Nota

`kf sp-move` só aceita `todo|doing|done`; não existe comando `cancel`. Os cortes foram feitos movendo o ficheiro para `_backups/cortados-2026-12-21/` e alterando `status: TODO` → `status: Cancelled` no frontmatter (ficheiros preservados, nunca apagados).