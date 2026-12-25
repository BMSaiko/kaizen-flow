# Scope

## In

- The kf workflow tooling as neutral tools and commands any harness or human can call: SP lifecycle, the michi cycle, gates, docs standard, usage analysis (metrics only).
- One Rust binary (`kf`), Linux first, distributed as prebuilt GitHub release binaries.
- Parallel work through worktrees and an external pane tool (herdr), not an in-house terminal layer.
- Agent-first command output (rc, `--json`), with human-readable text on the same commands.

## Out

- Harness adapters and any dependency on one harness's hooks.
- The Node layer (init, doctor, demo, adapters).
- In-house terminal and pane orchestration.
- Graphical UI or dashboards.
- Model training or model benchmarking (`kf eval` measures the workflow and its skills, not the model).
- Personal vault content (study, fitness, amata).
- Windows as a first-class target (best effort until decided).

## Exit criteria

- Any harness can run the full SP cycle using only `kf` tools: the null-harness proof is green.
- Adapters, Node layer and own pane orchestration are removed; dead crates, commands and skills are removed after the read-only audit.
- Gates are validated by mutation or fault injection; `sp-loop` has e2e tests, fuzzing and a daily canary.
- README metrics are recomputed with data up to date, with the method stated.
- Privacy is enforced by a test that fails if conversation content is read.
- v1.0 is tagged by the maintainer after neutro-harness and the pruning program.
