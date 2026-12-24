#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Publish one build: copy it from the private store to the release store,
# which the download address serves, and point a channel's signed update
# manifest at it. This is the only way a build becomes public, and it runs
# only after the release owner approves the run.
#
#   packaging/ci/publish.sh <build> [channel]
#
# <build> is the build's key in the private store, as the release run's
# summary names it: tags/0.9.0-225-0123456789ab. The channel is stable
# unless named.
#
# From the environment:
#   ISONOMIC_UPDATE_SIGNING_KEY    an Ed25519 private key (PEM, or that in
#                                  base64), which signs the update manifest
#   and the storage step described in common.sh.
#
# In a workflow run it first asks whether the run's environment
# (ISONOMIC_ENVIRONMENT, read with ISONOMIC_RUN_TOKEN) needs a reviewer, and
# refuses when it does not: without that rule anyone who can start the
# workflow could publish.
#
# What it writes to the release store:
#   releases/<version>-<build>-<commit>/<each download, its .sha256 and
#                                its manifest>
#   updates/<channel>.json       the update feed a window reads: what the
#                                newest build is and, under "releases",
#                                each download's manifest with its system
#                                and its path on this server
#   updates/<channel>.json.sig   the Ed25519 signature of that file's bytes,
#                                in hex
# Only what a manifest names is published, and only after it is checked
# against its SHA-256: any other file in the build stays private. A download
# whose app would not read this channel's manifest or trust this key is
# refused, since it could never update itself, and so is a Mac download that
# is not signed and notarized. The update
# manifest carries those hashes, so the one signature covers every download.
# It goes up after its signature; a reader that finds the two disagreeing
# reads both again.
set -euo pipefail
. "$(dirname "$0")/common.sh"

build=${1:-}
channel=${2:-stable}
if ! [[ $build =~ ^(nightly|tags|branches)/([0-9A-Za-z.+-]+)-([0-9]+)-([0-9a-f]{12})$ ]]; then
  echo "usage: packaging/ci/publish.sh <kind>/<version>-<build>-<commit> [channel]" >&2
  exit 2
fi
version=${BASH_REMATCH[2]} number=${BASH_REMATCH[3]} commit=${BASH_REMATCH[4]}
[[ $channel =~ ^[a-z][a-z0-9-]*$ ]] || { echo "the channel is lower-case letters, digits and dashes" >&2; exit 2; }

[ -n "${ISONOMIC_UPDATE_SIGNING_KEY:-}" ] || fail "ISONOMIC_UPDATE_SIGNING_KEY is not set: an update manifest is never published unsigned"

# Publishing needs the owner's approval, which the run's environment asks
# for. An environment without that rule approves everything.
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  [ -n "${ISONOMIC_ENVIRONMENT:-}" ] || fail "the publish job names no environment"
  rules=$(curl -sS --fail --config - << CONFIG || true
url = "$GITHUB_API_URL/repos/$GITHUB_REPOSITORY/environments/$ISONOMIC_ENVIRONMENT"
header = "Authorization: Bearer ${ISONOMIC_RUN_TOKEN:-}"
header = "Accept: application/vnd.github+json"
CONFIG
  )
  echo "$rules" | grep -q '"type": *"required_reviewers"' \
    || fail "the environment $ISONOMIC_ENVIRONMENT has no required reviewer (or could not be read), so nobody approved this run: add the release owner as its required reviewer"
fi

work=$(umask 077 && mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/isonomic-publish.XXXXXX")
trap 'rm -rf "$work"' EXIT
files=$work/files
checked=$work/checked
mkdir "$files" "$checked"

# The key is checked first: a build is not fetched for a key that cannot
# sign. It is never an argument, and it is a file only while the manifest is
# signed, after the storage step has done all its reading.
case $ISONOMIC_UPDATE_SIGNING_KEY in
  -----BEGIN*) signing_key=$ISONOMIC_UPDATE_SIGNING_KEY ;;
  *) signing_key=$(printf '%s' "$ISONOMIC_UPDATE_SIGNING_KEY" | base64 -d 2> /dev/null || true) ;;
esac
unset ISONOMIC_UPDATE_SIGNING_KEY ISONOMIC_RUN_TOKEN
printf '%s\n' "$signing_key" | openssl pkey -pubout -out "$work/public.pem" 2> /dev/null \
  || fail "ISONOMIC_UPDATE_SIGNING_KEY is not a private key in PEM"
grep -q 'ED25519' <(printf '%s\n' "$signing_key" | openssl pkey -noout -text 2> /dev/null) \
  || fail "ISONOMIC_UPDATE_SIGNING_KEY is not an Ed25519 key"
