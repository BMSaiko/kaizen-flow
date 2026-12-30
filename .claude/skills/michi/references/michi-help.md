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

Phases: **preparar, fazer, fechar**. Only `fazer` and `fechar` are mandatory; the SP answers `requisitos:`, `eliminado:` and `simplificado:` in `## Cortes`.
The user can `/stop` after any step and resume with another `/michi …`.

---
