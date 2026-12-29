#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# One machine's desktop QA run, the same on Linux, macOS and Windows (bash).
#
#   ISONOMIC_QA_PACKAGES="shell xtask"   only these packages; "all" or empty: the workspace
#   run.sh <out dir>
#
# 1. The tests: cargo test, all features.
# 2. The UI checks: the onboarding and Settings screenshot tests, saved under
#    <out>/shots. They skip themselves where no headless renderer starts.
# 3. On a Mac with ISONOMIC_QA_MODELS set and the engine checked out next to
#    this repository: the app's own self-check. Otherwise it says why not.
#
# Writes <out>/status.md and one log per step. Exits non-zero when a step fails.
set -uo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."

pkgs=${ISONOMIC_QA_PACKAGES:-all}
if [ "$pkgs" = all ] || [ -z "$pkgs" ]; then
  sel=(--workspace)
else
  sel=()
  for p in $pkgs; do sel+=(-p "$p"); done
fi

status=0
rows=()
step() { # name, log file, command...
  local name=$1 log=$2
  shift 2
  local start=$SECONDS
  echo "::group::$name"
  "$@" 2>&1 | tee "$out/$log"
  local rc=${PIPESTATUS[0]}
  echo "::endgroup::"
  local took=$((SECONDS - start))
  if [ "$rc" -eq 0 ]; then
    rows+=("| $name | pass | ${took}s |")
  else
    rows+=("| $name | **fail** (exit $rc) | ${took}s |")
    status=1
  fi
}

step "tests (${pkgs})" tests.log cargo test "${sel[@]}" --all-features

if [ "$pkgs" = all ] || grep -qw -e shell -e desktop-ui <<< "$pkgs"; then
  mkdir -p "$out/shots/onboarding" "$out/shots/settings"
  export ONBOARDING_SHOTS="$out/shots/onboarding" ISONOMIC_SETTINGS_SHOTS="$out/shots/settings"
  step "UI checks: onboarding and Settings screenshots" shots.log \
    cargo test -p shell --all-features --test onboarding_shots --test settings_shots
  unset ONBOARDING_SHOTS ISONOMIC_SETTINGS_SHOTS
  n=$(find "$out/shots" -name '*.png' | wc -l | tr -d ' ')
  rows+=("| screenshots saved | $n | |")
fi

if [ "$(uname -s)" = Darwin ] && [ -n "${ISONOMIC_QA_MODELS:-}" ] && [ -d ../isonomic-capsule ]; then
  step "self-check (bundle, then the window drives itself)" self-check.log \
    bash -c 'cargo xtask bundle --host-only --check-build && cargo xtask self-check --full --models "$ISONOMIC_QA_MODELS"'
elif [ "$(uname -s)" = Darwin ]; then
  rows+=("| self-check | skipped: needs the engine checkout and ISONOMIC_QA_MODELS on this Mac | |")
fi

# Only a prepared Mac can opt in. Use the native helper and images for
# that machine, independent of the Desktop build's Cargo target directory.
if [ "$(uname -s)" = Darwin ] && [ -n "${ISONOMIC_QA_CELLS:-}" ] &&
   [ "${GITHUB_EVENT_NAME:-}" = workflow_dispatch ]; then
  arch=$(uname -m)
  step "macOS cell boot ($arch)" cell-boot.log bash -c '
    set -eu
    cd "$ISONOMIC_QA_CELLS"
    unset CARGO_TARGET_DIR
    cargo xtask smoke --backend macos --cellctl "$PWD/target/release/cellctl" \
      --cycles 1 --report "$1"
  ' cell-boot "$out/cell-boot-$arch.json"
fi

{
  echo "| Step | Result | Time |"
  echo "| --- | --- | --- |"
  printf '%s\n' "${rows[@]}"
} > "$out/status.md"
cat "$out/status.md"
exit "$status"
