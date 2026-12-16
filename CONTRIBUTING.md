# Contributing

Thanks for helping. The rules are short:

- Node stdlib only; no heavy dependencies, no telemetry.
- Run the tests before opening a PR: `npm test` (runs `tests/*.test.js` with `node --test` via `kf-testrun`) and `cargo test --manifest-path rust/Cargo.toml`.
- Run `kaizen audit` — it must report nothing. The public repo must not contain personal names, local paths or private notes.
- Never commit transcripts, secrets or `.env` files. Usage reports hold metrics only, never conversation content.
- Every `kf` subcommand must answer `--help` and `-h` (rc 0, no side effects): add an entry to `rust/kf/src/help.rs` with every new command; `cargo test -p kf` fails otherwise.
- Keep adapters pure: `Adapter.render(core, target)` returns files, it does not write them.
- Commit messages: conventional (`feat`, `fix`, `docs`, `chore`), subject up to 72 characters.

## Setup

```
git clone https://github.com/BMSaiko/kaizen-flow.git
cd kaizen-flow
cargo build --manifest-path rust/Cargo.toml
npm test
node bin/kaizen.js audit .
```

Requires Node 18+ and Rust (for the `kf` binary and `cargo test`). Use a branch per change (`feat/<slug>`, `fix/<slug>`) and open the PR against `main`; the PR template asks for done, decisions, not done and proof.

## Development method

This repo uses `desenvolvimento.metodo: worktree-pr` (`kaizen.config.json`, see `docs/config.md`):

- Work on a branch in its own worktree (`agent/<slug>`); never on `main`.
- Commit, push and PR are automatic from that branch; the PR body follows the template.
- `kf pr-fechar <PR> --repo .` watches the PR and merges (squash) only when every check is green and there is no conflict.
- Red checks, a conflict or a requested review stop the flow with the reason; nothing is merged and `--admin` is never used.
- On `main` the automatic permissions fall back to asking.

## Workflow (SP and michi)

Larger changes follow the kaizen flow this project ships: write the story as an SP (see `docs/commands.md`), then run it through the michi phases (research, plan, act, gates, review, PR). Small fixes do not need an SP. By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md); report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Where `core/` comes from

`core/` (skills, commands, scripts) is the source of truth: edit the pieces here, in the repo. The maintainer clones the repo to `~/.kaizen-flow` and symlinks `core/` into `~/.claude` and `~/.pi`; `git pull` updates every session.

Personal values never live in `core/`: `kaizen init`/`doctor` fill the `{{userName}}`, `{{userFullName}}`, `{{agentName}}`, `{{agentSlug}}` markers with neutral defaults.

### Maintainer flow

1. Edit the piece in `core/` (skills, commands, scripts).
2. `npm test` and `kaizen audit .`.
3. `git pull` in `~/.kaizen-flow` after merging.
4. Write a `COMMIT_*.md` and wait for the maintainer's confirmation before committing. Nothing here commits or pushes on its own; push only on explicit request.

### Releasing

1. `kf release plan` shows the version and the CHANGELOG entry (read-only).
2. `kf release prepare` opens the release PR with the gate proof; merge it only with CI green (`kf pr-fechar`).
3. `kf release publish --confirmo` (the maintainer, never an agent) tags and pushes `vX.Y.Z`; the `publish.yml` workflow publishes with provenance.

## Code layout

- `bin/kaizen.js` only routes; each command lives in `bin/commands/<name>.js` (`adapters`, `audit`, `demo`, `doctor`, `ds`, `erros`, `init`, `status`, `term`); the rest goes to the `kf` binary.
- `adapters/` renders the core per harness (`claude`, `codex`, `agents-md`); the last two share `agentsAdapter()` in `adapters/util.js`.
- `core/scripts/` is zero-Python (python-zero): everything lives in the Rust crates under `rust/`; frontmatter, `relocate` and the SP reads live in the `kf engine` CLI. No module is above 300 lines.
- Dead imports and exports were removed; public behaviour (CLI, commands, skills) is unchanged.
- Diagrams (`architecture.svg`, `michi-cycle.svg`, `sp-workflow.svg` in `docs/assets/`): edit the SVG files directly (the old generator build-diagrams was removed).

### Before / after the cleanup (non-test Python/`.js`)

| | before (`main`) | after |
|---|---|---|
| files | 38 | 52 |
| lines | 9722 | 10206 |
| sp-handoff | 549 | 162 |
| `bin/kaizen.js` | 268 | 37 |

Lines grew because the monoliths became small modules and new tests went in; the gain is in module size and shared helpers, not total lines.

## Zero-Python (python-zero concluído)

A migração para Rust acabou: não há nenhum script Python no repo. A política e o histórico vivem em [docs/rust-migracao.md](docs/rust-migracao.md); a guarda `kf-quality::rust_migracao` falha com qualquer script Python novo. Todo o código novo do kf é Rust (`rust/`), com contrato em `docs/contratos-orquestracao.md` para orquestração.

## Branch protection (ação do maintainer)

Em Settings → Branches → `main`, exigir como checks obrigatórios do PR: `test / test` (todas as combinações da matriz), `coverage / test` e `smoke`. A cobertura é só informativa (artefacto `coverage-*`), sem limiar.
