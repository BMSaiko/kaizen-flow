# reflect — template (fase e final)

> Use this at the end of every michi cycle, **after Report, before
> commit-suggest**. Reflect classifies each gap and routes it:
> quickfix/crítico applies now; everything else becomes a backlog SP.
> This file is the recipe — copy, fill, classify, route.

## Reflect por fase (2026-10-20)

No fim de **cada fase**, antes do handoff. Três linhas, só sobre essa fase:

```
Reflect <fase>: correu mal: <1 frase> · patch: <1 frase> · onde: <ficheiro>
Reflect <fase>: sem patch
```

- O patch é aplicado já ao ficheiro da fase e entra no CHANGELOG (sem commit).
- Custo: ≤3 linhas e 1 `Edit` por fase; sem `Read` extra além do ficheiro a editar.
- O reflect final (Phase 7) consolida só gaps transversais e padrões repetidos; não repete linhas de fase.

## When to skip

- User said `/michi skip reflect` → skip.
- The cycle was trivial (single-line fix, no friction, no surprises) →
  still run Reflect, but keep it to 2 lines: "Nothing to evolve." Done.

## The four questions

Answer each in **one line** (≤120 chars). Friction is anything that
slowed the cycle, not only errors.

```
1. What slowed this cycle?
2. How did I work around it?
3. Where should that workaround live next time?
4. Is the same friction likely in other cycles? (yes/no/maybe)
```

## Classification (replaces the old A/B/C paths)

Classify **each gap** from the consolidated evidence:

- **Crítico** — breaks gates (tests/CI red), risks losing work or
  security, or the same gap repeated in ≥2 Done SPs.
- **Quickfix** — ≤1 file, no new tests, applicable in a single `Edit`.
- **Ambíguo** — none of the above, or the boundary is doubtful.

## Routing (no closing question)

### Quickfix or crítico → apply now

Apply the patch directly to the file: one `Edit`, a CHANGELOG entry,
and a line in the SP's `## Reflect`. No extra question — same rule in
manual and auto mode.

Format:

```
APPLIED (quickfix|crítico):
File:    <file patched>
Change:  <one-line before → after>
Why:     <the cycle's friction, in one sentence>
Log:     CHANGELOG entry + `## Reflect` line in the origin SP
```

### Any other gap → backlog SP only

Use when the gap is **ambíguo**, needs more than one file, needs new
tests, touches scripts/code, or is a new-skill idea (a new skill is
never a quickfix). One improvement = one SP; if it exists, add the
occurrence to it.

Format:

```
BACKLOG (SP):
Project: improvement-backlog
Command: kf sp-new --project improvement-backlog --slug <gap> --priority P3
Context: <one-line gap> [YYYY-MM-DD] <origin SP> <why-now>
```

Apply:

```python
# Grep improvement-backlog/sp/ first; if an SP for the gap exists,
# Edit its Context (add date + origin SP). Otherwise kf sp-new creates
# it in sp/TODO; fill Context/Objective with Edit.
```

A new helper skill (the old Path B) goes to backlog like any other
gap; it only graduates when the gap appears in ≥3 Done SPs (in the
vault, `sb reflect-gaps` lists them; the list is a candidate, not a
decision).

> **ponytail:** the helper skill is almost always smaller than you
> think. If it would be >100 lines, it's a `references/` file under
> michi, not a new skill.

## Hard rules

- **Never** close Reflect with a question ("Apply which?"). Classification
  + routing is the protocol: quickfix/crítico applies now, everything
  else becomes an `improvement-backlog` SP.
- **Never** invent new classifications. If a gap fits none of
  crítico/quickfix, it is ambíguo → backlog.
- **Never** auto-create skills. New-skill ideas are backlog SPs.
- **Never** modify the report to hide friction. The report is the data
  Reflect operates on. Sanitised reports produce sanitised evolution.
- **Never** skip Reflect because michi is being run from a cron or a
  delegate. Reflect runs at the *calling* agent's level — subagents do
  not own michi, the orchestrator does.

## Worked example (from real cycle: 2026-09-02 michi self-evolution)

```
1. What slowed this cycle?
   DR phase listed too many `node_modules/` paths in vault scan output.
2. How did I work around it?
   I filtered the rglob results by `node_modules` exclusion inline.
3. Where should that workaround live next time?
   Add a pitfall in SI's gap-scanner SKILL.md.
4. Likely elsewhere? maybe.

Classification: ambíguo (fix lives in another skill, first occurrence).

BACKLOG (SP):
Project: improvement-backlog
Command: kf sp-new --project improvement-backlog --slug si-scanner-sem-node-modules --priority P3
Context: SI gap scanner excludes node_modules by default [2026-09-02] michi self-evolution DR over-reported false positives
```