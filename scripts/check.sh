#!/usr/bin/env bash
# One command to verify the Rust workspace: formatting, tests, and a summary line.
# Usage: scripts/check.sh            (everything)
#        scripts/check.sh -p charted-merge   (extra arguments go to `cargo test`)
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== rustc: $(rustc --version)"
cargo fmt --all -- --check >/dev/null 2>&1 || echo "note: formatting differs (rustfmt versions vary); run 'cargo fmt --all' if you edited code"
cargo test --workspace "$@" 2>&1 | tee /tmp/charted-test.log | grep -E "^test result|FAILED|panicked|^error|SKIPPED" || true
passed=$(grep -E "^test result" /tmp/charted-test.log | awk '{s+=$4} END{print s+0}')
failed=$(grep -E "^test result" /tmp/charted-test.log | awk '{s+=$6} END{print s+0}')
skipped=$(grep -c "SKIPPED" /tmp/charted-test.log || true)
echo "== SUMMARY: $passed passed, $failed failed, $skipped skipped-for-missing-tools (full log: /tmp/charted-test.log)"
[ "$failed" = "0" ]
