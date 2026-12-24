#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Copies the test version out of its disk image and opens it as a person does.
set -euo pipefail
image=$(ls dist/test-version/*.dmg)
hdiutil attach -nobrowse -mountpoint /tmp/image "$image"
ls -la /tmp/image
app="/Applications/Isonomic Test.app"
capsule="$HOME/Library/Application Support/Isonomic/Isonomic Test"
cp -R "/tmp/image/Isonomic Test.app" "$app"
hdiutil detach /tmp/image
plutil -p "$app/Contents/Info.plist"
codesign --verify --deep --strict --verbose=2 "$app"
for program in isonomic-desktop isonomic-capsule email-login-test; do
  lipo -archs "$app/Contents/MacOS/$program"
done
test ! -e "$app/Contents/Resources/check-build"
serves() {
  open "$app"
  for _ in $(seq 90); do
    if [ -S "$capsule/run/window.sock" ] && pgrep -f MacOS/email-login-test >/dev/null; then break; fi
    sleep 2
  done
  ps -axo pid,ppid,command | grep -i "isonomic\|email-login" | grep -v "grep\|Runner\|runner/work" | cut -c1-200 || true
  ls -la "$HOME/Library/Application Support/Isonomic" "$capsule" "$capsule/run" || true
  test -S "$capsule/run/window.sock"
  pgrep -f MacOS/email-login-test
  nc -z 127.0.0.1 47620; echo "the stand-in listens"
}
ended() {
  for _ in $(seq 40); do pgrep -f "Isonomic Test.app" >/dev/null || return 0; sleep 1; done
  pgrep -fl "Isonomic Test.app"; return 1
}
quits() {
  osascript -e 'tell application "System Events" to tell process "isonomic-desktop"
    set frontmost to true
    get name of every menu item of menu 1 of menu bar item 2 of menu bar 1
  end tell'
  osascript -e 'tell application "System Events" to tell process "isonomic-desktop"
    click (first menu item of menu 1 of menu bar item 2 of menu bar 1 whose name starts with "Quit")
  end tell'
  ended || { echo "still running after Quit"; exit 1; }
}
serves
echo "== the Dock's Quit"
osascript -e 'tell application id "com.isonomic.desktop.test" to quit'
ended || { echo "still running after the Dock's Quit"; exit 1; }
serves
quits
echo "== opened, served and quit from the menu"
touch "$capsule/start-over"
serves
ls -d "$capsule"*
test -d "$capsule (old 1)"
test ! -e "$capsule/start-over"
echo "== started over"
pkill -KILL -f "MacOS/isonomic-desktop"
sleep 3
if pgrep -fl MacOS/email-login-test; then echo "the stand-in was left behind"; exit 1; fi
echo "== gone with its window"
serves
quits
echo "== opened after a crash, and quit"
