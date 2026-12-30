# 0015: three required phases, cuts in the SP, review per repo

Status: accepted (2026-12-25, BMS); the review decision was superseded on 2026-12-27: the independent reviewer and the `review` key were removed

## Context
Agents skipped `entender` (58%) and `plano` (28%) by hand. Few SPs declared a tier, so almost all got the strictest one.

## Decision
- Every SP requires `fazer`, `verificar` and `ship`. Tiers no longer exist in the phase rules.
- The cuts live in the SP (`## Cortes`); a dp plan is optional.
- The independent review was removed; only the `kf auditar ciclo` verdict remains.

## Consequences
Old SPs without `## Cortes` only get a warning. A verdict that is not APROVADO still blocks a PR.

## Note (2026-12-30)

SPs dated 2026-12-31 or later must answer the first three of the five steps inside `## Cortes` (`requisitos:` with an owner, `eliminado:`, `simplificado:`) before speeding up or automating. A dp plan no longer answers for them. The gate checks that an answer and an owner are written, not that they are good.
