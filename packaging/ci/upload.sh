#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every build goes to the private store, and nowhere else. Nothing here is
# public: a build reaches people only when it is published
# (packaging/ci/publish.sh).
#
#   packaging/ci/upload.sh --check   before the build: can this run upload?
#   packaging/ci/upload.sh           after it: upload dist/release
#
# Run from this repository's root. The files land under the key
#
#   <kind>/<version>-<build>-<commit>/
#
# where <kind> is ISONOMIC_BUILD_KIND: nightly for the main branch, tags for
# a tag, branches for anything else. Every machine of one run uploads under
# the same key. The store itself is reached through the storage step
# described in common.sh.
set -euo pipefail
. "$(dirname "$0")/common.sh"

check=false
case ${1:-} in
  --check) check=true ;;
  "") ;;
  *) echo "usage: packaging/ci/upload.sh [--check]" >&2; exit 2 ;;
esac
[ -f SDK_REF ] && [ -f Cargo.toml ] || { echo "run this from the repository's root" >&2; exit 2; }

key=$(build_key)
store check builds || fail "this run cannot reach the private store, so the build would go nowhere"

if [ "$check" = true ]; then
  echo "this build goes to the private store, under $key/"
  exit 0
fi

out=dist/release
[ -n "$(ls -A "$out" 2> /dev/null)" ] || fail "$out is empty: nothing was built"
store put "$out" "$key" || fail "the build could not be put in the private store"

{
  echo "In the private store:"
  for file in "$out"/*; do
    echo "- \`$key/$(basename "$file")\`"
  done
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
