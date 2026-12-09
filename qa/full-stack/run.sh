#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The window against the whole real stack, suite by suite, each in the
# foreground under its own time limit. The models suite is run again
# until every catalogue model has a verdict (each run picks up where the
# last stopped). How to run it: the README, "Test against the real engine".
#
#   ISONOMIC_QA_ENGINE=<engine binary> ISONOMIC_QA_BUNDLE=<services dir> \
#     qa/full-stack/run.sh [suite ...]
#
# Suites, in order: services onboarding models memory connectors.
# ISONOMIC_QA_OUT (default /tmp/isonomic-qa) holds the shared Capsule and
# results.jsonl; summary.md is written there at the end.
set -euo pipefail

: "${ISONOMIC_QA_ENGINE:?name the engine binary}"
: "${ISONOMIC_QA_BUNDLE:?name the directory of its services}"
export ISONOMIC_QA_OUT="${ISONOMIC_QA_OUT:-/tmp/isonomic-qa}"
LIMIT="${ISONOMIC_QA_LIMIT:-1800}"
ROUNDS="${ISONOMIC_QA_ROUNDS:-20}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
mkdir -p "$ISONOMIC_QA_OUT"

suites=("$@")
[ ${#suites[@]} -gt 0 ] || suites=(services onboarding models memory connectors)

run_suite() {
  local name="$1" status=0
  echo "== $name (limit ${LIMIT} s)"
  (cd "$root" && timeout "$LIMIT" env -u DISPLAY -u WAYLAND_DISPLAY \
    cargo test -p shell --test full_stack -- --exact "$name" --nocapture --test-threads 1) \
    >>"$ISONOMIC_QA_OUT/$name.log" 2>&1 || status=$?
  echo "   exit $status (log: $ISONOMIC_QA_OUT/$name.log)"
  return 0
}

models_left() {
  python3 -I "$here/summary.py" --left "$ISONOMIC_QA_OUT/results.jsonl" "$ISONOMIC_QA_OUT/catalogue.txt"
}

for name in "${suites[@]}"; do
  case "$name" in
    models)
      for _ in $(seq "$ROUNDS"); do
        run_suite models
        [ "$(models_left)" = "0" ] && break
      done
      ;;
    *) run_suite "$name" ;;
  esac
done

python3 -I "$here/summary.py" "$ISONOMIC_QA_OUT/results.jsonl" >"$ISONOMIC_QA_OUT/summary.md"
echo "summary: $ISONOMIC_QA_OUT/summary.md"
