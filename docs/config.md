# `kaizen.config.json`

Optional, in the project root. Without it the defaults below apply. `init` only writes it to record the detected test command (`test.cmd`); a project with no recognised tests gets no file.

```json
{
  "spRoot": "knowledge/projects/kaizen",
  "docsRoot": "knowledge/projects",
  "reportsDir": "reports/usage",
  "sources": ["claude", "codex"],
  "prices": "my-prices.json",
  "userName": "Ana",
  "test": { "cmd": "npm test" }
}
```

| Key | Default | Used by |
|---|---|---|
| `spRoot` | `knowledge/projects/kaizen` | `sp-*` scripts: stories live in `<spRoot>/<project>/sp/{TODO,Doing,Done}` |
| `docsRoot` | `knowledge/projects` | `doc-list.py`, `doc-move.py` (DR/DP documents) |
| `reportsDir` | `reports/usage` | `kaizen report` |
| `sources` | `["claude", "codex"]` | `kaizen usage`, `kaizen report` |
| `prices` | bundled prices file (`rust/kf-usage/prices.json`) | cost calculation |
| `test.cmd` | detected by `init` | command that runs the target project's tests (see below) |
| `painelBackend` | `auto` | `sp-handoff --spawn`: where the new session runs (see below) |
| `qualidade` | `{"coberturaDiff": 85}` | `kf sp-cobertura-diff`: minimum % coverage of the lines a diff adds (0-100; invalid falls back to 85). Also the quality profile (see below) |
| `protectedFiles` | `["MEMORY.md", "AGENTS.md", "CLAUDE.md", "GEMINI.md", ".cursor/rules/kaizen-flow.mdc"]` | Context files the agent must not change unasked: `kf guard` (PreToolUse hook and `diff` gate) blocks edits unless `KAIZEN_ALLOW_PROTECTED=<reason>` is set (logged). An empty list turns the guard off |
| `herdr` | `{"maxPanesPorTab": 2, "workspacePorProjeto": true}` | herdr backend layout (see below) |
| `desenvolvimento` | none | development method: default authorisations and PR closing (see below) |
| `docs` | `{"nivel": "padrao", "lingua": "pt", "ignorar": []}` | project docs standard, see [project-docs.md](project-docs.md): `nivel` is `minimo`, `padrao` or `completo`, `lingua` is `pt` or `en`, `ignorar` lists doc ids to skip; an invalid value is a one-line error (`kf config docs`, rc 2) |
| `gate` | `{"full": [...], "docs": false}` | `kf gate --full`: `full` lists the commands run before the seal; `docs: true` adds a `kf docs-check` step when `docs.nivel` is at least `padrao` (opt-in; absent or `false` keeps the old behaviour) |
| `todoLimit` | `40` | `kf sp-new` refuses a new story once a project holds this many TODO (a program and its children count once); a number, or `{"default": 40, "app": 60}`. Read from the repo where the command runs. `--substitui <slug>` moves that TODO story to Done, `--forcar <reason>` records `limit_override`; `kf sp-list` shows count/limit |
| `userName` | `user` | name the scripts' warnings use for you; empty or non-string falls back to `user` |

`sources` must be a list; malformed values stop with a one-line message.

`spRoot` and `docsRoot` are relative to the project root. `init` and `status` follow `spRoot` too; when `docsRoot` is not set, DR/DP folders sit next to the stories.

### `desenvolvimento`

Names the project's development method; without it nothing changes (every commit/push/PR still asks). `kaizen init --metodo <m>` writes it and never overwrites an existing one.

```json
{ "desenvolvimento": { "metodo": "worktree-pr", "ramo_principal": "main", "merge_estrategia": "squash" } }
```

| Method | commit / push / pr | `pr_vigia` | `pr_merge` | Closing |
|---|---|---|---|---|
| `worktree-pr` | `auto` / `auto` / `auto` | `true` | `auto-se-verde` | push, PR, `kf pr-fechar` watches and merges only with every check green |
| `worktree-merge` | `auto` / `nunca` / `nunca` | `false` | `nunca` | local merge into the main branch |
| `direto` | `pergunta` x3 | `false` | `pergunta` | current behaviour |

Optional overrides: `commit`, `push`, `pr` (`auto|pergunta|nunca`), `pr_vigia` (bool), `pr_merge` (`auto-se-verde|pergunta|nunca`), `merge_estrategia` (`squash|merge|rebase`), `ramo_principal` (default `main`).

Precedence: SP frontmatter > `desenvolvimento` > `pergunta`. Safety guard: the `auto` values only hold with HEAD outside `ramo_principal` (and main/master); on the main branch they fall back to `pergunta`. `restricoes` and `permitir` of the SP still win. Failed checks, conflicts or a requested review block the SP with the reason; `--admin` is never used.

### `test.cmd`

`kaizen init` looks for the target project's test command by reading manifest files only (it never runs anything and never reads `.env` or secrets), first match wins:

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

