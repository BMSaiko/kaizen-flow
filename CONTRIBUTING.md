# Contributing

Thanks for helping. The rules are short:

- Node stdlib and Python stdlib only; no heavy dependencies, no telemetry.
- Run the tests before opening a PR: `npm test` (runs `tests/*.test.js` with `node --test`, then the Python tests in `tests/`).
- Run `kaizen audit` — it must report nothing. The public repo must not contain personal names, local paths or private notes.
- Never commit transcripts, secrets or `.env` files. Usage reports hold metrics only, never conversation content.
- Keep adapters pure: `Adapter.render(core, target)` returns files, it does not write them.
- Commit messages: conventional (`feat`, `fix`, `docs`, `chore`), subject up to 72 characters.

## Setup

```
git clone https://github.com/BMSaiko/kaizen-flow.git
cd kaizen-flow
python -m pip install pytest pytest-xdist   # xdist é opcional: paraleliza o pytest (-n auto)
npm test
node bin/kaizen.js audit .
```

Requires Node 18+ and Python 3. Use a branch per change (`feat/<slug>`, `fix/<slug>`) and open the PR against `main`; the PR template asks for done, decisions, not done and proof.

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

1. `python core/scripts/kf_release.py plan` shows the version and the CHANGELOG entry (read-only).
2. `kf_release.py prepare` opens the release PR with the gate proof; merge it only with CI green (`kf pr-fechar`).
3. `kf_release.py publish --confirmo` (the maintainer, never an agent) tags and pushes `vX.Y.Z`; the `publish.yml` workflow publishes with provenance.

## Code layout

- `bin/kaizen.js` only routes; each command lives in `bin/commands/<name>.js` (`adapters`, `audit`, `doctor`, `init`, `python`).
- `adapters/` renders the core per harness (`claude`, `codex`, `agents-md`); the last two share `agentsAdapter()` in `adapters/util.js`.
- `core/scripts/` shares helpers through `kaizen_engine.py` (`load`, `relocate`, frontmatter). `sp-handoff.py` is a thin entry point over `handoff_pane.py`, `handoff_spawn.py` and `sp_progresso.py`; no module is above 300 lines.
- Dead imports and exports were removed; public behaviour (CLI, commands, skills) is unchanged.
- Diagrams (`architecture.svg`, `michi-cycle.svg`, `sp-workflow.svg` in `docs/assets/`): regenerate from the repo root with `python -I docs/assets/build-diagrams.py docs/assets`.

### Before / after the cleanup (non-test `.py`/`.js`)

| | before (`main`) | after |
|---|---|---|
| files | 38 | 52 |
| lines | 9722 | 10206 |
| `sp-handoff.py` | 549 | 162 |
| `bin/kaizen.js` | 268 | 37 |

Lines grew because the monoliths became small modules and new tests went in; the gain is in module size and shared helpers, not total lines.

## Python e Rust

A migração para Rust é gradual. Antes de escrever ou editar um script de `core/scripts/`, ver o estado em [docs/rust-migracao.md](docs/rust-migracao.md): scripts `em-migração` ou `rust` não se editam em Python (o teste `test_rust_migracao.py` guarda isto). Features novas: folha pura em Rust, orquestração em Python com contrato.

## Branch protection (ação do maintainer)

Em Settings → Branches → `main`, exigir como checks obrigatórios do PR: `test / test` (todas as combinações da matriz), `coverage / test` e `smoke`. A cobertura é só informativa (artefacto `coverage-*`), sem limiar.
