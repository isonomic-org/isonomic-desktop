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
# - With --engine: isonomic-capsule at CAPSULE_REF, and isonomic-account
#   (in the folder isonomic-id, the path the engine's manifest names) and
#   isonomic-inference at the commits the engine pins. The engine builds
#   against the same SDK checkout, so its SDK pin must equal this one.
#
# Every repository is public, so the checkouts need no key.
#
# The script never deletes a sibling folder: see fetch below.
set -euo pipefail
. "$(dirname "$0")/common.sh"

engine=false
for arg in "$@"; do
  case $arg in
    --engine) engine=true ;;
    *) echo "usage: packaging/ci/prepare.sh [--engine]" >&2; exit 2 ;;
  esac
done

[ -f SDK_REF ] && [ -f Cargo.toml ] || { echo "run this from the repository's root" >&2; exit 2; }

version=$(workspace_version)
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

# A sibling folder that already exists is never deleted. It is moved to the
# pinned commit where it stands, and only when that is safe:
# - in a workflow run, when it lies in the run's own work folder, which holds
#   nothing but the checkouts jobs made. The commit it stands at is checked
#   against the one this script recorded first: any other commit (another
#   job's checkout, or a commit somebody made there) is given a name under
#   refs/isonomic/kept before the move, so no commit is ever lost. Changed
#   and new files are dropped; ignored files (the services the engine
#   fetched or built) stay, so the next build starts warm.
# - anywhere else, when this script made the checkout and nothing was done
#   in it since: it records the commit it checked out in the checkout's
#   .git, and HEAD must still be that commit, with no branch, tag or stash,
#   no change and no new file.
# A folder already at the pinned commit is kept as it is. Any other folder
# is somebody's work: the script stops and touches nothing.
mark=isonomic-release-checkout

in_run_folder() {
  [ "${GITHUB_ACTIONS:-}" = true ] && [ -n "${GITHUB_WORKSPACE:-}" ] \
    && [ "$(cd .. && pwd -P)" = "$(cd "$GITHUB_WORKSPACE" && pwd -P)" ]
}

head_of() { git -C "$1" rev-parse -q --verify 'HEAD^{commit}' 2> /dev/null || true; }

recorded() { # folder: the commit this script checked out there, if any
  if [ -f "$1/.git/$mark" ]; then tr -d '[:space:]' < "$1/.git/$mark"; fi
}

keep() { # folder: name a commit this script did not check out
  local was
  was=$(head_of "$1")
  if [ -n "$was" ] && [ "$was" != "$(recorded "$1")" ]; then
    git -C "$1" update-ref "refs/isonomic/kept/$was" "$was"
    echo "$1 stood at ${was:0:12}, which this script did not check out: kept as refs/isonomic/kept/$was"
  fi
}

untouched() { # folder: made here, still at the recorded commit (none,
  # when its first fetch failed), nothing added
  [ -f "$1/.git/$mark" ] \
    && [ "$(recorded "$1")" = "$(head_of "$1")" ] \
    && [ -z "$(git -C "$1" for-each-ref)" ] \
    && [ -z "$(git -C "$1" status --porcelain)" ]
}

move_to() { # folder, repository, commit, then checkout's extra arguments
  local dir=$1 repo=$2 commit=$3
  shift 3
  git -C "$dir" remote remove origin 2> /dev/null || true
  git -C "$dir" remote add origin "https://github.com/isonomic-org/$repo.git"
  git -C "$dir" fetch -q --depth 1 origin "$commit"
  git -C "$dir" checkout -q "$@" --detach FETCH_HEAD
  git -C "$dir" rev-parse HEAD > "$dir/.git/$mark"
}

refuse() { # folder, why
  echo "::error::$1 $2: move it away or check out the pinned commit there. Nothing was removed." >&2
  exit 1
}

fetch() { # repository, commit, folder (the repository's name when left out)
  local dir=../${3:-$1} was
  if [ -L "$dir" ]; then
    refuse "$dir" "is a link, not a checkout"
  elif [ ! -e "$dir" ]; then
    git init -q "$dir"
    # Ours from the start, so a fetch that fails can be tried again.
    : > "$dir/.git/$mark"
    move_to "$dir" "$1" "$2"
  elif in_run_folder; then
    [ -d "$dir" ] || refuse "$dir" "is not a folder"
    was=""
    if [ -d "$dir/.git" ]; then was=$(head_of "$dir"); else git init -q "$dir"; fi
    if [ "$was" = "$2" ]; then
      git -C "$dir" checkout -q --force --detach "$2"
      echo "$2" > "$dir/.git/$mark"
    else
      keep "$dir"
      move_to "$dir" "$1" "$2" --force
    fi
    # Not -x: what the checkout ignores is the engine's fetched services.
    git -C "$dir" clean -q -f -d
  elif [ ! -d "$dir/.git" ]; then
    refuse "$dir" "exists and is not a checkout"
  elif [ "$(head_of "$dir")" = "$2" ]; then
    echo "$1 kept: already at ${2:0:12}"
    return
  elif untouched "$dir"; then
    was=$(head_of "$dir")
    move_to "$dir" "$1" "$2"
    echo "$1 moved from ${was:0:12}"
  else
    refuse "$dir" "is not at the pinned commit $2 and is not a checkout this script made and left alone"
  fi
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
  fetch isonomic-account "$(pin ../isonomic-capsule/ID_REF)" isonomic-id
  fetch isonomic-inference "$(pin ../isonomic-capsule/INFERENCE_REF)"
fi
