# Project docs standard

`kf docs-spec` defines which docs a project carries, by level and by project kind. The table below is the single source of truth: it lives in `rust/kf-projdocs/src/spec.rs` and a test fails if this page drifts from it.

## Levels

Levels nest: `minimo` ⊂ `padrao` ⊂ `completo`. Each level adds docs and never removes one.

| Level | Adds | Pick it when |
|---|---|---|
| `minimo` | `AGENTS.md` (4 KiB at most), `CLAUDE.md` with `@AGENTS.md`, gates in `kaizen.config.json`, PR template | scripts, spikes, experiments, one-person tools |
| `padrao` | feature map, ADRs, scope, development, git workflow, glossary, CI | any project with more than one feature or more than one contributor (the default) |
| `completo` | requirements, architecture, decisions, risks, metrics, threat model, roadmap, diagrams | products with users, data or money at stake, or long-lived systems |

Choose the lowest level whose docs you will keep current. An outdated doc costs more than a missing one.

## Stable ids

Ids are stable. Renaming one breaks the generators, the checkers and the skills that route by id. Adding an id is fine.

<!-- docs-spec:begin -->
| Id | Path | Level | Limit | Required sections |
|---|---|---|---|---|
| `agents` | `AGENTS.md` | minimo | 4096 B | Read order, Hard rules, Commands |
| `claude` | `CLAUDE.md` | minimo | 1024 B | @AGENTS.md |
| `config` | `kaizen.config.json` | minimo | - | test.cmd, docs |
| `pr-template` | `.github/pull_request_template.md` | minimo | 2048 B | Done, Decisions, To do, Proof, Checklist |
| `feature-map` | `docs/feature-map.md` | padrao | - | Feature, Status, Code, Tests, API, Data, Events, SP |
| `adr` | `docs/adr/README.md` | padrao | - | Template, 0001 Stack, Status, Review trigger |
| `scope` | `docs/scope.md` | padrao | - | In, Out, Exit criteria |
| `development` | `docs/development.md` | padrao | - | Setup, Test, Gates |
| `git-workflow` | `docs/git-workflow.md` | padrao | - | Branches, Commits, Pull requests |
| `glossary` | `docs/glossary.md` | padrao | - | Terms |
| `ci` | `.github/workflows/ci.yml` | padrao | - | gates |
| `design` | `docs/DESIGN.md` | padrao | - | Principles, Design system, Components, Accessibility |
| `requirements` | `docs/requirements.md` | completo | - | Functional, Non-functional |
| `architecture` | `docs/architecture.md` | completo | - | Overview, Components, Data flow |
| `decisions` | `docs/decisions.md` | completo | - | Decision, Evidence, Date |
| `risks` | `docs/risks.md` | completo | - | Risk, Trigger, Mitigation |
| `metrics` | `docs/metrics.md` | completo | - | Metric, Owner, Target |
| `threat-model` | `docs/threat-model.md` | completo | - | Assets, Threats, Mitigations |
| `roadmap` | `docs/roadmap.md` | completo | - | Now, Next, Later |
| `diagrams` | `docs/diagrams/README.md` | completo | - | Index |
| `deny` | `deny.toml` | completo | - | [licenses], [bans], [sources] |
<!-- docs-spec:end -->

The `Limit` column is a hard cap in bytes. `Required sections` are headings, or table columns for `feature-map`. The `generator` field of each entry (same as the id) names the generator that scaffolds it. Conditional docs: `deny` only applies to Rust projects; `design` is only created and checked when a frontend UI is detected (react, vue, svelte, @angular/core, next, nuxt or gatsby in `package.json`) or when `kf docs-init --design` is passed.

## Project kinds

`kf docs-spec --detect <repo>` returns the kind and the code roots, reading file names only (`git ls-files` inside a git repo, a bounded walk otherwise).

| Kind | Markers |
|---|---|
| `rust` | `Cargo.toml` |
| `node` | `package.json` |
| `python` | `pyproject.toml`, `setup.py`, `requirements.txt` |
| `java` | `pom.xml`, `build.gradle`, `build.gradle.kts` |
| `other` | none of the above |

