#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every build goes to the private builds bucket, and nowhere else. Nothing
# here is public: a build reaches people only when it is published
# (packaging/ci/publish.sh).
#
#   packaging/ci/upload.sh --check   before the build: can this run upload?
#   packaging/ci/upload.sh           after it: upload dist/release
#
# Run from this repository's root. The files land in
#
#   s3://$ISONOMIC_BUILDS_BUCKET/<kind>/<version>-<build>-<commit>/
#
# where <kind> is ISONOMIC_BUILD_KIND: nightly for the main branch, tags for
# a tag, branches for anything else. Every machine of one run uploads into
# the same folder. The sign-in is described in common.sh.
#
# The bucket's name is kept out of the log; the keys are printed.
set -euo pipefail
. "$(dirname "$0")/common.sh"

check=false
case ${1:-} in
  --check) check=true ;;
  "") ;;
  *) echo "usage: packaging/ci/upload.sh [--check]" >&2; exit 2 ;;
esac
[ -f SDK_REF ] && [ -f Cargo.toml ] || { echo "run this from the repository's root" >&2; exit 2; }

bucket=${ISONOMIC_BUILDS_BUCKET:-}
[ -n "$bucket" ] || fail "ISONOMIC_BUILDS_BUCKET is not set, so this build would go nowhere: set it (a secret or a variable) to the private builds bucket's name"
echo "::add-mask::$bucket"
key=$(build_key)
store_login

if [ "$check" = true ]; then
  echo "this build goes to the private builds bucket, under $key/"
  exit 0
fi

out=dist/release
[ -n "$(ls -A "$out" 2> /dev/null)" ] || fail "$out is empty: nothing was built"
aws s3 cp "$out" "s3://$bucket/$key/" --recursive --only-show-errors

{
  echo "Uploaded to the private builds bucket:"
  for file in "$out"/*; do
    echo "- \`$key/$(basename "$file")\`"
  done
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
