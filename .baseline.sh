#!/usr/bin/env bash
cd /home/bms/Documents/code/code-wt/kaizen-flow-reestruturar || exit 1
OUT=.baseline-results.txt
: > "$OUT"
run() {
  local name="$1"; shift
  echo "=== GATE: $name ===" >> "$OUT"
  "$@" >> "$OUT" 2>&1
  echo "RC=$?" >> "$OUT"
  echo "--- done: $name" >> "$OUT"
}
echo "date: $(date -Is)" >> "$OUT"
echo "head: $(git rev-parse --short HEAD)" >> "$OUT"
echo "npm ci" >> "$OUT"
npm ci --no-audit --no-fund >> "$OUT" 2>&1
echo "npm ci RC=$?" >> "$OUT"
run "cargo test" cargo test --manifest-path rust/Cargo.toml
run "cargo clippy" cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
run "cargo fmt check" cargo fmt --manifest-path rust/Cargo.toml -- --check
run "npm test" npm test
run "eslint" npx eslint .
run "tsc" npx tsc -p .
run "corpus record" kf 1000x corpus record
echo "=== LOC per crate ===" >> "$OUT"
for d in rust/*/; do
  n=$(find "$d/src" -name '*.rs' 2>/dev/null | xargs wc -l 2>/dev/null | tail -1 | awk '{print $1}')
  echo "$d ${n:-0}" >> "$OUT"
done
echo "=== files >1500 LOC ===" >> "$OUT"
find rust -path '*/src/*.rs' | xargs wc -l 2>/dev/null | awk '$1>1500 && $2!="total" {print}' >> "$OUT"
echo "=== crate count ===" >> "$OUT"
ls rust/ | wc -l >> "$OUT"
echo "BASELINE_DONE" >> "$OUT"
