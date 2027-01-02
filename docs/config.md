# `kaizen.config.json`

Optional, in the project root. Without it the defaults below apply. `init` only writes it to record the detected test command (`test.cmd`); a project with no recognised tests gets no file.

```json
{
  "spRoot": "knowledge/projects/kaizen",
  "docsRoot": "knowledge/projects",
  "reportsDir": "reports/usage",
  "prices": "my-prices.json",
  "userName": "Ana",
  "test": { "cmd": "npm test" }
}
```

| Key | Default | Used by |
|---|---|---|
| `spRoot` | `knowledge/projects/kaizen` | `sp-*` scripts: stories live in `<spRoot>/<project>/sp/{TODO,Doing,Done}` |
| `docsRoot` | `knowledge/projects` | `kf doc-list`, `kf doc-move` (DR/DP documents) |
| `reportsDir` | `reports/usage` | `kf report` |
| `prices` | bundled prices file (`rust/kf-usage/prices.json`) | cost calculation |
| `test.cmd` | detected by `init` | command that runs the target project's tests (see below) |
| `painelBackend` | `auto` | `sp-handoff --spawn`: where the new session runs (see below) |
| `qualidade` | `{}` | The quality profile (see below) |
| `verify` | detected from the repo | `{"build", "run", "cwd"}`: how the `verify` skill builds and starts the project; every field is optional |
| `protectedFiles` | `["MEMORY.md", "AGENTS.md", "CLAUDE.md", "GEMINI.md", ".cursor/rules/kaizen-flow.mdc"]` | Context files the agent must not change unasked: `kf guard` (PreToolUse hook and `diff` gate) blocks edits unless `KAIZEN_ALLOW_PROTECTED=<reason>` is set (logged). An empty list turns the guard off |
| `migrationBackup` | none | `{"path", "command", "maxAgeHours": 24, "commands": []}`: `kf guard` blocks migrations (`prisma migrate`, `supabase db push`, `sqlx migrate run`, `diesel migration run`, `psql -f` with `ALTER`/`DROP`, plus `commands`) unless `path` (a file, or a folder judged by its newest entry) changed within `maxAgeHours`. Without the key every migration is blocked. `--dry-run` and `supabase db push --local` pass |
| `herdr` | `{"maxPanesPorTab": 2, "workspacePorProjeto": true}` | herdr backend layout (see below) |
| `desenvolvimento` | none | development method: default authorisations and PR closing (see below) |
| `destinos` | none | per-project destination (`vault`, `kaizen-flow`, `repo`) for `kf sp-new`: a project listed with any destination other than `kaizen-flow` gets `merge: nunca`; unlisted projects keep the full-auto default. An invalid `kaizen.config.json` makes `kf sp-new` fail instead of falling back to defaults |
| `docs` | `{"nivel": "padrao", "lingua": "pt", "ignorar": []}` | project docs standard, see [project-docs.md](project-docs.md): `nivel` is `minimo`, `padrao` or `completo`, `lingua` is `pt` or `en`, `ignorar` lists doc ids to skip; an invalid value is a one-line error (`kf config docs`, rc 2) |
| `gate` | `{"full": [...], "docs": false}` | `kf gate --full`: `full` lists the commands run before the seal; `docs: true` adds a `kf docs-check` step when `docs.nivel` is at least `padrao` (opt-in; absent or `false` keeps the old behaviour) |
| `rules` | none | Turns on bug rules: `kf rule prove` and the `Rule:` check of `kf gate --full` (see below) |
| `todoLimit` | `40` | `kf sp-new` refuses a new story once a project holds this many TODO (a program and its children count once); a number, or `{"default": 40, "app": 60}`. Read from the repo where the command runs. `--substitui <slug>` moves that TODO story to Done, `--forcar <reason>` records `limit_override`; `kf sp-list` shows count/limit |
| `contextBudgetTotal` | `15360` | Total byte limit of `kf context-budget`, read from the root it measures; the per-file limits do not change |
| `userName` | `user` | name the scripts' warnings use for you; empty or non-string falls back to `user` |

`sources` must be a list; malformed values stop with a one-line message.

`spRoot` and `docsRoot` are relative to the project root. `init` and `status` follow `spRoot` too; when `docsRoot` is not set, DR/DP folders sit next to the stories.

### `desenvolvimento`

Names the project's development method; without it nothing changes (every commit/push/PR still asks). `kf init --metodo <m>` writes it and never overwrites an existing one.

```json
{ "desenvolvimento": { "metodo": "worktree-pr", "ramo_principal": "main", "merge_estrategia": "squash" } }
```

