#!/usr/bin/env bash
# Performance and battery smoke of the web build against a synthetic station.
#
#   scripts/run-perf-smoke.sh [--skip-build] [--bundle DIR] [--baseline FILE] [perf-smoke options]
#
# Builds the release web bundle (unless --skip-build or --bundle), then runs
# scripts/perf/perf-smoke.mjs with --check: every scenario (dashboard with live
# graphs, Telemetry charts, 2D map, 3D map with terrain and buildings, network
# topology, layout editor, System overview against the station and in the
# offline demo, Mission Live's programme in flight with its trajectory view,
# and the map tile pre-cache running behind the dashboard,
# Telemetry and the layout editor) is measured live, idle and hidden, and the
# counts are compared with scripts/perf/baseline.json (scenarios not in it
# yet: the idle and hidden ceilings). Exits 1 on a regression. Other options
# pass through (--scenarios a,b --seconds N --runs N --timers --mutations
# --trace --update-baseline --gate-time).
#
# After an intended change in cost, refresh the baseline with
#   scripts/run-perf-smoke.sh --skip-build --runs 2 --update-baseline
# and commit scripts/perf/baseline.json with the change.
#
# The perf-smoke CI job checks against --baseline scripts/perf/baseline-ci.json
# instead: the runner draws WebGL in software with its own Chrome, so GL-heavy
# windows differ from a developer machine. The ceilings are the same. Refresh
# it from the job's perf-smoke artifacts (perf-results.json) of a few runs:
#   gh run download RUN_ID -R OWNER/REPO -n perf-smoke -D ci-perf/RUN_ID
#   node scripts/perf/update-ci-baseline.mjs ci-perf
#
# Environment: PLAYWRIGHT_MODULE (path to playwright's index.mjs) and
# CHROME_BINARY (a Chrome/Chromium executable) are required. With
# CARGO_TARGET_DIR set the bundle is built and looked for there. Loopback only;
# no station, radio or hardware is contacted.
set -euo pipefail
ui=$(cd "$(dirname "$0")/.." && pwd)
build=1
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) build=0 ;;
    --bundle) build=0; args+=("$1" "$2"); shift ;;
    -h|--help) sed -n '2,27p' "$0"; exit 0 ;;
    *) args+=("$1") ;;
  esac
  shift
done
: "${PLAYWRIGHT_MODULE:?set PLAYWRIGHT_MODULE to the index.mjs of a Playwright install}"
: "${CHROME_BINARY:?set CHROME_BINARY to a Chrome or Chromium executable}"
export PLAYWRIGHT_MODULE CHROME_BINARY
cd "$ui"
if [ "$build" = 1 ]; then
  log=$(mktemp "${TMPDIR:-/tmp}/gs-perf-build.XXXXXX")
  echo "== Building the release web bundle (log: $log)"
  dx build --platform web --release > "$log" 2>&1 || { tail -20 "$log"; exit 1; }
fi
exec node scripts/perf/perf-smoke.mjs --check "${args[@]}"
