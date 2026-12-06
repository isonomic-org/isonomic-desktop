#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Get a release job ready: say what is being built, and check out every
# repository the build needs next to this one, at its pinned commit.
#
#   packaging/ci/prepare.sh [--engine]
#
# Run from this repository's root.
#
# - The version is the workspace version. On a tag the tag must be "v" and
#   that version, so a download never carries another number than its tag.
# - The build number is this commit's count, the same on every machine, and
#   is exported as ISONOMIC_BUILD_NUMBER for the later steps.
# - isonomic-sdk at SDK_REF, isonomic-ui at UI_REF (the SDK's when this
#   repository has none) and isonomic-chat at CHAT_REF.
# - With --engine: isonomic-capsule at CAPSULE_REF, and isonomic-id and
#   isonomic-inference at the commits the engine pins. The engine builds
#   against the same SDK checkout, so its SDK pin must equal this one.
#
# Every repository is public, so the checkouts need no key and nothing is
# written to the machine's own git or SSH settings.
#
# Outside a workflow run the script never removes a sibling folder it did
# not make itself: see fetch below.
set -euo pipefail

engine=false
for arg in "$@"; do
  case $arg in
    --engine) engine=true ;;
    *) echo "usage: packaging/ci/prepare.sh [--engine]" >&2; exit 2 ;;
  esac
done

[ -f SDK_REF ] && [ -f Cargo.toml ] || { echo "run this from the repository's root" >&2; exit 2; }

version=$(awk '
  { sub(/\r$/, "") }
  /^\[/ { inside = ($0 == "[workspace.package]") }
  inside && /^version[ \t]*=/ { gsub(/[^0-9A-Za-z.+-]/, "", $3); print $3; exit }
' Cargo.toml)
[ -n "$version" ] || { echo "Cargo.toml names no workspace version" >&2; exit 1; }

if [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "${GITHUB_REF_NAME:-}" != "v$version" ]; then
  echo "::error::the tag is $GITHUB_REF_NAME and the workspace version is $version: tag v$version, or move the version first"
  exit 1
fi

build=$(git rev-list --count HEAD)
if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
  echo "::error::this checkout is shallow, so the build number ($build) would be wrong: check out with the full history"
  exit 1
fi
echo "version $version, build $build, commit $(git rev-parse --short=12 HEAD)"
if [ -n "${GITHUB_ENV:-}" ]; then
  echo "ISONOMIC_BUILD_NUMBER=$build" >> "$GITHUB_ENV"
fi

pin() { tr -d '[:space:]' < "$1"; }

# A sibling folder that already exists is replaced only when it is safe to:
# - in a workflow run, when it lies in the run's own work folder, which holds
#   nothing but the checkouts jobs made;
# - anywhere else, when this script made it (it leaves a mark in the
#   checkout's .git) and nothing in it was changed since.
# A folder already at the pinned commit is kept as it is. Any other folder
# is somebody's work: the script stops and touches nothing.
mark=isonomic-release-checkout

in_run_folder() {
  [ "${GITHUB_ACTIONS:-}" = true ] && [ -n "${GITHUB_WORKSPACE:-}" ] \
    && [ "$(cd .. && pwd -P)" = "$(cd "$GITHUB_WORKSPACE" && pwd -P)" ]
}

untouched() { # folder: made here, no local branch, no change, no new file
  [ -f "$1/.git/$mark" ] \
    && [ -z "$(git -C "$1" for-each-ref refs/heads refs/stash)" ] \
    && [ -z "$(git -C "$1" status --porcelain)" ]
}

fetch() { # repository, commit
  local dir=../$1
  if [ -e "$dir" ] || [ -L "$dir" ]; then
    if in_run_folder || { [ ! -L "$dir" ] && untouched "$dir"; }; then
      rm -rf "$dir"
    elif [ "$(git -C "$dir" rev-parse HEAD 2> /dev/null)" = "$2" ]; then
      echo "$1 kept: already at ${2:0:12}"
      return
    else
      echo "::error::$dir exists, is not at the pinned commit $2 and is not a checkout this script made (or was changed since): move it away or check out the pin there. Nothing was removed."
      exit 1
    fi
  fi
  git init -q "$dir"
  git -C "$dir" remote add origin "https://github.com/isonomic-org/$1.git"
  git -C "$dir" fetch -q --depth 1 origin "$2"
  git -C "$dir" checkout -q --detach FETCH_HEAD
  : > "$dir/.git/$mark"
  echo "$1 at $(git -C "$dir" rev-parse --short=12 HEAD)"
}

fetch isonomic-sdk "$(pin SDK_REF)"
ui_ref=UI_REF
[ -f "$ui_ref" ] || ui_ref=../isonomic-sdk/UI_REF
fetch isonomic-ui "$(pin "$ui_ref")"
fetch isonomic-chat "$(pin CHAT_REF)"

if [ "$engine" = true ]; then
  fetch isonomic-capsule "$(pin CAPSULE_REF)"
  if [ "$(pin ../isonomic-capsule/SDK_REF)" != "$(pin SDK_REF)" ]; then
    echo "::error::the engine at CAPSULE_REF pins SDK $(pin ../isonomic-capsule/SDK_REF) and this repository pins $(pin SDK_REF): one SDK checkout serves both, so move one pin"
    exit 1
  fi
  fetch isonomic-id "$(pin ../isonomic-capsule/ID_REF)"
  fetch isonomic-inference "$(pin ../isonomic-capsule/INFERENCE_REF)"
fi