With several kinds present, the one with the most source files wins; a tie goes to the order rust, java, python, node. Code roots are the directories holding the winning kind's markers, with nested ones folded into the outer root.

## Commands

```bash
kf docs-spec --json                       # every doc, all levels
kf docs-spec --json --nivel minimo        # docs of one level
kf docs-spec --markdown --nivel padrao    # the table above for a level
kf docs-spec --detect path/to/repo --json # kind and code roots
kf config docs --repo . --json            # effective docs settings
kf docs-check [repo] --json               # verify the docs of a repo
kf docs-init [repo] [--nivel N] [--only id,id] [--lingua en|pt] [--dry-run] [--json]  # create the missing docs
kf feature-map check [repo] --json        # verify only docs/feature-map.md
```

## Checking

`kf docs-check [repo] [--nivel minimo|padrao|completo] [--json] [--changed BASE] [--hook] [--doc ID]` verifies the docs of a repo against the spec. It reads file names and the docs only, in 24-35 ms for 10 000 tracked files (release build, `--nivel completo`; budget 150 ms, about 5x margin; for reference `git ls-files` takes 10 ms and `find -type f` 30 ms on the same tree). An unknown flag is a usage error (rc 2); with `--hook` usage errors still exit 0 so a hook never blocks, and `--json` prints the report on stdout.

| Finding | Meaning |
|---|---|
| `missing` | a doc of the level is absent |
| `invalid` | a required section or column is absent, or the size limit is exceeded |
| `broken-link` | a relative link in a doc points nowhere |
| `drift` | `docs/feature-map.md` and the code modules disagree |
| `unmapped` | a code module is absent from the feature map |
| `pending` | a placeholder is left in a doc (always a warning) |

Exit code: 0 with no error findings, 1 with at least one error, 2 on a bad argument. `unmapped` and module `drift` are warnings at `padrao` and errors at `completo`; `pending` is always a warning. `--hook` always exits 0 and reports on stderr (and the JSON on stdout with `--json`). `--changed BASE` limits the check to docs touched since `BASE` and also reports module drift for source files changed since `BASE`, untracked ones included.

`--json` prints schema v1:

```json
{"v":1,"nivel":"padrao","project":"rust","changed":null,"errors":1,"warnings":0,
 "findings":[{"kind":"missing","severity":"error","doc":"docs/scope.md","line":0,
 "evidence":"file not found","suggestion":"create it with the scope generator"}]}
```

`project` is the detected kind. `kf feature-map check` is the same check limited to `docs/feature-map.md`.

## Configuration

`kaizen.config.json` accepts an optional `docs` object.

```json
{ "docs": { "nivel": "padrao", "lingua": "pt", "ignorar": ["diagrams"] } }
```

| Key | Default | Values |
|---|---|---|
| `nivel` | `padrao` | `minimo`, `padrao`, `completo` |
| `lingua` | `pt` | `pt`, `en` |
| `ignorar` | `[]` | doc ids to skip |

An invalid value stops with a one-line error naming the key (`kf config docs` exits 2).

## Routing: `kf docs-for` and `kf docs-profile`

`kf docs-for` returns `{path, lines, why, bytes}` per doc and never the content. `AGENTS.md` and `docs/scope.md` always come first (`why: always`), then the ranked entries until `--budget-bytes` is used (default 60000). Scores of one entry add up. Ranking is deterministic: score descending, then path ascending, then start line ascending. Overlapping or adjacent ranges of one file are merged and their bytes recomputed from the merged range.

| Match | Score |
|---|---|
| exact path given in `--paths` | 1000 |
| parent or child directory of a `--paths` entry | 900 |
| cited id (FR/NFR, ADR number) | 500 |
| module of a feature map row | 300 |
| glossary term | 150 |
| each plain word shared with the query | 10 |
| `development.md` when the query names a gate word | 20 |

`kf docs-profile` returns `gates`, `rules`, `out_of_scope`, `perfil` and `restricoes` from the sections defined in `docs-spec`. A repo without docs returns an empty list and `hint: kf docs-init` with rc 0.