| Method | commit / push / pr | `pr_vigia` | `pr_merge` | Closing |
|---|---|---|---|---|
| `worktree-pr` | `auto` / `auto` / `auto` | `true` | `auto-se-verde` | push, PR, `kf pr-fechar` watches and merges only with every check green |
| `worktree-merge` | `auto` / `nunca` / `nunca` | `false` | `nunca` | local merge into the main branch |
| `direto` | `pergunta` x3 | `false` | `pergunta` | current behaviour |

Optional overrides: `commit`, `push`, `pr` (`auto|pergunta|nunca`), `pr_vigia` (bool), `pr_merge` (`auto-se-verde|pergunta|nunca`), `merge_estrategia` (`squash|merge|rebase`), `ramo_principal` (default `main`).

Precedence: SP frontmatter > `desenvolvimento` > `pergunta`. An autonomous merge also needs `worktree-pr` with `pr_merge: auto-se-verde`: without a method, `merge: auto` in the SP is not enough, and `kf next` and `kf pr-fechar` leave the merge to a human. Safety guard: the `auto` values only hold with HEAD outside `ramo_principal` (and main/master); on the main branch they fall back to `pergunta`. `restricoes` and `permitir` of the SP still win. Failed checks, conflicts or a requested review block the SP with the reason; `--admin` is never used.

### `test.cmd`

### Lint rules

`kf init` writes strong lint rules in a new project (a git repo with no commit).
In any other project it only prints what it would write; `kf init --lints` accepts.

| Written | Content |
|---|---|
| `Cargo.toml` | `unreachable_pub`, `unwrap_used`, `expect_used`, `allow_attributes_without_reason`, `too_many_lines` on `deny`; in a workspace, each member inherits them |
| `clippy.toml` | `unwrap` and `expect` allowed in tests |
| `kaizen.config.json` | `gate.full` with the test and lint commands; the push guard then requires `kf gate --full` |

Existing lint config and an existing `gate` are never edited: the missing rules are printed.
Node and Python get a gate only when a lint step is recognised (`npm run lint`, ruff). Go and other projects are reported as not covered.
Path dependencies that are not listed in `workspace.members` are not edited.

### Test command

`kf init` looks for the target project's test command by reading manifest files only (it never runs anything and never reads `.env` or secrets), first match wins:

| File | `test.cmd` |
|---|---|
| `package.json` with a real `scripts.test` | `npm test` |
| `pytest.ini`, or `pyproject.toml` with `[tool.pytest...]` | `pytest` |
| `Cargo.toml` | `cargo test` |
| `go.mod` | `go test ./...` |

The value is saved in `kaizen.config.json` (the file is created if missing) and you can edit it freely: a repeated `init` never overwrites an existing `test.cmd`, and keeps all other keys. Nothing is written when no test command is detected, or when the config is not valid JSON.

## `kaizen-hooks.json`

Optional, in the project root. Runs your own commands on workflow events. `kf hooks fire <event> --slug S --project P` reads the `hooks` list; invalid entries are dropped silently, and without the file nothing happens.

```json
{
  "hooks": [
    { "event": "michi.closed", "cmd": "npm test", "modo": "bloqueante", "timeout": 120 },
    { "event": "sp.moved", "cmd": "echo moved" }
  ]
}
```

| Field | Default | Meaning |
|---|---|---|
| `event` | required | one of `sp.created`, `sp.moved`, `michi.phase.start`, `michi.phase.end`, `michi.gate.failed`, `michi.commit`, `michi.closed` |
| `cmd` | required | command to run (non-empty string) |
| `modo` | `informativo` | `bloqueante` runs before and aborts on rc != 0 or timeout; `informativo` runs after and only warns |
| `timeout` | `10` | seconds, greater than 0 |
| `if` | `{}` | extra conditions (object) |
| `enabled` | `true` | any value other than `true` disables the entry |

## Projects

`kf sp-new --project P` needs the folder `<spRoot>/P/` to exist. `kf init` creates `_default` (with `sp|dr|dp` × `TODO|Doing|Done`); for another project:

```sh
mkdir -p knowledge/projects/kaizen/app/sp/TODO
kf sp-new --project app --slug login --priority P2
```

### `painelBackend`

Where `sp-handoff --spawn` opens the new session (`kf sp-autor` opens its panes through the same backend):

| Value | Behaviour |
|---|---|
| `auto` (default) | uses herdr when the agent runs inside it |
| `herdr` | forces herdr (the executable must be on `PATH`) |
| `background` | no terminal: each session is a detached `claude -p "/michi --auto <slug>"` process with its log in `~/.claude/sp-fila-paineis/<pid>.log`; the state is the PID |

`background` is never picked by `auto`; set it explicitly. Any other value falls back to `auto`.

### `herdr`

Layout of the herdr backend:

| Key | Default | Behaviour |
|---|---|---|
| `maxPanesPorTab` | `2` | a new pane splits to the right only while the launching tab has fewer panes than this; otherwise it opens in a new tab |
| `workspacePorProjeto` | `true` | each repo gets one herdr workspace (label = repo name, reused if it exists, created otherwise); a git worktree uses the workspace of its main repo. `false` keeps the launching pane's workspace |