`kf sp-new --project P` needs the folder `<spRoot>/P/` to exist. `kaizen init` creates `_default` (with `sp|dr|dp` × `TODO|Doing|Done`); for another project:

```sh
mkdir -p knowledge/projects/kaizen/app/sp/TODO
kf sp-new --project app --slug login --priority P2
```

### `painelBackend`

Where `sp-handoff --spawn` opens the new session (`kf sp-autor` opens its panes through the same backend):

| Value | Behaviour |
|---|---|
| `auto` (default) | detects the multiplexer the agent runs in: WezTerm, then tmux |
| `wezterm`, `tmux` | forces that multiplexer (the executable must be on `PATH`) |
| `background` | no terminal: each session is a detached `claude -p "/michi --auto <slug>"` process with its log in `~/.claude/sp-fila-paineis/<pid>.log`; the state is the PID |

`background` is never picked by `auto`; set it explicitly. Any other value falls back to `auto`.

### `herdr`

Layout of the herdr backend (herdr is also picked by `auto`, before WezTerm and tmux):

| Key | Default | Behaviour |
|---|---|---|
| `maxPanesPorTab` | `2` | a new pane splits to the right only while the launching tab has fewer panes than this; otherwise it opens in a new tab |
| `workspacePorProjeto` | `true` | each repo gets one herdr workspace (label = repo name, reused if it exists, created otherwise); a git worktree uses the workspace of its main repo. `false` keeps the launching pane's workspace |

Invalid values (non-integer or below 1, non-boolean) fall back to the defaults.

The handoff (`handoff --spawn`) shares one herdr layer, the Rust crate `kf-orq` (`kf_orq::herdr`): new pane, `claude` as agent, prompt by `herdr agent prompt` (no screen scraping). The Python original `core/scripts/herdr_ops.py` was removed (#356) and the duplicate Rust copy `rust/kf-vault/src/herdr_ops.rs` in SP `kaizenflow-remover-deadcode-2026-12-15` (item I1).

Herdr engine coverage lives in the Rust tests (`rust/kf-orq/tests/herdr_spike.rs`, `rust/kf-orq/tests/pane_backend.rs`); the old Python end-to-end script `herdr-e2e-multiprojeto.py` no longer exists.

## Quality profile (`qualidade`)

```json
{"qualidade": {"bloqueantes": ["npm test", "kf quality-ratchet --repo ."],
               "consultivos": ["npm run lint"],
               "fases": ["auditar", "review"]}}
```

A profile exists when `bloqueantes` or `consultivos` is a list; without it nothing changes (repos with only `coberturaDiff` keep the old behaviour). `kf sp-gates --perfil <repo>` prints a block with sensible defaults for the repo type.

- `kf sp-gates <SP> --repo R` adds the profile gates to the SP's own `gates:`, without duplicates. Blocking ones stop at the first red (rc 1); advisory ones run last, are reported as `consultivo verde|aviso` and never block.
- `kf pr-fechar <PR> --sp <slug> --auditoria-relatorio F --review-estado F`: with a profile it re-runs the blocking gates before merging; a red gate, a audit report that is not `sem achados` or a review state that is not `APROVADO` (per `fases`; remove one only here, in the reviewed config) means rc 11, no merge, and the SP is set to `bloqueado` with the reason.
- An SP cannot switch the profile off; only this file can.

## Design gates (`design`, `ui: sim` SPs only)

```json
{"design": {"startCmd": "npm run dev", "url": "http://localhost:5173", "rotas": ["/", "/sobre"],
            "limiarDiff": 0.01, "breakpoints": {"sm": 640, "md": 768, "xl": 1280},
            "lighthouse": {"cmd": "npx lighthouse {url} --output=json --quiet --chrome-flags=--headless", "minPerformance": 0.8}}}
```

- `kf ds-lint [--dir D]`: colour, spacing and typography literals outside the tokens (CSS/SCSS/TSX/JSX/HTML/Vue/Svelte), `file:line`; rc 1 on any. `ds-lint-ignore` on a line skips it.
- `kf ds-verify [--dir D]`: starts the app (`startCmd`), runs axe (WCAG 2.2 AA) and screenshots at 3 breakpoints against `design/baselines/`; rc 1 on serious/critical violations, diff above `limiarDiff`, a missing baseline or a failed performance budget; writes `design/relatorio.json`. rc 3 = no browser/Playwright/axe (never green). Baselines change only with `--atualizar-baselines` (logged in the SP with `--sp`).
- Playwright and `@axe-core/playwright` are dev tools of the target project, never dependencies of this package.
- `kf sp-gates <SP> --repo R` injects both only when the SP frontmatter has `ui: sim`: `ds-lint` blocking; `ds-verify` blocking when Playwright is installed in the repo, otherwise advisory with a warning.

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
- A neutrality test in `kf-modelos` keeps model ids out of `rust/*/src` outside `#[cfg(test)]` blocks and config; code reads roles from this file (e.g. `kf docs-bench exec` reads the `sub-agente` role).
