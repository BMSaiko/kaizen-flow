# Metrics after the prune — v1 (2026-12-21)

Recalculated public metrics for kaizen-flow, with declared sources, formulas and limits. Replaces the unmethodized README claims (380 SPs / 761 commits / $409.78 / $1.08 per SP). Before/after comparison only: no control group.

## Method

**Sources (all local, metadata only — no transcript content):**

| Source | Path / command | What it gives |
|---|---|---|
| Claude Code transcripts | `kf usage` (scans `~/.claude/projects`, ~1.2 GB) | requests, sessions, output/cache tokens, API-equivalent cost, 5 h windows |
| SP journals | `kf sp-tempos --json` (reads `~/.local/share/kaizen-flow/estado/*.journal.jsonl`, 70 journals) | minutes per phase, step counts |
| SP folders | `ls ~/.local/share/kaizen-flow/sps/*/Done` | closed SP count per project |
| Git history | `git log --oneline --since=2026-10-22 \| wc -l` (kaizen-flow repo) | commit count |

**Filters:** transcripts window = 2026-11-20 to 2026-12-21 (first/last request in local transcripts; earlier SPs have no transcript coverage). Done SPs = all projects, counted on 2026-12-21. Commits = 2026-10-22 onward (repo start).

**Formulas:**

- tokens/SP = total output tokens ÷ Done SP count
- first-pass gate rate = SPs whose `gates` phase recorded exactly one `inicio` and one `fim` ÷ SPs with any `gates` journal record
- time/SP = total journal minutes ÷ journals with records
- interventions/SP = recorded BMS-decision events (`grill`/`review` phase `inicio` events) ÷ journals (lower bound)
- post-close regressions = not derivable from any current source

**Limits (read before quoting any number):**

1. **Window mismatch.** Transcript cost covers 2026-11-20 → 2026-12-21; Done-SP count covers all time. Per-SP cost/tokens are therefore upper-bound-ish mixes, not clean ratios.
2. **Journal coverage is 70 of 404 SPs** (17%). Gate first-pass rate and time/interventions per SP are partial; SPs without journals count as unknown, not as failures.
3. **No control group.** The prune changed the product; before/after differences cannot be attributed causally.
4. **API-equivalent cost, not invoice cost.** Real spend is quota (5 h windows); `kf-rapido`/`kf-qualidade` have no price entry (n/a).
5. **No post-close regression tracking** exists yet; the metric is declared, not measured.

## Reproduce

```sh
kf usage                                    # stdout report; ~2 min over ~1.2 GB of transcripts
kf sp-tempos --json                         # phase minutes from journals
for d in ~/.local/share/kaizen-flow/sps/*/; do ls "$d/Done" 2>/dev/null | wc -l; done \
  | awk '{s+=$1} END {print s}'             # Done SP count (404)
git log --oneline --since=2026-10-22 | wc -l   # commits (871)
```

## Metrics

### Volume (window 2026-11-20 → 2026-12-21)

| Quantity | Value |
|---|---|
| Requests | 45,214 |
| Sessions | 1,294 |
| Output tokens | ~20.0M (17.5M sonnet + 2.1M opus + 388K haiku) |
| Cache-read tokens | ~3,442M |
| API-equivalent cost | $826.70 |

### 1. Tokens and cost per SP

| Metric | Value | Formula |
|---|---|---|
| Done SPs (all projects) | 404 (273 kaizen-flow) | folder count |
| Output tokens per SP | ~49.5K | 20.0M ÷ 404 |
| API-equivalent cost per SP | ~$2.05 | $826.70 ÷ 404 |
| Quota: 5 h windows (2026-12-16 → 21, only windowed stretch in log) | 12 windows, $140.87 total, ~$11.74 avg | `kf usage` windows section |

Caveat: window mismatch (limit 1). The old README figure ($1.08/SP) came from a different window (2026-10-15 → 2026-11-02) and is not comparable line-by-line.

### 2. First-pass gate rate

| Metric | Value |
|---|---|
| SPs with `gates` journal record | 9 of 404 (2%) |
| Passed on first attempt (1 `inicio`, 1 `fim`) | 4 |
| First-pass rate (recorded subset) | 44% |
| Unknown (no journal) | 395 |

Caveat: partial coverage (limit 2); the 44% describes 9 SPs, not the fleet.

### 3. Time and human interventions per SP

| Metric | Value |
|---|---|
| Journals with records | 70 |
| Total recorded phase time | 530 min |
| Time per SP (recorded subset) | ~7.6 min |
| Median `da` step | 3.1 min |
| Recorded BMS-decision events (grill 12, review 24) | 36 across 14 SPs |
| Interventions per SP (lower bound, recorded subset) | ~0.5 |

Caveat: lower bound only; journals log agent-side steps, not every human touch.

### 4. Post-close regressions

| Metric | Value |
|---|---|
| Regressions after close | no data |

Reason: no source tracks post-close events (journals stop at `fecho`/`commit`; no issue tracker wired). Declared per plan risk mitigation.

## Before/after (no control group)

| Claim | Old README (2026-10-15 → 2026-11-02) | This report (2026-11-20 → 2026-12-21) |
|---|---|---|
| SPs closed | 380 | 404 (all time) |
| Commits | 761 | 871 (since 2026-10-22) |
| API-equivalent cost | $409.78 | $826.70 |
| Cost per SP | $1.08 | ~$2.05 (window mismatch) |

The prune (removal SPs) landed inside the new window; differences above are descriptive, not causal.