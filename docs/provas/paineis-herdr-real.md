# Real herdr proof (2026-12-22)

Only the pane created here was closed.

```console
$ kf pane backend
herdr
rc=0
$ kf pane open --cwd <worktree> --project kaizen-flow -- bash --norc
w1B:p1
$ kf pane state w1B:p1
alive
$ kf pane send w1B:p1 'echo kf-proof-$((40+2))'
rc=0
$ kf pane screen w1B:p1
bash-5.3$ echo kf-proof-$((40+2))
kf-proof-42
bash-5.3$
$ kf pane list | grep w1B:p1
"w1B:p1":"~/Documents/code/kaizen-flow"
$ kf term-ls | head -4
PAINEL  NOME  SP                                                                         FASE  ESTADO            FILA
wB:p8   -     vaultsys-core-sp-autor-fechar-unboundlocal-2026-11-20                      -     falhou            fila-20261122-130452
wB:pD   -     kaizenflow-sync-achados-revisao-2026-11-18                                 -     done              fila-20261122-195453
wB:pE   -     kaizenflow-sbwt-testes-cli-2026-11-11                                      -     done              fila-20261122-195453
$ kf pane close w1B:p1
rc=0
$ kf pane list | grep -c w1B:p1
0
```
