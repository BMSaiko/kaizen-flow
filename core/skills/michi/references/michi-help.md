# michi — Help e skills suplementares

## michi — full project workflow

## Help

If the user instruction is exactly `help`, `--help`, `-h`, or `?`, **stop
here and reply with the Usage block below — do NOT start the workflow.**

```
/michi [--auto] [<idea>|<SP>]        # full flow; <SP> with `modo: auto|manual` decides without asking
/michi help | --help | -h | ?        # this help
/michi skip <phase>                  # skip a phase (grill, reflect, auditar, review; never gates)
/michi go to DA                      # jump to implementation with the current plan
```

Phases: **dr → grill → dp → da → gates → auditar → review → docs → ship → report → reflect → commit** (DR before grill: read the repo first so grill questions are informed).
Each phase is a stop point — the user can `/stop` after any step
and resume with another `/michi …`. See `## Quick reference` below.

### Supplemental analysis skills

The following skills complement the michi flow and can be invoked at
specific phases:

- **`swot`** — In Phase 2 (Grill), to map the current
situation when the project involves a system, process, or capability
that needs improvement.

These are optional enhancements — michi works without them, but they
sharpen the output when the situation warrants it.

---
