#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the check build with its engine for this machine, and print the
# window program's path as the last line.
#
#   qa/app/build.sh [--test-version]
#
# With --test-version it is Isonomic Test, with the stand-in sign-in service.
#
# Run from this repository's root, with the pinned checkouts beside it
# (packaging/ci/prepare.sh --engine). On a Mac it is the app bundle; on
# Linux a folder with the window, the engine and its services side by side,
# laid out as the download is.
set -euo pipefail

test_version=false
case "${1:-}" in
  '') ;;
  --test-version) test_version=true ;;
  *) echo "usage: qa/app/build.sh [--test-version]" >&2; exit 2 ;;
esac

if [ "$(uname -s)" = Darwin ]; then
  name=Isonomic
  if $test_version; then name="Isonomic Test"; fi
  cargo xtask bundle --host-only --check-build "$@" >&2
  echo "$PWD/dist/$name.app/Contents/MacOS/isonomic-desktop"
  exit
fi

capsule=$PWD/../isonomic-capsule
host=$(rustc -vV | sed -n 's/^host: //p')
app=$PWD/dist/check-build
features=check-build engine_features=()
if $test_version; then
  app=$PWD/dist/test-version features=check-build,test-sign-in
  engine_features=(--features test-sign-in)
fi
built() { echo "${CARGO_TARGET_DIR:-$1/target}/$2"; }
cargo build --profile check-build --package isonomic-desktop --features "$features" >&2
(cd "$capsule" && cargo build --release --package isonomic-capsule "${engine_features[@]}" \
  && cargo xtask fetch-sidecars "--target=$host") >&2
rm -rf "$app"
mkdir -p "$app/sidecars"
cp "$(built "$PWD" check-build/isonomic-desktop)" "$(built "$capsule" release/isonomic-capsule)" "$app/"
if $test_version; then
  id=$PWD/../isonomic-id
  (cd "$id" && cargo build --release --package email-login-test) >&2
  cp "$(built "$id" release/email-login-test)" "$app/"
fi
for tree in "$capsule"/sidecars/*-"$host"; do
  if [ -d "$tree" ]; then cp -a "$tree" "$app/sidecars/"; fi
done
echo "$app/isonomic-desktop"
