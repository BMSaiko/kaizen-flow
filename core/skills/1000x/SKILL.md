---
name: 1000x
description: "Loop de melhoria do kaizen-flow com os modos speed, prune, prop e prove, decidido por gates medidos. Usar com «/1000x <modo>»."
version: 0.1.0
---
# 1000x

Esqueleto (fase 1 do plano). Estado: `kf 1000x status --json`; avançar: `kf 1000x step <speed|prune|prop|prove>`.

## Post-fix hook (prop)

After a `fix:` commit run `kf 1000x prop guard --root . --rev HEAD`: rc 1 means the fix touched no file with a `proptest!` test, so add one that fails without the fix.

## Prune gate

`kf 1000x prune plan --crate C --bin B --spec S --baseline F` prints the three standard steps (coverage without `engine_latency`, mutants, corpus diff). `kf 1000x prune gate --before-lines N --after-lines M --step NAME=CMD ...` runs them and approves a cut only if every step has rc 0, reporting the percent of lines removed; any failing step refuses it (rc 1). Target: at least 50% removed; if less, repeat with stronger equivalence tests, never with fewer cuts.
