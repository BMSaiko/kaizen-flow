---
name: 1000x
description: "Loop de melhoria do kaizen-flow com os modos speed, prune, prop e prove, decidido por gates medidos. Usar com «/1000x <modo>»."
version: 0.1.0
---
# 1000x

Esqueleto (fase 1 do plano). Estado: `kf 1000x status --json`; avançar: `kf 1000x step <speed|prune|prop|prove>`.

## Post-fix hook (prop)

After a `fix:` commit run `kf 1000x prop guard --root . --rev HEAD`: rc 1 means the fix touched no file with a `proptest!` test, so add one that fails without the fix.
