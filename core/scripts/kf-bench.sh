#!/usr/bin/env bash
set -euo pipefail

mode="${1:-run}"
runs="${KF_BENCH_RUNS:-30}"
warmup="${KF_BENCH_WARMUP:-5}"
bin="${KF_BIN:-kf}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
baseline="${KF_BENCH_BASELINE:-$here/kf-bench-baseline.json}"
threshold="${KF_BENCH_THRESHOLD:-1.10}"
out="$(mktemp)"
trap 'rm -f "$out"' EXIT

hyperfine -N --warmup "$warmup" --runs "$runs" \
  --export-json "$out" \
  "/bin/true" "$bin version" "$bin help" "$bin sp-list" >/dev/null

current="$(jq -c --argjson names '["/bin/true", "kf version", "kf help", "kf sp-list"]' '[.results | to_entries[] | .key as $i | .value | {command: $names[$i], median_ms: (.summary.time_wall_clock.median * 1000), min_ms: (.summary.time_wall_clock.min * 1000)}]' "$out")"

case "$mode" in
  run)
    echo "$current" | jq -r '.[] | "\(.command)\t\(.median_ms * 100 | round / 100) ms"'
    ;;
  save)
    echo "$current" | jq '.' > "$baseline"
    echo "saved $baseline"
    ;;
  check)
    status=0
    missing="$(jq -r --slurpfile b "$baseline" '.[].command | select(. as $c | $b[0] | any(.command == $c) | not)' <<<"$current")"
    if [ -n "$missing" ]; then
      while IFS= read -r cmd; do
        echo "$cmd: no baseline in $baseline; run kf-bench.sh save" >&2
      done <<<"$missing"
      status=1
    fi
    while IFS=$'\t' read -r cmd base now; do
      verdict="$(jq -n --argjson b "$base" --argjson n "$now" --argjson t "$threshold" 'if $n > $b * $t then "FAIL" else "ok" end' -r)"
      printf '%s\t%.2f -> %.2f ms\t%s\n' "$cmd" "$base" "$now" "$verdict"
      [ "$verdict" = "ok" ] || status=1
    done < <(jq -r --slurpfile b "$baseline" '.[] as $c | ($b[0][] | select(.command == $c.command)) as $o | [$c.command, $o.min_ms, $c.min_ms] | @tsv' <<<"$current")
    exit "$status"
    ;;
  *)
    echo "usage: kf-bench.sh [run|save|check]" >&2
    exit 2
    ;;
esac
