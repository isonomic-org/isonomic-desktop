#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The desktop QA workflow's plan: whether to run, which packages, and on
# which machines. Prints the job outputs (run, packages, hosted, machines,
# prefix) on standard output and one summary line on standard error.
#
#   ISONOMIC_QA_EVENT       schedule or workflow_dispatch
#   ISONOMIC_QA_PACKAGES    by hand: package names, "all" (the default), or
#                           "changed" for the packages this branch changed
#   ISONOMIC_QA_BASE        the branch "changed" compares with, default main
#   ISONOMIC_QA_HOSTED      by hand: true adds GitHub's Linux and Windows machines
#   ISONOMIC_QA_MACHINES    the machines to run on, as plan.py reads them
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
plan() { python3 -I "$here/plan.py" "$@"; }

run=true packages=all
machines=$(plan machines)
[ "${ISONOMIC_QA_EVENT:-}" != workflow_dispatch ] || packages=${ISONOMIC_QA_PACKAGES:-all}
if [ "$packages" = changed ]; then
  base=origin/${ISONOMIC_QA_BASE:-main}
  files=$(git -C "$here" diff --name-only "$base...HEAD")
  packages=$(plan changed <<< "$files")
  if [ -z "$packages" ]; then
    run=false packages=none
  fi
fi
# The names reach other steps' commands: package names only, whatever
# they came from.
names='^[A-Za-z0-9_-]+( [A-Za-z0-9_-]+)*$'
if [[ ! $packages =~ $names ]]; then
  echo "not a list of package names: $packages" >&2
  exit 2
fi
# GitHub's own machine stands in for a system with no machine listed; by
# hand, "hosted" adds both.
hosted=()
if [ "${ISONOMIC_QA_HOSTED:-}" = true ] || ! grep -q '"os": "linux"' <<< "$machines"; then
  hosted+=('"ubuntu-latest"')
fi
if [ "${ISONOMIC_QA_HOSTED:-}" = true ] || ! grep -q '"os": "windows"' <<< "$machines"; then
  hosted+=('"windows-latest"')
fi
hosted_json="[$(IFS=,; echo "${hosted[*]-}")]"
echo "run=$run"
echo "packages=$packages"
echo "hosted=$hosted_json"
echo "machines=$machines"
echo "prefix=$(date -u +%F)/${GITHUB_RUN_ID:-0}-${GITHUB_RUN_ATTEMPT:-1}"
echo "run=$run packages=$packages hosted=$hosted_json machines=$machines" >&2
