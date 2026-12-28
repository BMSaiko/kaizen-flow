# 0016: michi has three phases

Status: accepted (2026-12-28, BMS); supersedes the phase names in 0015

## Context
Five phases, two of them optional. Closing was split in two required phases that always run together.

## Decision
- Phases are `preparar` (optional), `fazer` and `fechar`.
- `entender`, `plano`, `verificar`, `ship` and the step names are read as aliases.
- `fechar` needs two proofs: the gate and the delivery (PR or commit).

## Consequences
Existing journals stay valid. A journal step no longer has to close the gate phase before a delivery step opens; `kf next` still asks for the gate first.