Invalid values (non-integer or below 1, non-boolean) fall back to the defaults.

The handoff (`handoff --spawn`) shares one herdr layer, the Rust crate `kf-orq` (`kf_orq::herdr`): new pane, `claude` as agent, prompt by `herdr agent prompt` (no screen scraping). The Python original `core/scripts/herdr_ops.py` was removed (#356) and the duplicate Rust copy `rust/kf-vault/src/herdr_ops.rs` in SP `kaizenflow-remover-deadcode-2026-12-15` (item I1).

Herdr engine coverage lives in the Rust tests (`rust/kf-orq/tests/pane_backend.rs`); the old Python end-to-end script `herdr-e2e-multiprojeto.py` no longer exists.

## Quality profile (`qualidade`)

```json
{"qualidade": {"bloqueantes": ["npm test", "kf quality-ratchet --repo ."],
               "consultivos": ["npm run lint"],
               "fases": ["auditar"]}}
```

A profile exists when `bloqueantes` or `consultivos` is a list; without it nothing changes. `kf sp-gates --perfil <repo>` prints a block with sensible defaults for the repo type.

- `kf sp-gates <SP> --repo R` adds the profile gates to the SP's own `gates:`, without duplicates. Blocking ones stop at the first red (rc 1); advisory ones run last, are reported as `consultivo verde|aviso` and never block.
- `kf pr-fechar <PR> --sp <slug> --auditoria-relatorio F --veredicto F`: with a profile it re-runs the blocking gates before merging; a red gate, an audit report that is not `sem achados` (per `fases`; remove one only here, in the committed config) or an existing `kf auditar ciclo` verdict that is not `APROVADO` means rc 11, no merge, and the SP is set to `bloqueado` with the reason.
- An SP cannot switch the profile off; only this file can.

## Modelos (`.claude/modelos.json`)

Model and effort per role, kept out of the code: a role is `{capacidade, esforco}` — the capability names a model id, the effort one of `low|medium|high|xhigh|max`; concrete ids live only in this file. Without it every command below falls back to the session model.

```json
{
  "papeis": {"michi-exec": {"model": "claude-sonnet-5-5", "effort": "low", "fallback": ["claude-haiku-5-5"]}},
  "aliases": {"sonnet": "claude-sonnet-5-5"},
  "modelos": {"claude-sonnet-5-5": {"harness": "claude", "model": "claude-sonnet-5-5"},
              "basalt:kf-medio": {"harness": "pi", "provider": "basalt", "model": "kf-medio"}}
}
```

- The `modelos` map is per harness: each id names the harness (`claude` or `pi`), its provider and the concrete model. `resolve_papel` filters the map by `--harness`.
- The fallback chain is `model` followed by `fallback`, in order; the first id with an entry for the requested harness wins.
- `kf modelos resolve <papel> [--harness H]` prints the launch command for the role (`claude --model X --effort Y` or `pi --provider P --model M`) or `sessao` with an warning (rc 0) when there is no config, no such role or no map entry for the harness: `sessao` means "use the current session's model", i.e. no `--model` in the launch command.
- `--nivel`, `--spawn` and `--agent` are tolerant the same way: they warn on stderr and continue with the session model instead of failing.
- A neutrality test in `kf-modelos` keeps model ids out of `rust/*/src` outside `#[cfg(test)]` blocks and config; code reads roles from this file .

## Bug rules

A fixed bug leaves a rule behind. Every `fix` commit carries `Rule: <ref>` or `Rule: none (<reason>)`.

| Ref | What fails on the old code |
|---|---|
| `lint:<id>` | a linter or compiler rule |
| `ast-grep:<id>` | `<dir>/<id>.yml` |
| `test:<path>` | the test of the fix commit |

```json
{"rules": {"dir": ".kaizen/rules", "lint": "npx --no-install eslint --format json {files}",
  "test": "npx --no-install jest {test}", "config": ["eslint.config.mjs"], "link": ["node_modules"]}}
```

- `lint`: must print JSON; only findings of the requested rule id count.
- `testBuild`: optional; must succeed on both trees, or the run is an error and not a proof. For Rust: `cargo test -q --no-run`.
- `config`: files taken from `--rules-at` together with `dir`.
- `link`: untracked folders linked into the temporary trees.

`ast-grep` must be on `PATH`.

CI: call the shared workflow `.github/workflows/bug-rules.yml` of kaizen-flow, pinned by commit. It runs `ast-grep scan` and refuses changes to the files in `.kaizen/protegidos.txt`, and to the lint tables of a `Cargo.toml`, without the trailer `Protected-Files: ok`.
