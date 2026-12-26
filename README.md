<p align="center">
  <img src="docs/assets/banner.svg" alt="kaizen-flow: a loop of SP, michi and Kaizen" width="100%">
</p>

<p align="center">
  <img src="docs/assets/mascot.svg" alt="Michi, the kaizen-flow mascot: a violet cat whose tail loops into an upward cycle" width="160">
</p>

# kaizen-flow

<p align="center">
  <a href="https://github.com/BMSaiko/kaizen-flow/actions/workflows/ci.yml"><img src="https://github.com/BMSaiko/kaizen-flow/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust stable">
</p>

```bash
kf --help
```

A small workflow for working with coding agents:

- **SP** (Super Prompt): a user story in 8 fixed sections (role, context, objective, success criteria, constraints, seams, steps, done-when).
- **michi**: the cycle that executes an SP in five phases: understand, plan, do, verify and ship (`entender`, `plano`, `fazer`, `verificar`, `ship`). The last three are required.
- **Kaizen**: every cycle ends with a reflect step, so the workflow gets cheaper and sharper each time.
- **Usage analysis**: tokens and API-equivalent cost per day, session, model and 5 h window, from your local transcripts (metrics only, never conversation content).

Neutral tools and `kf` commands that any agent or human can call. Single Rust binary (`kf`); no telemetry.

## Quickstart

Requirements: Linux x86_64, `git` and `curl`; `~/.local/bin` on your `PATH`.

```sh
base=https://github.com/BMSaiko/kaizen-flow/releases/latest/download
bin=kf-x86_64-unknown-linux-gnu
curl -fsSL -O "$base/$bin" -O "$base/$bin.sha256"
sha256sum -c "$bin.sha256" && install -Dm755 "$bin" ~/.local/bin/kf
cd your-project
kf init                                                                 # create the SP, DR and DP folders
kf sp-new --project _default --slug login --priority P2   # write a story
kf usage --days 30                                                  # what it cost
```

Want to see the cycle first? `kf demo` runs it end to end in a throwaway folder (init, write an SP, gates, Done, report); `--keep` leaves the folder. Recording: [`docs/assets/demo.cast`](docs/assets/demo.cast) (play with `asciinema play`).

A new story is a skeleton: `kf sp-new` warns until you fill in its gates, decisions and cuts.

