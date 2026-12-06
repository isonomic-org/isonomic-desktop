#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The desktop QA workflow's plan: whether to run, which packages, and on
# which machines. Prints the job outputs (run, packages, hosted, machines,
# prefix) on standard output and one summary line on standard error.
#
#   ISONOMIC_QA_EVENT       schedule, workflow_dispatch or pull_request
#   ISONOMIC_QA_PR          the pull request's number
#   ISONOMIC_QA_SAME_REPO   true when the pull request comes from this repository
#   ISONOMIC_QA_PACKAGES    by hand: the packages named, default all
#   ISONOMIC_QA_HOSTED      by hand: true adds GitHub's Linux and Windows machines
#
# A pull request never gets GitHub's own machines: the repository is private
# and they use paid Actions minutes. It runs on registered machines only.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
plan() { python3 -I "$here/plan.py" "$@"; }

run=true packages=all
machines=$(plan machines)
hosted=()
case ${ISONOMIC_QA_EVENT:-} in
  pull_request)
    [ "${ISONOMIC_QA_SAME_REPO:-}" = true ] || run=false
    pull=repos/$GITHUB_REPOSITORY/pulls/$ISONOMIC_QA_PR
    # Every page of the changed files, not only the first hundred.
    files=$(gh api --paginate "$pull/files?per_page=100" --jq '.[].filename')
    total=$(gh api "$pull" --jq '.changed_files')
    listed=$(grep -c . <<< "$files" || true)
    if [ "$listed" -lt "$total" ]; then
      # The list stops at a fixed number of files; past it, test everything.
      echo "listed $listed of $total changed files: testing the workspace on every machine" >&2
    else
      packages=$(plan changed <<< "$files")
      [ -n "$packages" ] || run=false
      # A change to the QA set-up proves itself on every registered machine.
      if ! grep -qE '^(qa/ci/|\.github/workflows/desktop-qa\.yml|\.github/actions/siblings/)' <<< "$files"; then
        machines=$(plan machines --pr)
      fi
    fi
    ;;
  *)
    [ "${ISONOMIC_QA_EVENT:-}" != workflow_dispatch ] || packages=${ISONOMIC_QA_PACKAGES:-all}
    # Nightly or by hand, GitHub's own machine stands in for an OS with no
    # registered machine; by hand, "hosted" adds both.
    if [ "${ISONOMIC_QA_HOSTED:-}" = true ] || ! grep -q '"os": "linux"' <<< "$machines"; then
      hosted+=('"ubuntu-latest"')
    fi
    if [ "${ISONOMIC_QA_HOSTED:-}" = true ] || ! grep -q '"os": "windows"' <<< "$machines"; then
      hosted+=('"windows-latest"')
    fi
    ;;
esac
hosted_json="[$(IFS=,; echo "${hosted[*]-}")]"
echo "run=$run"
echo "packages=$packages"
echo "hosted=$hosted_json"
echo "machines=$machines"
echo "prefix=$(date -u +%F)/${GITHUB_RUN_ID:-0}-${GITHUB_RUN_ATTEMPT:-1}"
echo "run=$run packages=$packages hosted=$hosted_json machines=$machines" >&2
