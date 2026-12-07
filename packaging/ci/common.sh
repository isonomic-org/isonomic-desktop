# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Shared by the scripts in this folder, which read it with `.`.

fail() { # message: for the run's log and its summary page, then stop
  echo "::error::$1" >&2
  exit 1
}

# The workspace version in ./Cargo.toml.
workspace_version() {
  awk '
    { sub(/\r$/, "") }
    /^\[/ { inside = ($0 == "[workspace.package]") }
    inside && /^version[ \t]*=/ { gsub(/[^0-9A-Za-z.+-]/, "", $3); print $3; exit }
  ' Cargo.toml
}

# The key one build's files are kept under, in the private store:
#   <kind>/<version>-<build>-<first twelve of the commit>
# ISONOMIC_BUILD_KIND is nightly (the main branch), tags or branches.
build_key() {
  local kind=${ISONOMIC_BUILD_KIND:-branches} version build
  case $kind in
    nightly | tags | branches) ;;
    *) fail "ISONOMIC_BUILD_KIND is \"$kind\": it is nightly, tags or branches" ;;
  esac
  version=$(workspace_version)
  [ -n "$version" ] || fail "Cargo.toml names no workspace version"
  build=${ISONOMIC_BUILD_NUMBER:-$(git rev-list --count HEAD)}
  echo "$kind/$version-$build-$(git rev-parse --short=12 HEAD)"
}

# Where builds are kept is set up outside this repository, as one step:
# desktop-release/store.sh in the folder ISONOMIC_STORE_STEPS, or, when that
# is not set, in the repository ISONOMIC_STORE_REPO (owner/name), read with
# the key ISONOMIC_STORE_KEY at ISONOMIC_STORE_REF (its newest commit unless
# named). The scripts here ask it for:
#
#   check builds|release       can this run reach that store?
#   put <folder> <key>         the folder's files into the private store
#   get <key> <folder>         one build's files out of the private store
#   release <folder> <key>     the folder's files into the release store
#   point <file> <key> <type>  one file into the release store that readers
#                              must always get fresh
#   refresh <path>...          the distribution drops its copies of these
#
# Without the step a run stops: a build is never left with nowhere to go.
store_step=""

# The host's keys as it publishes them, written down here rather than asked
# of the network at run time, so the step and its key go only to that host.
github_host_keys=(
  "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
  "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg="
)

store_ready() {
  [ -z "$store_step" ] || return 0
  local dir=${ISONOMIC_STORE_STEPS:-}
  if [ -z "$dir" ]; then
    local repo=${ISONOMIC_STORE_REPO:-} ref=${ISONOMIC_STORE_REF:-HEAD} temp
    [ -n "$repo" ] && [ -n "${ISONOMIC_STORE_KEY:-}" ] \
      || fail "no storage step is set up, so this build would go nowhere: set ISONOMIC_STORE_REPO (a variable) and ISONOMIC_STORE_KEY (a secret)"
    [[ $repo =~ ^[A-Za-z0-9][A-Za-z0-9_.-]*/[A-Za-z0-9_.-]+$ ]] || fail "ISONOMIC_STORE_REPO is not owner/name"
    [[ $ref =~ ^[A-Za-z0-9][A-Za-z0-9_./-]*$ ]] || fail "ISONOMIC_STORE_REF is not a branch, a tag or a commit"
    temp=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/isonomic-store
    dir=$temp/steps
    if [ ! -d "$dir/.git" ]; then
      rm -rf "$temp"
      (
        umask 077
        mkdir -p "$temp" \
          && printf '%s\n' "${github_host_keys[@]/#/github.com }" > "$temp/known_hosts" \
          && printf '%s\n' "$ISONOMIC_STORE_KEY" > "$temp/key" \
          && git init -q "$dir" \
          && git -C "$dir" remote add origin "git@github.com:$repo.git" \
          && GIT_SSH_COMMAND="ssh -i '$temp/key' -o IdentitiesOnly=yes -o UserKnownHostsFile='$temp/known_hosts' -o StrictHostKeyChecking=yes" \
            git -C "$dir" fetch -q --depth 1 origin "$ref" \
          && git -C "$dir" checkout -q --detach FETCH_HEAD
      ) || { rm -rf "$temp"; fail "the storage step could not be fetched from ISONOMIC_STORE_REPO with ISONOMIC_STORE_KEY"; }
      rm -f "$temp/key"
    fi
  fi
  [ -f "$dir/desktop-release/store.sh" ] || fail "the storage step is not there: desktop-release/store.sh is missing"
  store_step=$dir/desktop-release/store.sh
}

store() {
  store_ready
  # The step is given what it asks for and none of this repository's keys
  # or tokens.
  env -u ISONOMIC_STORE_KEY -u ISONOMIC_UPDATE_SIGNING_KEY -u ISONOMIC_RUN_TOKEN -u GITHUB_TOKEN \
    bash "$store_step" "$@"
}
