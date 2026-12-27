#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The Mac release job's signing certificate: a keychain of one run only.
#
#   packaging/ci/mac-keychain.sh add      before the build
#   packaging/ci/mac-keychain.sh remove   after it, whatever happened
#
# add reads, from the environment:
#   ISONOMIC_SIGN_P12, ISONOMIC_SIGN_P12_PASSWORD
#                           the Developer ID Application certificate and key
#                           (base64) and its password
#   ISONOMIC_NOTARY_KEY, ISONOMIC_NOTARY_KEY_ID, ISONOMIC_NOTARY_ISSUER
#                           a notary API key (the .p8 file, base64), its id
#                           and its issuer; all three, or no notarization
#   ISONOMIC_ENGINE_PROFILE_DATA
#                           the engine's Developer ID provisioning profile
#                           (base64), which lets it keep the account's key in
#                           the Secure Enclave; signing stops without it
# and writes for the later steps (GITHUB_OUTPUT, GITHUB_ENV):
#   keychain=<path>         once a keychain exists, so remove can run
#   flag=--sign             once the certificate is in it
#   ISONOMIC_NOTARY_PROFILE, ISONOMIC_NOTARY_KEYCHAIN   once the key is stored
#   ISONOMIC_ENGINE_PROFILE the profile's file, once written
# With no certificate it does nothing, and the app stays ad-hoc signed.
#
# No password is ever a command's argument: the keychain commands are read
# by `security -i` from its input, and the notary key is a file.
set -euo pipefail

temp=${RUNNER_TEMP:?RUNNER_TEMP is not set}
keychain=$temp/isonomic-release.keychain-db
before=$temp/keychains.before

# The account's own keychains, as they were before this run added one.
earlier() {
  list=()
  local line
  while IFS= read -r line; do
    if [ -n "$line" ]; then list+=("$line"); fi
  done < "$before"
}

add() {
  if [ -z "${ISONOMIC_SIGN_P12:-}" ]; then
    echo "No ISONOMIC_SIGN_P12 secret: the app stays ad-hoc signed."
    return
  fi
  umask 077
  case ${ISONOMIC_SIGN_P12_PASSWORD:-} in
    *'"'* | *\\* | *$'\n'*)
      echo "::error::ISONOMIC_SIGN_P12_PASSWORD holds a double quote, a backslash or a line break, which the keychain import cannot be given safely: export the certificate with another password" >&2
      exit 1 ;;
  esac
  # The certificate lives in a keychain of this run only, put in front of
  # the account's own keychains and removed at the end.
  local password
  password=$(openssl rand -hex 24)
  security list-keychains -d user | sed -e 's/^ *"//' -e 's/"$//' > "$before"
  echo "keychain=$keychain" >> "$GITHUB_OUTPUT"
  printf '%s' "$ISONOMIC_SIGN_P12" | base64 --decode > "$temp/sign.p12"
  security -i > /dev/null << COMMANDS || true
create-keychain -p "$password" "$keychain"
set-keychain-settings -lut 21600 "$keychain"
unlock-keychain -p "$password" "$keychain"
import "$temp/sign.p12" -P "${ISONOMIC_SIGN_P12_PASSWORD:-}" -A -t cert -f pkcs12 -k "$keychain"
set-key-partition-list -S apple-tool:,apple: -k "$password" "$keychain"
COMMANDS
  rm -f "$temp/sign.p12"
  # `security -i` does not say whether its commands worked, so ask.
  if ! security find-identity -v -p codesigning "$keychain" | grep -q "Developer ID Application"; then
    echo "::error::the certificate in ISONOMIC_SIGN_P12 could not be put in the run's keychain, or is not a Developer ID Application certificate" >&2
    exit 1
  fi
  earlier
  security list-keychains -d user -s "$keychain" ${list[@]+"${list[@]}"}
  echo "flag=--sign" >> "$GITHUB_OUTPUT"
  if [ -n "${ISONOMIC_ENGINE_PROFILE_DATA:-}" ]; then
    printf '%s' "$ISONOMIC_ENGINE_PROFILE_DATA" | base64 --decode > "$temp/engine.provisionprofile"
    echo "ISONOMIC_ENGINE_PROFILE=$temp/engine.provisionprofile" >> "$GITHUB_ENV"
  else
    echo "::warning::no ISONOMIC_ENGINE_PROFILE_DATA secret: signing stops, the engine needs its profile"
  fi
  if [ -n "${ISONOMIC_NOTARY_KEY:-}" ] && [ -n "${ISONOMIC_NOTARY_KEY_ID:-}" ] && [ -n "${ISONOMIC_NOTARY_ISSUER:-}" ]; then
    printf '%s' "$ISONOMIC_NOTARY_KEY" | base64 --decode > "$temp/notary.p8"
    # The key id and the issuer are names, not secrets.
    xcrun notarytool store-credentials isonomic-release --key "$temp/notary.p8" \
      --key-id "$ISONOMIC_NOTARY_KEY_ID" --issuer "$ISONOMIC_NOTARY_ISSUER" --keychain "$keychain"
    rm -f "$temp/notary.p8"
    echo "ISONOMIC_NOTARY_PROFILE=isonomic-release" >> "$GITHUB_ENV"
    echo "ISONOMIC_NOTARY_KEYCHAIN=$keychain" >> "$GITHUB_ENV"
  else
    echo "No notary secrets: the disk image is signed and not notarized."
  fi
}

remove() {
  rm -f "$temp/sign.p12" "$temp/notary.p8" "$temp/engine.provisionprofile"
  [ -f "$before" ] || return 0
  earlier
  security list-keychains -d user -s ${list[@]+"${list[@]}"}
  security delete-keychain "$keychain" || true
  rm -f "$before"
}

case ${1:-} in
  add) add ;;
  remove) remove ;;
  *) echo "usage: packaging/ci/mac-keychain.sh add|remove" >&2; exit 2 ;;
esac
