# michi — Help e skills suplementares

## michi — full project workflow

## Help

If the user instruction is exactly `help`, `--help`, `-h`, or `?`, **stop
here and reply with the Usage block below — do NOT start the workflow.**

```
/michi [--auto] [<idea>|<SP>]        # full flow; <SP> with `modo: manual` runs interactively; default is auto
/michi help | --help | -h | ?        # this help
/michi skip <phase>                  # skip a phase (any but the gates)
/michi go to DA                      # jump to implementation with the current plan
```

Phases: **entender → plano → fazer → verificar → ship**. Only `fazer`, `verificar` and `ship` are mandatory; the SP lists its cuts in `## Cortes`.
The user can `/stop` after any step and resume with another `/michi …`.

### Supplemental analysis skills

The following skills complement the michi flow and can be invoked at
specific phases:

- **`brainstorm` §SWOT** — In `entender`, to map the current
situation when the project involves a system, process, or capability
that needs improvement.

These are optional enhancements — michi works without them, but they
sharpen the output when the situation warrants it.

---
