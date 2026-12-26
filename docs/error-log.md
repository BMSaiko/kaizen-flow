# Error log

Every failure of an `sp-*` command (an error or a non-zero exit code) is appended as one JSON line, so recurring errors become visible.

- **Module:** `rust/kf-sp/src/kf_errlog.rs` (crate `kf-sp`); tests therein.
- **Location:** `$KF_ERRLOG`, else `%LOCALAPPDATA%\kaizen-flow\errors.jsonl`, else `~/.local/state/kaizen-flow/errors.jsonl`. Outside git.
- **Rotation:** at 1 MiB the file moves to `errors.jsonl.1` (one generation).
- **Fields:** `ts` (UTC), `script`, `args` (filtered), `tipo` (exception name or `mensagem`), `mensagem` (max 500 chars), `branch`, `rc`, optional `contexto`, optional `ec` (the `EC-NNN` code given or the first one in the message).
- **Secrets:** values of sensitive flags, `KEY=value` pairs, known token shapes and `.env`/key file paths are replaced by `***`.
- **Read it:** `kf error-log [--tail N] [--summary]` prints the last N entries (default 10) or counts per script and type; module `rust/kf-sp/src/error_log_cmd.rs`.
- **Best effort:** a failed write never breaks the script; message, stdout and exit code are unchanged.
- **Unexpected exception:** printed in the error format below as `EC-010` with rc 1 and no stack trace; `KF_DEBUG=1` or `--debug` re-raises it (full stack).

Wire a Rust command with `kf_errlog::wrap` (crate `kf-sp`); the Python wiring (`kf_errlog.executar`) went with the removed `.py` scripts.

## Phase checkpoint and journal

`kf sp-journal` keeps durable per-SP state so an interrupted run can resume (`kf sp-resume` reads it).

- **Files:** `<worktree>/.kaizen/estado/<slug>.json` (atomic checkpoint, Rust crate `kf-disco`) and `<slug>.journal.jsonl` (append-only, one JSON event per line: `ts`, `pid`, `fase`, `passo`, `evento` = `inicio|fim|revertido`, `idempotente`; fsync per event). Both are git-ignored.
- **Interrupted step:** an `inicio` without `fim` is reported by `estado` with `acao: repetir` (idempotent) or `reverter` (restore with `kf michi-checkpoint`).
- **Truncated last line:** ignored with a warning and repaired before the next append.
- **Corrupt state:** the file moves to `<file>.corrupt-<ts>` (never deleted, never overwritten) and the state is rebuilt from git and the SP `phase:`; the user confirms.
- **Signals:** SIGINT, SIGBREAK and console close (`CTRL_CLOSE_EVENT`) write `interrompido: true` and re-raise within 1 s.

## Error message format

Every refusal or error of the `sp-*`/michi/kaizen scripts uses one format (module `rust/kf-sp/src/kf_errors.rs` (crate `kf-sp`)), in European Portuguese, one line per part, with the edge-case code from [catalogo.json](catalogo.json) first:

```
EC-016 O quê: SP x em pausa até 2026-11-18T15:00:00
  Porquê: quota/limite de uso do modelo: Claude usage limit reached …
  Estado guardado: checkpoint e journal intactos
  Próximo: esperar até 2026-11-18T15:00:00 e `kf sp-resume x`
```

A contract test (`ecs_do_codigo_estao_no_catalogo` em `rust/kf-sp/src/kf_errors.rs`) checks that every `EC-NNN` used by the scripts exists in the catalogue. Codes and the next command:

| EC | Situation | Next command |
|---|---|---|
| EC-010 | unexpected exception in a script | rerun with `KF_DEBUG=1`, report with the log line |
| EC-016 | model quota / rate limit / overloaded | `kf sp-resume <slug>` (`retoma_em` is legacy: no writer since [ADR 0010](adr/0010-remover-factory-orquestracao.md)) |
| EC-017 | network down (DNS, reset, timeout) | same as EC-016 (default pause `KF_RETOMA_MIN`) |
| EC-056 | model login/session expired | log in to the harness, then `kf sp-resume <slug>` |
| EC-025 | branch behind the main branch | `git merge <main>` in the worktree |
| EC-027 | story orphaned (no live owner) | `kf sp-resume <slug>` |
| EC-031 | main checkout off the main branch | `git -C <main checkout> checkout <main>` |
| EC-033 | no free pane slot | wait for a pane to close; `kf term limpar` (dry-run, `--apply`) prunes dead panes |
| EC-036 | no terminal multiplexer | open WezTerm/tmux/herdr or run without `--concorrencia` |
| EC-038 | stale SP state to abandon | `kf sp-resume <slug> --restart` (archives, never deletes) |
| EC-042 | lock held by a live process | retry in a few seconds |
| EC-043 | story already running in another pane | wait, or `kf sp-resume <slug> --unlock` if the pane is gone |
| EC-045 / EC-047 | `git`/Python missing from PATH, or kaizen pieces missing in a project | `kf sp-preflight` (EC-045) / `kf doctor --fix` (EC-047) |
| EC-050 | no state to resume | `/michi <slug>` from the start |
| EC-060 | dirty worktree at start | commit, or `git stash push -u -m <tag>` (`kf sp-preflight --fix`) |
| EC-061 | worktree on the wrong branch | `git checkout agent/<slug>` |
| EC-062 | story worktree missing | `git worktree add <dir> -b agent/<slug>` |
| EC-063 | prunable worktree | `git worktree prune` (`--fix`) |
| EC-064 | merge/rebase half done | `--continue` or `--abort` by hand |
| EC-065 | git or Python missing | install it and open a new terminal |
| EC-067 | invalid request (slug, transition, phase, option) | follow the message |
| EC-068 | kaizen pieces missing in a project | `kf doctor --fix` |

## Guard refusals

`kf push-guard` and `kf guard check` (not the generic `kf guard` hook, which keeps its own messages) end every refusal with `Próximo: <command>`, the exact command to run next; a placeholder such as `<slug>` appears only when the value cannot be known.

For a command over 400 characters, a `cd` refusal prints only the fixed `cd` line; the rest of the command stays the same.

Safe rewrite, closed list with one entry: a `cd <dir>` followed by `;` or a new line before a `git commit` gets `|| exit 1`, and the command runs without a refusal. It applies only in Claude Code (pi ignores a hook's changed input, so it still refuses and prints the fixed command), and only to a literal command: one `cd` at the start to an existing directory, then only `git add/commit/status/log/diff/show/rev-parse` (no global git options), `echo`, `ls`, `cat` and similar; no variables, substitutions, escapes, heredocs, comments, assignments or output files. It never applies when the rewritten command would be refused for another reason. The hook sends `updatedInput` without `permissionDecision`, so permission rules still apply.

## Preflight

`kf sp-preflight [slug] [--repo dir] [--json] [--fix]` (`kf sp-preflight`) only reads: it lists each problem above (EC-025/027/031/060-065) with its level (`erro` stops a michi run in auto mode, `aviso` informs) and the safe fix. rc 0 clean, 1 problems, 2 usage error. `--fix` runs only the safe list (`stash push -u -m`, `worktree prune`, `checkout <branch>`), one by one, after a terminal confirmation (EOF counts as no). It never deletes. michi runs it at start, `kf sp-resume` before resuming (warnings only). Target: under 2 s.
