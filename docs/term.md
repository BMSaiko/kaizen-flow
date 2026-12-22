# Terminal panes (herdr)

Panes are managed by [herdr](https://herdr.dev). `kf` keeps only what it needs on top of it: open, list, send and close a pane.

## Commands

| Command | Action |
|---|---|
| `kf term-ls` | list the SPs with pane, michi phase, state and queue |
| `kf term michi` | pick a SP and launch its michi in a new pane |
| `kf term limpar` | close orphan panes and state (dry-run unless `--apply`) |
| `kf term retomar` | reopen the pane of a Doing SP that has none |
| `kf pane open --cwd DIR [--project NAME] -- CMD...` | open a pane running CMD, print its id |
| `kf pane list` | list pane ids |
| `kf pane send ID TEXT` | send text to a pane |
| `kf pane close ID` | close a pane |

## Pane names

`kf term-ls` shows a NAME column. Queue and handoff panes get a canonical name (`sp-<slug>`, `handoff-<slug>`; `-2`, `-3` on collision) kept in `<SP_FILA_ROOT>/nomes.json` and pruned when the pane no longer exists. The pane whose cwd is the Second Brain root is always `kaizen`.

## Safety

The confirmations of `michi`, `limpar` and `retomar` apply (see [commands](commands.md)).
