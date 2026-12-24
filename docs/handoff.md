# Handoff

Two `kf` commands move work to a fresh context without losing the thread: `kf sp-handoff` for a story, `kf handoff` for a free conversation with no story.

## Story (`kf sp-handoff`)

```sh
kf sp-handoff --resolve [SLUG]              # find the story in Doing
kf sp-handoff --write PATH --file BODY      # log progress in the story
kf sp-handoff --launch PATH [--nivel L] [--auto] [--dry-run]
kf sp-handoff --spawn SLUG... [--max N] [--backend B] [--harness H] [--pane P] [--json] [--dry-run] [--fase F] [--sem-registo]
```

- `--resolve` returns the absolute path of the story in Doing (a program slug resolves to its Doing child). Several stories in Doing: rc 1 with the slugs listed, so the agent can ask and retry with the chosen one.
- `--write PATH --file BODY` appends or replaces `## Progresso (sessão <date>)` and bumps `updated`. When the story has `parent:`, it also updates that child's `state` in the parent story and prints the next eligible child; when it prints `programa completo: <mother>`, ask the user before running the printed `kf sp-move --project <P> <mother> done`.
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

A handoff is a transaction: it completes or alerts. `--claim` renames the file to `<file>.claimed` atomically (the winner of a concurrent rename owns it; the loser gets rc 1) and records the claim timestamp. `--verify` runs every `- ` assertion in the `## Verify` block and stops at the first failure with rc 1, keeping `.claimed` for forensics. `--consume` is claim → print → verify → delete: the file is only deleted when every assertion passes, and it accepts an already-claimed file without claiming twice. `--launch` spawns a detached waiter: if nobody claims within 60 s it alerts (stderr, `$TMPDIR/handoff-wait.log`, desktop notification) with rc 1. `--precompact` writes a v2 handoff from the current story: it resolves `--slug` (or the most recently updated story in `sp/Doing` or the central `sps/*/Doing`, resolving stubs), builds the body from the story's progress, the last closed journal step and the files changed in the story worktree, and adds a `- file: <story>` assertion. With none of those it writes nothing (rc 0). It is wired as the claude `PreCompact` hook and the pi `session_before_compact` hook, so a session at the ~70 % context threshold leaves a verifiable handoff behind.

## Body: only what the next session needs

Every handoff (`kf handoff`, `kf sp-handoff`, `kf loop-handoff`, `--precompact`, `kf pendentes --stop`) goes through one policy, `kf_orq::handoff_policy`. One `Label: value` per line, at most 15 non-empty lines and 2000 characters (the `## Verify` block does not count):

| Field | Content | Required |
|---|---|---|
| `Objetivo` | the wanted result, one line | free conversation and loops (a story uses `SP`/`Fase`) |
| `Próximo passo` | exact command or `file:line` | always |
| `Ler` | at most 5 `file:lines`, absolute paths when outside the current repo; refused when the file or the lines do not exist | no |
| `Factos` | what was found and saves reading again | when the session made no progress |
| `Em aberto` | gates to run, open questions | no |
| `Fase`, `Jobs em fundo` | phase; `nenhum` or pid and log | story and v2 bodies |

Refused with rc 1: finished work (`Feito`, `Estado`, `Último passo`, `Ficheiros tocados`, `Gates por correr`, `Decisões`), copied story sections, and `Próximo passo: nenhum` (nothing to resume means no handoff). The resume prompt tells the new session to run the next step at once and read only `Ler`.

## No progress guard

`--write` stores a fingerprint (git HEAD, diff and untracked files of the repos named in the body, the story worktree or the current repo; closed story steps; loop state) in `handoffs/.progress/`. Free conversations keep the same key across sessions even when the slug changes. When a later session writes with the same fingerprint:

| Sessions in a row without progress | Result |
|---|---|
| 1 | refused until `Próximo passo` differs from the previous one and `Factos` is filled |
| 2 | the handoff is saved, but `--launch` and `kf loop-handoff` refuse with rc 1; the agent tells the user what blocks |

`--allow-stalled` launches anyway and is only for an explicit user order. Rewriting in the same session does not count, and work that cannot be measured (no git, story or loop) never counts.

A v2 body (one with a `## Verify` block) also needs `SP`, `Fase`, `Próximo comando` and `Jobs em fundo`, and assertions of the form `- file: <path>` or `- job: pid=<pid> [cmd=<substring>] log=<path>` (the job must be alive and its log non-empty).

