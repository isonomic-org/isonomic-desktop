#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Say, as a table, what this Mac lets a script do beside the app's own
# port: take a picture of the screen, read another app's accessibility tree
# and press a key through the system. Stories that need one of them can only
# run where the answer is yes.
#
#   qa/app/allowed.sh
set -uo pipefail

asked=$(mktemp -d)
trap 'rm -rf "$asked"' EXIT
ask() {
  local question=$1 answer
  shift
  if answer=$("$@" 2>&1); then answer=yes; else answer="no: ${answer//$'\n'/ }"; fi
  echo "| $question | $answer |"
}
events() { osascript -e "tell application \"System Events\" to $1"; }

echo "| This machine ($(sw_vers -productVersion), $(uname -m)) allows | |"
echo "| --- | --- |"
ask "a picture of the screen" screencapture -x "$asked/screen.png"
ask "reading an accessibility tree" events 'get role of UI elements of process "Finder"'
# Shift alone changes nothing wherever it lands.
ask "a key press through the system" events 'key code 56'
