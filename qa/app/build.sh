#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the check build with its engine for this machine, and print the
# window program's path as the last line.
#
#   qa/app/build.sh
#
# Run from this repository's root, with the pinned checkouts beside it
# (packaging/ci/prepare.sh --engine). On a Mac it is the app bundle; on
# Linux a folder with the window, the engine and its services side by side,
# laid out as the download is.
set -euo pipefail

if [ "$(uname -s)" = Darwin ]; then
  cargo xtask bundle --host-only --check-build >&2
  echo "$PWD/dist/Isonomic.app/Contents/MacOS/isonomic-desktop"
  exit
fi

capsule=$PWD/../isonomic-capsule
host=$(rustc -vV | sed -n 's/^host: //p')
app=$PWD/dist/check-build
built() { echo "${CARGO_TARGET_DIR:-$1/target}/$2"; }
cargo build --profile check-build --package isonomic-desktop --features check-build >&2
(cd "$capsule" && cargo build --release --package isonomic-capsule \
  && cargo xtask fetch-sidecars "--target=$host") >&2
rm -rf "$app"
mkdir -p "$app/sidecars"
cp "$(built "$PWD" check-build/isonomic-desktop)" "$(built "$capsule" release/isonomic-capsule)" "$app/"
for tree in "$capsule"/sidecars/*-"$host"; do
  if [ -d "$tree" ]; then cp -a "$tree" "$app/sidecars/"; fi
done
echo "$app/isonomic-desktop"
