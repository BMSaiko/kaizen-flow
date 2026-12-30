# Privacy audit (F1 baseline)

`kf privacy-audit .` baseline before extracting the neutral core: 50 hits.

| pattern | hits | where | resolved in |
|---|---|---|---|
| heimdall | 29 | `template/` skills (super-prompt, michi refs, dp, da, grill-me), `sp-list.py`, tests | F2 (neutral core), F3 (configurable SP root) |
| bruno | 12 | `template/` skills and `test_sp_*.py` fixtures | F2, F3 |
| windows-user-path | 9 | `test_sp_*.py`, michi refs | F3 (tests use temp dirs) |

The copyright line in `LICENSE` is intentionally excluded. `kf privacy-audit` must report 0 hits before publishing (F6, also in CI).

## Per-repo exclusions

Repos may declare false-positive paths in `kaizen.config.json`:

```json
{ "privacy": { "exclude": ["__tests__", "docs/mockups/**", "package-lock.json"] } }
```

Patterns are root-relative globs: `*` does not cross `/`, `**` does, and a pattern excludes that path and everything under it. `token` and `private-key` hits are never excluded. Generated dirs (`.git`, `node_modules`, `target`, `coverage`, `.next`) and binary files are always skipped.