Handoffs written by other producers (`kf handoff` via pendentes, `kf loop-handoff`) stay v1: no verify block, `--verify` warns and runs zero assertions (rc 0), and `--consume` deletes after printing.

## Backends

The backend is detected from the environment and `--backend` overrides it: `herdr` (`HERDR_PANE_ID`), `tmux` (`TMUX_PANE`), otherwise `clipboard`, which copies the prompt to paste by hand. A missing pane variable is an error naming the variable. Each Enter is resent a bounded number of times before the launch is marked as failed. The detached send logs to `$TMPDIR/handoff-send.log` and takes a per-pane lock so two handoffs never type into the same pane.

## Resume hook

`kf handoff --write` and `kf loop-handoff` record the pane (`HERDR_PANE_ID`, `TMUX_PANE` or `WEZTERM_PANE`) in the handoff. The SessionStart hook (`kf handoff-resume`) reads the hook JSON on stdin and decides per file:

| Handoff | What the new session gets |
|---|---|
| written in this pane, not launched | the full text, already consumed; if the user asks for something else, the request wins |
| launched less than 5 minutes ago | nothing: the launch sends its own prompt |
| another pane, `--precompact` or older format | one line with at most 3 names, not to be resumed unless the user asks |

`*-pendentes.md` and files older than 12 hours are ignored. The hook always exits 0 so it cannot break the start of a session.

## Measuring resumes

`kf handoff --stats [--days N]` (default 14) reads the Claude Code transcripts and prints, per day and kind (`handoff` or `sp`), how many resumed sessions never changed anything and the median tool calls, reads and context spent before the first change. pi sessions are not measured. Edits made by shell are recognised by a short list of commands, so the numbers are a trend, not an exact count.

## Wiring any harness

Measure with whatever the harness exposes, then hand off when the class is `limite`:

- token count available: `kf context-guard --tokens N --limite L`, or pipe `{"tokens": N}` into `kf context-guard --stdin-json`;
- nothing available: `kf context-guard --estimar --slug <slug>` (rough, marked `estimado`);
- before a compaction: `kf handoff --precompact [--slug <slug>]`, by hand or from any hook or script. It reads no stdin and writes the same handoff either way.

## Codex

Codex has no pane integration: run `kf sp-handoff --launch <sp.md>`, which uses herdr when present and otherwise copies the resume prompt. Wire `kf context-guard` as a hook in the Codex `config.toml` (syntax to verify on your version); Test it by hand with `--transcript <rollout.jsonl>`.

## Related commands

`kf loop-handoff --loop <skill> --slug <slug> --file BODY` hands an automatic loop over to a fresh context; `kf michi-handoff-auto decide|go` is what michi calls to decide and start the handoff.

## Dossier (optional)

A michi phase can leave one entry in the `## Dossier` section of the SP, so a cold-start agent can resume from the file alone.

- `kf dossier --sp FILE --fase F --draft [--passo P] [--gate G] [--dir D]` prints a draft built from journal steps, `git diff` and gates.
- `kf dossier --sp FILE --fase F --write "<entry>"` appends the entry; it refuses incomplete or duplicate entries.
- `kf dossier --sp FILE --fase F --check` exits 1 when the entry is missing or incomplete.
- `kf retomar --sp FILE` prints the last phase and its next step.
- No command requires it: `kf fase-check` and `kf sp-journal fim` ignore missing entries.

Fields: Feito, Decisões, Provas, Ficheiros, Próximo passo.

## Resume contract (`kf sp-handoff`)

- `--write` requires the lines `Fase:`, `Próximo passo:` and `Jobs em fundo:` in the body (plain, bold or bullet form); the draft comes from `kf dossier --draft`.
- Before writing it warns about a dirty worktree, unpushed commits and a branch different from the worktree's; `--estrito` turns the warnings into an error.
- `--launch` leaves `ack-<slug>.pending` in the handoffs directory; the new session runs `kf sp-handoff --ack <sp>` (michi step 0), which removes it and appends the latency to `ack-stats.log`. Without an ack in 60 s the sender alerts on stderr, in `ack-alerts.log` and with `notify-send`.
- `kf sp-estado` prints `⚠ progresso desatualizado` when changed files are missing from `Ficheiros tocados`; the pi resume prompt carries `Fase` and `Próximo passo`.
