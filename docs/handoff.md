# Handoff

Two `kf` commands move work to a fresh context without losing the thread: `kf sp-handoff` for a story, `kf handoff` for a free conversation with no story. `kaizen init` installs `/sp-handoff` and `/handoff` for each harness.

## Story (`kf sp-handoff`)

```sh
kf sp-handoff --resolve [SLUG]              # find the story in Doing
kf sp-handoff --write PATH --file BODY      # log progress in the story
kf sp-handoff --launch PATH [--nivel L] [--auto] [--dry-run]
kf sp-handoff --spawn SLUG... [--max N] [--backend B] [--harness H] [--pane P] [--json] [--dry-run] [--fase F] [--sem-reflect] [--sem-registo]
```

- `--resolve` returns the absolute path of the story in Doing (a program slug resolves to its Doing child). Several stories in Doing: rc 1 with the slugs listed, so the agent can ask and retry with the chosen one.
- `--write PATH --file BODY` appends or replaces `## Progresso (sessão <date>)` and bumps `updated`. It refuses (rc 1) unless `## Reflect` has a `Reflect <fase>: ...` line for `--fase F`; `--sem-reflect` is the explicit exception and is logged in `## Progresso`. When the story has `parent:`, it also updates that child's `state` in the parent story and prints the next eligible child; when it prints `programa completo: <mother>`, ask the user before running the printed `kf sp-move --project <P> <mother> done`.
- `--launch` reuses the pane and keeps the model (michi warns when the model is not `michi-exec`) and sends `/michi <path>`. `--nivel L` sends `/model` for that michi level first (claude harness only, needs `.claude/modelos.json`). `--auto` is the context-guard mode: no questions, it accepts a story in TODO (it does not move it; the new `/michi` runs `sp-move doing`) or Doing, and refuses Done.
- `--spawn` opens one pane and one worktree per story (at most `--max` at once), starting `claude --model <id> --effort <level>` for the `michi-exec` role when `kf modelos` and its config are present (`--dry-run` prints the command; without them it warns on stderr and starts plain `claude`). The pane is named by the story slug.
- In a pi pane (detected by `PI_CODING_AGENT`, or `--harness pi`) it writes `/new` and a prompt telling the session to read `.claude/skills/michi/SKILL.md` and run michi on the story (pi has no `/michi`). `--nivel` and `--spawn` do not apply there; the context warning comes from `pi/extensions/kf-context.ts`.

## Free conversation (`kf handoff`)

```sh
kf handoff --write --slug SLUG --file BODY   # prints the handoff path
kf handoff --launch PATH [--auto] [--dry-run] [--pane P] [--backend B] [--agent claude|pi]
kf handoff --consume PATH                     # claim, print, verify, then delete
kf handoff --claim PATH                       # atomic rename to PATH.claimed
kf handoff --verify PATH                      # run the ## Verify assertions
kf handoff --precompact [--slug SLUG]         # write a v2 handoff from the story in Doing
```

- `--write` prints the path `<spRoot>/handoffs/<date>-<HHMM>-<slug>.md` (default slug `conversa`). The file is ephemeral: never commit it. Every `--write` also deletes `handoffs/*.md` older than 7 days, keeping the one just written.
- `--launch` reuses the terminal the agent already runs in and opens no new window: it types the clear command and then the continuation prompt. `--consume` prints the handoff and only then deletes it; the new session renames its tab with `kf tab-title <slug>`. Never delete the file by hand before that.
- `--agent` defaults to the pane: `pi` when `PI_CODING_AGENT` is set, otherwise `claude`. Both claude and pi send `/new` (pi has no `/clear`); the continuation prompt with `--consume` is the same. `--launch --agent pi` needs the pi profile in `.claude/modelos.json` (`KF_PI_PROVIDER`/`KF_PI_MODEL` override it) and fails with `perfil do pi em falta` rather than falling back to pi's default model.
- `--dry-run` prints the pane commands and runs nothing. `--auto` is only valid with `--launch` and checks the path first.
- `--send`, `--socket` and `--dir` are internal: `--launch` re-enters `kf handoff --send` detached to do the typing.

## Verifiable transaction

A handoff is a transaction: it completes or alerts. `--claim` renames the file to `<file>.claimed` atomically (the winner of a concurrent rename owns it; the loser gets rc 1) and records the claim timestamp. `--verify` runs every `- ` assertion in the `## Verify` block and stops at the first failure with rc 1, keeping `.claimed` for forensics. `--consume` is claim → print → verify → delete: the file is only deleted when every assertion passes, and it accepts an already-claimed file without claiming twice. `--launch` spawns a detached waiter: if nobody claims within 60 s it alerts (stderr, `$TMPDIR/handoff-wait.log`, desktop notification) with rc 1. `--precompact` writes a v2 handoff from the current story: it resolves `--slug` (or the most recently updated story in `sp/Doing` or the central `sps/*/Doing`, resolving stubs), builds the body from the story's `## Progresso` and `## Último passo` sections, and adds a `- file: <story>` assertion. It is wired as the claude `PreCompact` hook and the pi `session_before_compact` hook, so a session at the ~70 % context threshold leaves a verifiable handoff behind.