# The raw 32-byte public key in hex, the form a release compiles in: the
# last 32 bytes of the key's DER.
public_hex=$(openssl pkey -pubin -in "$work/public.pem" -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n')
[ ${#public_hex} -eq 64 ] || fail "the public key could not be read"

store check release || fail "this run cannot reach the release store"
store get "$build" "$files" || fail "the build $build could not be read from the private store"

# Every manifest names a file; the file must be there and have the hash the
# manifest and the .sha256 beside it both give. What passes is set aside,
# and only that is published.
field() { sed -n "s/^ *\"$2\": *\"\\([^\"]*\\)\",*\$/\\1/p" "$1" | head -1; }
id=$version-$number-$commit
entries=$work/entries.json
: > "$entries"
count=0
for manifest in "$files"/*.json; do
  [ -f "$manifest" ] || continue
  # The test version signs in with test accounts, and is another app.
  [ "$(field "$manifest" name)" = Isonomic ] || fail "$(basename "$manifest") is not Isonomic's"
  file=$(field "$manifest" file)
  hash=$(field "$manifest" sha256)
  name=$(basename "$manifest")
  [ -n "$file" ] && [ -n "$hash" ] || fail "$name names no file or no hash"
  [ "$(basename "$file")" = "$file" ] || fail "$name names a file outside the build"
  [ -f "$files/$file" ] && [ ! -L "$files/$file" ] || fail "$name names $file, which the build does not hold"
  [ "$(field "$manifest" version)" = "$version" ] && [ "$(field "$manifest" build)" = "$number" ] \
    || fail "$name is not version $version, build $number"
  actual=$(sha256sum "$files/$file" | cut -d' ' -f1)
  [ "$actual" = "$hash" ] || fail "$file has SHA-256 $actual and $name says $hash"
  [ "$(cat "$files/$file.sha256" 2> /dev/null)" = "$hash  $file" ] || fail "$file.sha256 is missing or differs from $name"
  [ "$(field "$manifest" update_key)" = "$public_hex" ] \
    || fail "$name was built with another update key or none, so it would never take an update signed with this one: build it with ISONOMIC_UPDATE_KEY=$public_hex"
  [[ $(field "$manifest" update_url) =~ ^https://[^/]+/updates/$channel\.json$ ]] \
    || fail "$name was not built to read the $channel channel: build it with ISONOMIC_UPDATE_URL=https://<download address>/updates/$channel.json"
  jq -e '(has("minimum_macos") | not) or (.signed == "developer-id" and .notarized == true)' "$manifest" > /dev/null \
    || fail "$name is a Mac download that is not signed and notarized, so macOS would stop it"
  [ ! -e "$checked/$file" ] || fail "$name names $file, which another manifest names too"
  mv "$files/$file" "$files/$file.sha256" "$manifest" "$checked/"
  # The feed entry a window reads: the manifest, with where the download
  # is on this server and, for the Mac's (the one with a minimum system),
  # its system.
  jq -c --arg url "/releases/$id/$file" '
    if has("os") then . elif has("minimum_macos") then . + {os: "macos"}
    else error("names no system") end | . + {url: $url}' "$checked/$name" >> "$entries" \
    || fail "$name is not a manifest a window can read"
  count=$((count + 1))
done
[ "$count" -gt 0 ] || fail "the private store holds no build at $build"
# What no manifest names was never checked, so it is not published.
left=()
for file in "$files"/* "$files"/.[!.]*; do
  if [ -e "$file" ] || [ -L "$file" ]; then left+=("$(basename "$file")"); fi
done

manifest=$work/$channel.json
jq -s --arg channel "$channel" --arg version "$version" --arg build "$number" \
  --arg commit "$commit" --arg published "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg path "releases/$id/" '{
    feed: 1, name: "Isonomic", channel: $channel, version: $version,
    build: $build, commit: $commit, published: $published, path: $path,
    releases: .
  }' "$entries" > "$manifest" || fail "the update manifest could not be written"

key=$work/key.pem
(umask 077 && printf '%s\n' "$signing_key" > "$key")
unset signing_key
openssl pkeyutl -sign -inkey "$key" -rawin -in "$manifest" -out "$work/signature" \
  || fail "the update manifest could not be signed"
rm -f "$key"
openssl pkeyutl -verify -pubin -inkey "$work/public.pem" -rawin -in "$manifest" -sigfile "$work/signature" > /dev/null \
  || fail "the signature does not verify against its own key"
# Hex, as a window reads it.
{ od -An -v -tx1 "$work/signature" | tr -d ' \n'; echo; } > "$manifest.sig"

store release "$checked" "releases/$id" || fail "the build could not be put in the release store"
store point "$manifest.sig" "updates/$channel.json.sig" text/plain \
  && store point "$manifest" "updates/$channel.json" application/json \
  || fail "the update manifest could not be put in the release store"
store refresh "/releases/$id/*" "/updates/$channel.json" "/updates/$channel.json.sig" \
  || fail "the distribution could not be told what changed"

{
  echo "Published $build on the $channel channel. In the release store:"
  for file in "$checked"/*; do
    echo "- \`releases/$id/$(basename "$file")\`"
  done
  echo "- \`updates/$channel.json\`"
  echo "- \`updates/$channel.json.sig\`"
  if [ "${#left[@]}" -gt 0 ]; then
    echo
    echo "Not published, because no manifest names them:"
    for file in "${left[@]}"; do
      echo "- \`$file\`"
    done
  fi
  echo
  echo "The update manifest verifies with this public key:"
  echo '```'
  cat "$work/public.pem"
  echo '```'
  echo "A release reads it with \`ISONOMIC_UPDATE_KEY=$public_hex\`."
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
