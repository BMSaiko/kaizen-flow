# Performance lab

`kf perf` measures the read-only `kf` commands, ranks them by real usage and fails when one gets slower. It needs `hyperfine`.

## Commands

| Command | What it does | Exit 1 when |
|---|---|---|
| `kf perf scan [--out FILE]` | Times every case (3 warmups, 20 samples) and writes median, p25, p95, commit and load | - |
| `kf perf rank FILE` | Orders cases by median times the number of calls found in session transcripts | - |
| `kf perf verify --base BIN --new BIN` | Runs base, new, base and compares exit code, stdout and stderr byte by byte | any case differs or is unstable |
| `kf perf compare BASE NEW` | Compares two reports from the same machine | a case got slower |
| `kf perf guard [--save]` | Compares now against the baseline of this machine and reruns suspects once | a slowdown is confirmed |
| `kf perf schedule [--apply]` | Prints, or installs, a daily systemd user timer that runs `guard` | - |

## Rules

- Cases live in `perf/cases.json`. Each one must be read-only; `{repo}`, `{vault}`, `{sp}` and `{sp_file}` are filled at run time.
- `"guard": false` keeps a case out of the guard when its input only grows, such as transcripts.
- A slowdown is more than the largest of 25%, twice the spread between p25 and p75, and 2 ms.
- A gain counts only when it is at least 20% after subtracting that spread.
- The baseline is `~/.local/state/kf/perf/baseline-<host>.json`. Save it again with `--save` after an accepted change.
- `guard` skips when the 1 minute load is above a quarter of the CPUs (`--max-load`).
- The guard is local only. CI machines are too noisy for timing thresholds.
- Run one benchmark at a time, and never while something is compiling.