## Body: only the delta

`kf handoff --write` emits a versioned handoff (`format: 2` in the frontmatter). A v2 body must carry the required fields `**SP**: <slug>`, `**Fase**: <phase>`, `**Próximo comando**: <exact command>` and `**Jobs em fundo**: <nenhum | pid=<pid> log=<path>>`, plus a `## Verify` block of machine-checkable assertions (`- file: <path>` or `- job: pid=<pid> [cmd=<substring>] log=<path>`, where a job must be alive via `/proc/<pid>` and its log non-empty); a body missing any of them is rejected with rc 1. At most 60 lines, and no copied story sections (Role, Context, Objective, Success criteria, Constraints, Seams, Steps, Done-when): point at the story instead of copying it. Longer bodies and copied sections are rejected with rc 1.

Handoffs written by other producers (`kf handoff` via pendentes, `kf loop-handoff`) stay v1: no verify block, `--verify` warns and runs zero assertions (rc 0), and `--consume` deletes after printing.

## Backends

The backend is detected from the environment and `--backend` overrides it: `herdr` (`HERDR_PANE_ID`), `wezterm` (`WEZTERM_PANE`), `tmux` (`TMUX_PANE`), otherwise `clipboard`, which copies the prompt to paste by hand. A missing pane variable is an error naming the variable. Each Enter is resent a bounded number of times before the launch is marked as failed. With no live WezTerm GUI the launch fails and asks for a manual `kf handoff --consume <path>` in a new session. The detached send logs to `$TMPDIR/handoff-send.log` and takes a per-pane lock so two handoffs never type into the same pane.

## Resume hook

The SessionStart hook (`kf handoff-resume`, module `kf-vault::cmd::handoff_resume`) reads the hook JSON on stdin and injects a note pointing the new session at the pending handoff. It ignores `*-pendentes.md` (written at the end of a session) and handoffs older than 12 hours, never deletes anything, and always exits 0 so it cannot break the start of a session.

## Codex

Codex has no pane integration: the install tells the agent to run `kf sp-handoff --launch <sp.md> --harness codex`, which uses tmux or WezTerm when present and otherwise copies the resume prompt. Wire `kf context-guard` as a hook in the Codex `config.toml` (syntax to verify on your version); `kaizen doctor --harness codex` reports `ligado` or `degradado`. Test it by hand with `--transcript <rollout.jsonl>`.

## Related commands

`kf loop-handoff --loop <skill> --slug <slug> --file BODY` hands an automatic loop over to a fresh context; `kf michi-handoff-auto decide|go` is what michi calls to decide and start the handoff.

## Per-phase dossier

Each michi phase leaves one entry in the `## Dossier` section of the SP, so a cold-start agent can resume from the file alone.

- `kf dossier --sp FILE --fase F --draft [--passo P] [--gate G] [--dir D]` prints a draft built from journal steps, `git diff` and gates.
- `kf dossier --sp FILE --fase F --write "<entry>"` appends the entry; it refuses incomplete or duplicate entries.
- `kf dossier --sp FILE --fase F --check` exits 1 when the entry is missing or incomplete.
- `kf retomar --sp FILE` prints the last phase and its next step.
- `kf fase-check --slug S --sp FILE` also requires an entry per required phase; `--sem-dossier` skips that check.

Fields: Feito, Decisões, Provas, Ficheiros, Próximo passo.

## Resume contract (`kf sp-handoff`)

- `--write` requires the lines `Fase:`, `Próximo passo:` and `Jobs em fundo:` in the body (plain, bold or bullet form); the draft comes from `kf dossier --draft`.
- Before writing it warns about a dirty worktree, unpushed commits and a branch different from the worktree's; `--estrito` turns the warnings into an error.
- `--launch` leaves `ack-<slug>.pending` in the handoffs directory; the new session runs `kf sp-handoff --ack <sp>` (michi step 0), which removes it and appends the latency to `ack-stats.log`. Without an ack in 60 s the sender alerts on stderr, in `ack-alerts.log` and with `notify-send`.
- `kf sp-estado` prints `⚠ progresso desatualizado` when changed files are missing from `Ficheiros tocados`; the pi resume prompt carries `Fase` and `Próximo passo`.
