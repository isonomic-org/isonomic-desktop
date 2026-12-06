#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Publish one build: copy it from the private builds bucket to the release
# bucket, which the download address serves, and point a channel's signed
# update manifest at it. This is the only way a build becomes public, and it
# runs only after the release owner approves the run.
#
#   packaging/ci/publish.sh <build> [channel]
#
# <build> is the build's folder in the builds bucket, as the release run's
# summary names it: tags/0.9.0-225-0123456789ab. The channel is stable
# unless named.
#
# From the environment:
#   ISONOMIC_BUILDS_BUCKET         the private bucket every build goes to
#   ISONOMIC_RELEASE_BUCKET        the bucket the download address serves
#   ISONOMIC_UPDATE_SIGNING_KEY    an Ed25519 private key (PEM, or that in
#                                  base64), which signs the update manifest
#   ISONOMIC_RELEASE_DISTRIBUTION  optional: the distribution in front of the
#                                  release bucket, told to drop its copies
#   and the sign-in described in common.sh.
#
# In a workflow run it first asks whether the run's environment needs a
# reviewer, and refuses when it does not: without that rule anyone who can
# start the workflow could publish.
#
# What it writes to the release bucket:
#   releases/<version>-<build>-<commit>/<each file of the build>
#   updates/<channel>.json       what the newest build is and what it holds
#   updates/<channel>.json.sig   the Ed25519 signature of that file's bytes,
#                                in base64
# Every file is checked against its SHA-256 first, and the manifest carries
# those hashes, so the one signature covers every download. The manifest
# goes up after its signature; a reader that finds the two disagreeing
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

builds=${ISONOMIC_BUILDS_BUCKET:-}
release=${ISONOMIC_RELEASE_BUCKET:-}
[ -n "$builds" ] || fail "ISONOMIC_BUILDS_BUCKET is not set"
[ -n "$release" ] || fail "ISONOMIC_RELEASE_BUCKET is not set"
[ "$builds" != "$release" ] || fail "the builds bucket and the release bucket are the same bucket: builds must stay private"
[ -n "${ISONOMIC_UPDATE_SIGNING_KEY:-}" ] || fail "ISONOMIC_UPDATE_SIGNING_KEY is not set: an update manifest is never published unsigned"
echo "::add-mask::$builds"
echo "::add-mask::$release"

# Publishing needs the owner's approval, which the run's environment asks
# for. An environment without that rule approves everything.
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  [ -n "${ISONOMIC_ENVIRONMENT:-}" ] || fail "the publish job names no environment"
  rules=$(curl -sS --fail --config - << CONFIG || true
url = "$GITHUB_API_URL/repos/$GITHUB_REPOSITORY/environments/$ISONOMIC_ENVIRONMENT"
header = "Authorization: Bearer $GITHUB_TOKEN"
header = "Accept: application/vnd.github+json"
CONFIG
  )
  echo "$rules" | grep -q '"type": *"required_reviewers"' \
    || fail "the environment $ISONOMIC_ENVIRONMENT has no required reviewer (or could not be read), so nobody approved this run: add the release owner as its required reviewer"
fi

work=$(umask 077 && mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/isonomic-publish.XXXXXX")
trap 'rm -rf "$work"' EXIT
files=$work/files
mkdir "$files"

# The key is a file until the manifest is signed, and never an argument.
# It is checked first: a build is not fetched for a key that cannot sign.
key=$work/key.pem
case $ISONOMIC_UPDATE_SIGNING_KEY in
  -----BEGIN*) printf '%s\n' "$ISONOMIC_UPDATE_SIGNING_KEY" > "$key" ;;
  *) printf '%s' "$ISONOMIC_UPDATE_SIGNING_KEY" | base64 -d > "$key" 2> /dev/null || true ;;
esac
openssl pkey -in "$key" -pubout -out "$work/public.pem" 2> /dev/null \
  || fail "ISONOMIC_UPDATE_SIGNING_KEY is not a private key in PEM"
grep -q 'ED25519' <(openssl pkey -in "$key" -noout -text 2> /dev/null) \
  || fail "ISONOMIC_UPDATE_SIGNING_KEY is not an Ed25519 key"

store_login
aws s3 cp "s3://$builds/$build/" "$files" --recursive --only-show-errors

# Every manifest names a file; the file must be there and have the hash the
# manifest and the .sha256 beside it both give.
field() { sed -n "s/^ *\"$2\": *\"\\([^\"]*\\)\",*\$/\\1/p" "$1" | head -1; }
downloads=""
count=0
for manifest in "$files"/*.json; do
  [ -f "$manifest" ] || continue
  file=$(field "$manifest" file)
  hash=$(field "$manifest" sha256)
  name=$(basename "$manifest")
  [ -n "$file" ] && [ -n "$hash" ] || fail "$name names no file or no hash"
  [ "$(basename "$file")" = "$file" ] || fail "$name names a file outside the build"
  [ -f "$files/$file" ] || fail "$name names $file, which the build does not hold"
  [ "$(field "$manifest" version)" = "$version" ] && [ "$(field "$manifest" build)" = "$number" ] \
    || fail "$name is not version $version, build $number"
  actual=$(sha256sum "$files/$file" | cut -d' ' -f1)
  [ "$actual" = "$hash" ] || fail "$file has SHA-256 $actual and $name says $hash"
  [ "$(cut -d' ' -f1 "$files/$file.sha256" 2> /dev/null)" = "$hash" ] || fail "$file.sha256 is missing or differs from $name"
  downloads="$downloads${downloads:+,
}$(sed -e 's/^/    /' "$manifest")"
  count=$((count + 1))
done
[ "$count" -gt 0 ] || fail "the builds bucket holds no build at $build"

id=$version-$number-$commit
manifest=$work/$channel.json
cat > "$manifest" << JSON
{
  "name": "Isonomic",
  "channel": "$channel",
  "version": "$version",
  "build": "$number",
  "commit": "$commit",
  "published": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "path": "releases/$id/",
  "downloads": [
$downloads
  ]
}
JSON

openssl pkeyutl -sign -inkey "$key" -rawin -in "$manifest" -out "$work/signature" \
  || fail "the update manifest could not be signed"
rm -f "$key"
openssl pkeyutl -verify -pubin -inkey "$work/public.pem" -rawin -in "$manifest" -sigfile "$work/signature" > /dev/null \
  || fail "the signature does not verify against its own key"
openssl base64 -A -in "$work/signature" > "$manifest.sig"

aws s3 cp "$files" "s3://$release/releases/$id/" --recursive --only-show-errors \
  --cache-control "public, max-age=3600"
aws s3 cp "$manifest.sig" "s3://$release/updates/$channel.json.sig" --only-show-errors \
  --content-type text/plain --cache-control no-cache
aws s3 cp "$manifest" "s3://$release/updates/$channel.json" --only-show-errors \
  --content-type application/json --cache-control no-cache
if [ -n "${ISONOMIC_RELEASE_DISTRIBUTION:-}" ]; then
  aws cloudfront create-invalidation --distribution-id "$ISONOMIC_RELEASE_DISTRIBUTION" \
    --paths "/releases/$id/*" "/updates/$channel.json" "/updates/$channel.json.sig" > /dev/null
fi

{
  echo "Published $build on the $channel channel. In the release bucket:"
  for file in "$files"/*; do
    echo "- \`releases/$id/$(basename "$file")\`"
  done
  echo "- \`updates/$channel.json\`"
  echo "- \`updates/$channel.json.sig\`"
  echo
  echo "The update manifest verifies with this public key:"
  echo '```'
  cat "$work/public.pem"
  echo '```'
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
