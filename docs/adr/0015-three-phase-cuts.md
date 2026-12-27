# 0015: three required phases, cuts in the SP, review per repo

Status: accepted (2026-12-25, BMS); the review decision was superseded on 2026-12-27: the independent reviewer (`kf sp-revisor`) and the `review` key were removed

## Context
Agents skipped `entender` (58%) and `plano` (28%) by hand. Few SPs declared a tier, so almost all got the strictest one.

## Decision
- Every SP requires `fazer`, `verificar` and `ship`. Tiers no longer exist in the phase rules.
- The cuts live in the SP (`## Cortes`); a dp plan is optional.
- The independent review is a per-repo key, `"review": false`, on by default.

## Consequences
Old SPs without `## Cortes` only get a warning. A verdict that is not APROVADO still blocks a PR.