More detail in [Install](#install) and the [documentation](#documentation).

## Contents

- [Quickstart](#quickstart)
- [How it works](#how-it-works)
- [Why it uses fewer tokens and ships more](#why-it-uses-fewer-tokens-and-ships-more)
- [Install](#install)
- [Documentation](#documentation)
- [Known limits](#known-limits)
- [Contributing and license](#contributing-and-license)

## How it works

<p align="center">
  <img src="docs/assets/sp-workflow.svg" alt="SP workflow: brainstorm, swot, grill-me and dr build an 8-section Super Prompt that moves TODO, Doing, Done, closes with sp-fechar and runs in parallel through sp-handoff --spawn" width="100%">
</p>

<p align="center">
  <img src="docs/assets/michi-cycle.svg" alt="michi cycle: entender and plano are optional; fazer, verificar and ship are required" width="100%">
</p>

<p align="center">
  <img src="docs/assets/architecture.svg" alt="Architecture: core skills and commands, the kf binary, your project" width="100%">
</p>

In parallel mode each story runs in its own terminal pane (up to 3 in total) with its own worktree and a status file; the state file brings questions and permission requests to you. No `Agent` subagents are used.

## Why it uses fewer tokens and ships more

Analyses of one author's own usage reports (Claude Code, API-equivalent cost): the first bullet covers the current window (2026-11-20 to 2026-12-21); the last two cover an earlier analysis (2026-10-15 to 2026-11-02, 19 days, one repo):

- **404 SPs closed and 871 commits** (all time). Transcript window 2026-11-20 to 2026-12-21: 45,214 requests, ~20.0M output tokens, $826.70 API-equivalent (~$2.05 per SP, window mismatch; quota is 5 h windows, not dollars). Method, formulas, per-metric tables and limits: [docs/provas/metricas-poda-v1.md](docs/provas/metricas-poda-v1.md). Before/after only, no control group.
- **Cache reads were 1,839M tokens against 11.6M of output**: almost all spend is re-reading stable context, not generating. Fixed SP sections and short rules keep that context small and cacheable.
- **Average context fell from 123K per request in the first week to about 80K per request from 2026-10-20 on** (inside michi cycles). The context guard (300K by default, 115K while a loop is active, 150K for `sp-loop`) stops sessions from growing until every request drags the whole history.

Why the workflow behaves this way:

1. **A fixed-shape SP replaces re-explaining.** Role, context, success criteria, constraints and done-when are written once; the agent does not ask or guess again mid-task.
2. **Research before action.** Searching the repo up front avoids the edit, break, re-read loop that burns the most tokens.
3. **TDD-shaped plan and gates.** "Done" is a test or visible proof, not the agent's opinion, so there is less rework and fewer "are you sure?" turns.
4. **Fresh-context handoff.** Progress is saved in the SP, then the session restarts clean. State lives in a file, not in a growing transcript.
5. **Reflect every cycle.** Each cycle trims the skills and rules that cost tokens without paying back (one pass cut a skill by 3.2 KB and disabled 10 unused skills), so the workflow can be tuned against numbers. The data so far does not show that cost per SP falls over time (see [docs/provas/metricas-poda-v1.md](docs/provas/metricas-poda-v1.md)).
6. **Measured, not guessed.** `kf usage` shows cost per SP, per day and per 5 h window, so a regression shows up in numbers.

### Why the context guardrail matters

`kf context-guard` is a hook that reads the session transcript, warns at `max(80% of the limit, limit − 15000)` tokens (`CLAUDE_CONTEXT_LIMIT`, default 300000, so the warning lands at 285K; with an active loop the ceiling stays at 115K, or 150K for `sp-loop`) and, at the limit, tells the agent to finish the current step and run the handoff. The reasons:

- **Cost grows with every request, not just with size.** Each request re-sends the whole context. A session at 200K pays about twice per request what one at 100K pays (the first-day average here was 205K), and it pays it on every remaining step, so cost per step climbs the longer a session runs.
- **Quality drops in long contexts.** Old tool output, abandoned approaches and stale file reads compete with the current task. The agent contradicts earlier decisions or re-reads what it already knew. A fresh context with a clean SP is sharper.
- **Compaction is lossy and unplanned.** Hitting the hard window forces an automatic summary at a moment you did not choose, possibly mid-edit. The guard acts early, at a step boundary, never in the middle of one.
- **The SP is the memory, not the transcript.** Because progress is written to the SP before the handoff, the new session starts from a few KB of state instead of 100K of history, and nothing important is lost.
- **It makes cost predictable.** A fixed ceiling bounds the worst-case price of a request, so one forgotten long session cannot dominate the bill.

The warning leaves 15K tokens of room to finish the step cleanly (never less than 80% of the limit). Raise or lower the limit with `CLAUDE_CONTEXT_LIMIT` to fit your model and budget. The guard also reads Codex rollouts (`event_msg` / `token_count`). Without the hook wired, hand off by hand.

Caveat: this is one user's data with no controlled baseline (same tasks without the workflow), so read it as evidence of where tokens go, not as a benchmark. Run `kf usage` on your own project to check.

## Install

Requirements: Linux x86_64, `git` and `curl`. The binary comes from the [latest GitHub release](https://github.com/BMSaiko/kaizen-flow/releases/latest); `kf self-update` replaces it with the newest one.

```sh
base=https://github.com/BMSaiko/kaizen-flow/releases/latest/download
bin=kf-x86_64-unknown-linux-gnu
curl -fsSL -O "$base/$bin" -O "$base/$bin.sha256"
sha256sum -c "$bin.sha256" && install -Dm755 "$bin" ~/.local/bin/kf
cd your-project
kf init         # creates the SP, DR and DP folders
kf doctor       # exits non-zero if something is missing
```

`init` never overwrites existing files: anything already there is kept and reported.

## Harness independence

A harness that only calls `kf` can run a whole story and resume it cold: no hooks, session variables or model ids are needed (`rust/kf/tests/null_harness.rs`). `kf neutralidade` keeps it that way in CI: the adapter files are listed in `neutrality.json`, and older mentions of a harness or model elsewhere in the core are frozen in a baseline that may not grow.

## Documentation

| Doc | Contents |
|---|---|
| [pi](docs/pi.md) | Handoff, context warning and local models on pi (no Claude hooks) |
| [Use cases](docs/use-cases.md) | "I want to..." recipes for install, usage, stories and handoff, numbered `UC-NNN` |
| [Edge cases](docs/edge-cases.md) | numbered `EC-NNN` catalog of interruptions, crashes and broken state, each linked to its test; coverage with `kf catalog` |
| [Terminal panes](docs/term.md) | herdr panes, `kf term` and `kf term-ls` |
| [Commands](docs/commands.md) | every `kaizen` command, option and workflow script |
| [Agent commands](docs/agent-commands.md) | `/sp`, `/michi`, `/sp-handoff`, `/verify`, `/dogfood`, `/auditar`, `/pr-fase`, `/kf-ship` and the michi cycle |
| [Tests](docs/testes.md) | `cargo test`, test-command detection in `init`, the michi test phase (`sp-gates --testes`), CI and coverage |
| [Usage and cost](docs/usage-and-cost.md) | transcripts read, prices file, reports |
| [Config](docs/config.md) | `kaizen.config.json`, `kaizen-hooks.json` and project folders |
| [Handoff](docs/handoff.md) | fresh-context handoff, parallel panes, backends, CLI vs desktop app |
| [Privacy audit](docs/privacy-audit.md) | what `kf privacy-audit` scans for |
| [Error log](docs/error-log.md) | `kf_errlog`: JSONL log of script failures, location, fields, secret filtering |
| [Performance](docs/perf.md) | `kf perf`: measure commands and guard against slowdowns |
| [Project docs](docs/project-docs.md) | the project docs standard and `kf docs-check` |
| [Development](docs/development.md) | build, test and gates of this repo |
| [Git workflow](docs/git-workflow.md) | branches, commits and pull requests |
| [Glossary](docs/glossary.md) | SP, michi, Kaizen, gate |
| [Scope](docs/scope.md) | what is in and out |
| [Feature map](docs/feature-map.md) | where each feature lives and its tests |

## Known limits

- Release binaries exist only for Linux x86_64, and CI runs only on Linux. Other systems are not tested.
- `kf quality` still calls Python tools (`ruff`, `pytest`), so contributors need them; users of the `kf` binary do not.
- The documentation mixes English and Portuguese.

## Contributing and license

Contributions are welcome: read [CONTRIBUTING](CONTRIBUTING.md) first (tests with `cargo test`, `kf privacy-audit` clean, conventional commits). Released under the MIT license, see [LICENSE](LICENSE). `core/` is the source of truth for skills, commands and scripts: edit them here (the maintainer installs them from a clone, symlinked into `~/.claude` and `~/.pi`).
