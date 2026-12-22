# Usage and cost

`kaizen usage` reads Claude Code transcripts (`~/.claude/projects`) and Codex sessions (`~/.codex/sessions`) and prints totals by day, model, session and 5 h window. `kaizen report` writes the weekly version to `reports/usage/YYYY-WNN.md`. Only metrics are read and written, never conversation content.

Cost is the equivalent at API prices, a relative measure and not what a subscription charges. Prices are bundled with the `kf` binary (`rust/kf-usage/prices.json`, Claude models); **add the OpenAI/GPT models you use** there, or point to your own file with `--prices` or the `prices` config key. Lookup uses the longest matching model prefix. A model with no price shows cost `n/a` and a warning; it never fails. Internal `<synthetic>` Claude entries are ignored.

Prices file format:

```json
{ "models": { "gpt-5": { "in": 1.25, "out": 10.0 } } }
```

Values are USD per million tokens (optional `cache_read` defaults to `in`, `cache_write` to 1.25 × `in`). Check the provider's current price list; the numbers above are an example only.

Examples: see the usage rows in [use cases](use-cases.md) (`--days`, `--since`, `--source`, `--top`, `--codex-root`, `report --print`, `report --out`).

Known limit: the Codex parser follows the rollout format (`event_msg` / `token_count`, `last_token_usage`) and is tested with synthetic fixtures; if your Codex version logs usage differently, open an issue with an anonymised sample.

## Queue budget (`orcamento`)

```json
{"orcamento": {"spUsd": 10, "diaUsd": 50, "falhasSeguidas": 3}}
```

Legacy configuration contract. The key had **no consumer**: the autonomous queue and its brake (`core/scripts/kf_orcamento.py`) were removed in [ADR 0010](adr/0010-remover-factory-orquestracao.md), and the parse was removed afterwards (SP `kaizenflow-remover-deadcode-2026-12-15`, item J1). Unknown keys in `kaizen.config.json` are ignored, so an old config carrying `orcamento` still loads unchanged.

Ceilings as they were read, for any future consumer: `spUsd` — cost of the SP that just closed (from `sp-metricas`, when available); `diaUsd` — API-equivalent cost of today's Claude Code transcripts (`kf usage`); `falhasSeguidas` — consecutive SPs that did not reach Done. Each ceiling is optional (`spUsd`, `diaUsd` > 0; `falhasSeguidas` integer >= 1, default 3).

- Metrics only (tokens and USD), never conversation content.

## Cost per story (`kf sp-metricas`)

Only usage numbers and story slugs are read from the Claude transcripts (`~/.claude/projects`, or `KF_CLAUDE_PROJECTS`); no conversation content is stored. Each response counts for the last story named by the user or by a tool call in that session; tool results and lines naming several stories are ignored, and responses before the first mention count for the first story. The value is an API-equivalent estimate. `n/d` means no transcript named the story. Subagent, Codex and pi transcripts are not counted.

`gates_tentativas` counts gate runs until the first green (`gates_verde: sim`). Stories closed before this existed stay `n/d`.
