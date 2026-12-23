#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The release workflow's plan: whether this run builds, what kind of build
# it is, and on which machines. Prints the job outputs (run, kind, mac,
# machines) on standard output and one summary line on standard error.
#
#   ISONOMIC_RELEASE_EVENT     schedule, workflow_dispatch or push
#   ISONOMIC_RELEASE_REF_TYPE  branch or tag
#   ISONOMIC_RELEASE_REF_NAME  the branch's or the tag's name
#   ISONOMIC_NIGHTLY           true switches the nightly on
#   ISONOMIC_RELEASE_LINUX     by hand: true adds the Linux downloads
#   ISONOMIC_RELEASE_WINDOWS   by hand: true adds the Windows download
#   ISONOMIC_MAC_MACHINE       registered (or unset): the registered Mac;
#                              hosted: a fresh Mac of GitHub's
#
# - run: a nightly builds only once it is switched on; every other start
#   builds.
# - kind: nightly for the main branch, tags for a tag, branches for anything
#   else. It is the first part of the build's key in the private store.
# - mac: the labels of the machine that builds the Mac download.
# - machines: for each other download its name, its machine's labels, and
#   what prepare.sh is given. A run by hand builds the Mac download, and the
#   others only when asked; a nightly and a tag build Linux too. Windows
#   gets no engine: it does not build there yet.
set -euo pipefail

event=${ISONOMIC_RELEASE_EVENT:-}
case $event in
  schedule | workflow_dispatch | push) ;;
  *) echo "ISONOMIC_RELEASE_EVENT is \"$event\": it is schedule, workflow_dispatch or push" >&2; exit 2 ;;
esac

run=true
if [ "$event" = schedule ] && [ "${ISONOMIC_NIGHTLY:-}" != true ]; then
  run=false
fi

if [ "${ISONOMIC_RELEASE_REF_TYPE:-}" = tag ]; then
  kind=tags
elif [ "${ISONOMIC_RELEASE_REF_NAME:-}" = main ]; then
  kind=nightly
else
  kind=branches
fi

label=isonomic-desktop-qa
case ${ISONOMIC_MAC_MACHINE:-registered} in
  registered) mac="[\"self-hosted\", \"macOS\", \"ARM64\", \"$label\"]" ;;
  hosted) mac="[\"macos-15\"]" ;;
  *) echo "ISONOMIC_MAC_MACHINE is \"$ISONOMIC_MAC_MACHINE\": it is registered or hosted" >&2; exit 2 ;;
esac
machines=""
if [ "$event" != workflow_dispatch ] || [ "${ISONOMIC_RELEASE_LINUX:-}" = true ]; then
  machines="{\"name\": \"linux-x64\", \"labels\": [\"self-hosted\", \"Linux\", \"X64\", \"$label\"], \"prepare\": \"--engine\"}"
  machines="$machines, {\"name\": \"linux-arm64\", \"labels\": [\"self-hosted\", \"Linux\", \"ARM64\", \"$label\"], \"prepare\": \"--engine\"}"
fi
if [ "$event" = workflow_dispatch ] && [ "${ISONOMIC_RELEASE_WINDOWS:-}" = true ]; then
  machines="$machines${machines:+, }{\"name\": \"windows-x64\", \"labels\": [\"self-hosted\", \"Windows\", \"X64\", \"$label\"], \"prepare\": \"\"}"
fi

echo "run=$run"
echo "kind=$kind"
echo "mac=$mac"
echo "machines=[$machines]"
echo "run=$run kind=$kind machines=[$machines]" >&2
