#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Add this repository's runner next to the one a shared CI machine already
# has, so the machine serves both without a second machine. Run as root on a
# Linux or macOS CI machine (through the cloud's remote command service).
#
#   add-runner.sh <machine name> <user> <home>
#
# The runner token comes from the secret isonomic-parity/github-runner-pat,
# read with the machine's own instance role; that token must be allowed to
# manage this repository's runners. Labels: self-hosted, the OS and
# architecture, isonomic-desktop-qa and the machine name, as in machines.json.
set -euo pipefail
name=$1 user=$2 home=$3
repo=isonomic-org/isonomic-desktop
dir=$home/actions-runner-desktop
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

pat=$(aws secretsmanager get-secret-value --region us-east-1 \
  --secret-id isonomic-parity/github-runner-pat --query SecretString --output text)
token=$(curl -fsS -X POST -H "Authorization: Bearer $pat" -H "Accept: application/vnd.github+json" \
  "https://api.github.com/repos/$repo/actions/runners/registration-token" \
  | sed -n 's/.*"token": *"\([^"]*\)".*/\1/p')

if [ ! -x "$dir/config.sh" ]; then
  mkdir -p "$dir"
  # The same runner version the machine's first runner already uses.
  cp -R "$home/actions-runner/." "$dir/"
fi
# Nothing of the first runner's registration may come along.
rm -rf "$dir/_work" "$dir/_diag" "$dir"/.runner* "$dir"/.credentials* "$dir/.service"
chown -R "$user" "$dir"
# Checkouts with a deploy key read the user's SSH folder; it must be theirs.
mkdir -p "$home/.ssh"
chown "$user" "$home/.ssh"
chmod 700 "$home/.ssh"
cd "$dir"
sudo -u "$user" ./config.sh --unattended --replace --url "https://github.com/$repo" \
  --token "$token" --name "$name-desktop" --labels "isonomic-desktop-qa,$name" --work _work
if [ "$(uname -s)" = Darwin ]; then
  # Installed as the user and loaded by root into the user's session. On a
  # Mac where nobody has logged in yet there is no session, so the same job
  # runs as a system daemon under the user's name.
  sudo -u "$user" ./svc.sh install
  label=actions.runner.${repo/\//-}.$name-desktop
  plist=$home/Library/LaunchAgents/$label.plist
  uid=$(id -u "$user")
  if ! launchctl bootstrap "gui/$uid" "$plist"; then
    daemon=/Library/LaunchDaemons/$label.plist
    cp "$plist" "$daemon"
    /usr/libexec/PlistBuddy -c "Add :UserName string $user" "$daemon"
    /usr/libexec/PlistBuddy -c "Add :SessionCreate bool true" "$daemon"
    chown root:wheel "$daemon" && chmod 644 "$daemon"
    launchctl bootstrap system "$daemon"
  fi
else
  ./svc.sh install "$user"
  # Restart the runner if the kernel stops it for memory, and give the
  # machine swap so a large link waits instead of being killed.
  unit=$(cat .service)
  mkdir -p "/etc/systemd/system/$unit.d"
  printf '[Service]\nRestart=always\nRestartSec=10\nOOMScoreAdjust=-500\n' \
    > "/etc/systemd/system/$unit.d/restart.conf"
  if ! swapon --show | grep -q /swapfile; then
    fallocate -l 16G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
    grep -q /swapfile /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
  fi
  systemctl daemon-reload
  ./svc.sh start
fi
echo "runner $name-desktop added for $repo"
