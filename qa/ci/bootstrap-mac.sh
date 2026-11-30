#!/bin/bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# First-boot set-up of a new CI Mac (the Intel one, mac1-intel), given as the
# instance's launch script; it runs once, as root. It grows the disk, adds
# the developer tools, the cloud command line and Rust, unpacks the runner
# into ~/actions-runner unregistered (so another repository can register it
# later), then adds this repository's runner with add-runner.sh, which is
# put in place of the line `#@add-runner@` at launch. The log is
# /var/log/isonomic-bootstrap.log.
exec > /var/log/isonomic-bootstrap.log 2>&1
set -x
name=${ISONOMIC_RUNNER_NAME:-mac1-intel}
user=ec2-user
home=/Users/$user

# The root volume is larger than the image; give the system all of it.
disk=$(diskutil list physical external | head -n1 | cut -d' ' -f1)
container=$(diskutil list physical external | awk '/Apple_APFS/ {print $NF}' | head -n1)
yes | diskutil repairDisk "$disk" || true
diskutil apfs resizeContainer "$container" 0 || true

# Developer tools, needed by the linker.
if ! xcode-select -p >/dev/null 2>&1; then
  touch /tmp/.com.apple.dt.CommandLineTools.installondemand.in-progress
  label=$(softwareupdate -l 2>/dev/null | sed -n 's/^\* Label: \(Command Line Tools.*\)$/\1/p' | tail -n1)
  softwareupdate -i "$label" --verbose
  rm -f /tmp/.com.apple.dt.CommandLineTools.installondemand.in-progress
fi

curl -fsSL https://awscli.amazonaws.com/AWSCLIV2.pkg -o /tmp/aws.pkg
installer -pkg /tmp/aws.pkg -target /
sudo -u "$user" bash -lc 'curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal'

version=$(curl -fsSL https://api.github.com/repos/actions/runner/releases/latest \
  | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p')
mkdir -p "$home/actions-runner"
curl -fsSL -o /tmp/runner.tgz \
  "https://github.com/actions/runner/releases/download/v$version/actions-runner-osx-x64-$version.tar.gz"
tar -xzf /tmp/runner.tgz -C "$home/actions-runner"
chown -R "$user" "$home/actions-runner"

cat > /tmp/add-runner.sh <<'ADD_RUNNER'
#@add-runner@
ADD_RUNNER
bash /tmp/add-runner.sh "$name" "$user" "$home"
rm -f /tmp/add-runner.sh /tmp/runner.tgz /tmp/aws.pkg
touch /var/log/isonomic-bootstrap.done
exit 0
