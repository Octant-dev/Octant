#!/usr/bin/env bash
# Octant's gate: the checks the Windows CI job runs, in its order, one line per step.
#
#   tools/gate.sh                        the full gate: run it once, on the final tree, before a report or merge
#   tools/gate.sh --quick [-p <crate>] [<test filter>]
#                                        while working: format, lint, and only the tests named
#
# Each step's output goes to target/gate/<step>.log; the terminal shows the step, its exit code and its time, the
# test totals and the names of failed tests. Exits non-zero when any step failed. Two gates never run in one tree:
# a second one stops at once.
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -u
cd "$(dirname "$0")/.." || exit 2

quick=false
package=()
filter=()
while [ $# -gt 0 ]; do
  case "$1" in
    --quick) quick=true ;;
    -p) shift; package+=(-p "$1") ;;
    *) filter+=("$1") ;;
  esac
  shift
done

logs=target/gate
mkdir -p "$logs"
if ! mkdir "$logs/lock" 2>/dev/null; then
  echo "gate: another gate is running in this tree ($logs/lock); wait for it" >&2
  exit 2
fi
trap 'rmdir "$logs/lock"' EXIT

failed=0
step() {
  local name="$1"; shift
  local start=$SECONDS
  "$@" > "$logs/$name.log" 2>&1
  local code=$?
  printf '%-8s exit %d  %4d s\n' "$name" "$code" $((SECONDS - start))
  [ "$code" -eq 0 ] || failed=1
}

started=$SECONDS
step fmt cargo fmt --all --check
step clippy cargo clippy --workspace --all-targets -- -D warnings
if $quick; then
  [ ${#package[@]} -gt 0 ] || package=(--workspace)
  step test cargo test "${package[@]}" --no-fail-fast -- "${filter[@]}"
else
  step test cargo test --workspace --no-fail-fast
  RUSTDOCFLAGS="-D warnings --html-in-header docs/rustdoc/mermaid.html --html-in-header docs/rustdoc/navigation.html" \
    step docs cargo docs
  # The core alone, without the optional features the workspace turns on (decision D1; CI's Linux job).
  step core cargo check -p octant-origin --lib
  # The fuzz targets are a workspace of their own, which nothing above compiles.
  RUSTFLAGS="--cfg fuzzing" step fuzz cargo check --manifest-path fuzz/Cargo.toml --bins
fi

grep -E '^test result' "$logs/test.log" | awk '{p += $4; f += $6; i += $8} END {printf "tests    %d passed, %d failed, %d ignored\n", p, f, i}'
grep -E '^test .* FAILED$' "$logs/test.log" | sed -E 's/^test (.*) \.\.\. FAILED$/  failed: \1/'
printf 'total    %d s\n' $((SECONDS - started))
if $quick; then
  echo "quick check only: run tools/gate.sh before the report"
fi
exit "$failed"
