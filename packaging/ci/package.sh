#!/usr/bin/env bash
# Copyright 2026 Anud Inc.
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The Linux and Windows downloads. The Mac's is `cargo xtask release`.
#
#   packaging/ci/package.sh
#
# Run from this repository's root, after packaging/ci/prepare.sh. Writes
#
#   dist/release/
#     Isonomic-<version>-<build>-<os>-<arch>.tar.gz   (.zip on Windows)
#     Isonomic-<version>-<build>-<os>-<arch>.tar.gz.sha256
#     Isonomic-<version>-<build>-<os>-<arch>.json
#
# The archive holds one folder:
#
#   isonomic-desktop      the window
#   isonomic-capsule      the engine, when isonomic-capsule is checked out
#   sidecars/             the services the engine pins for this machine
#   NOTICES.txt           their licences, when any service ships
#   LICENSE               the window's, and LICENSE-isonomic-capsule, the engine's
#
# The engine finds `sidecars/` beside itself, and the window finds the
# engine beside itself, so the folder runs from wherever it is unpacked.
#
# Windows: the engine does not build there yet, so the archive holds the
# window only. With ISONOMIC_WINDOWS_PFX (a certificate, base64),
# ISONOMIC_WINDOWS_PFX_PASSWORD and ISONOMIC_WINDOWS_TIMESTAMP_URL (the
# certificate issuer's timestamp server) set, the program is signed;
# without the certificate it is not, and the manifest says which.
set -euo pipefail

case "$(uname -s)" in
  Linux) os=linux; exe=""; archive=tar.gz ;;
  MINGW* | MSYS* | CYGWIN*) os=windows; exe=.exe; archive=zip ;;
  *) echo "packaging/ci/package.sh makes the Linux and Windows downloads; on a Mac run cargo xtask release" >&2; exit 2 ;;
esac
[ -f SDK_REF ] && [ -f Cargo.toml ] || { echo "run this from the repository's root" >&2; exit 2; }

host=$(rustc -vV | sed -n 's/^host: //p')
arch=${host%%-*}
version=$(awk '
  { sub(/\r$/, "") }
  /^\[/ { inside = ($0 == "[workspace.package]") }
  inside && /^version[ \t]*=/ { gsub(/[^0-9A-Za-z.+-]/, "", $3); print $3; exit }
' Cargo.toml)
build=${ISONOMIC_BUILD_NUMBER:-$(git rev-list --count HEAD)}
export ISONOMIC_BUILD_NUMBER=$build
stem=Isonomic-$version-$build-$os-$arch
desktop=$PWD
capsule=$desktop/../isonomic-capsule

# Where cargo puts a repository's build output: the shared folder when
# CARGO_TARGET_DIR is set, else the repository's own.
built() { # repository root, program
  local dir=${CARGO_TARGET_DIR:-$1/target}
  case $dir in /* | ?:*) ;; *) dir=$1/$dir ;; esac
  # The runner spells a Windows path with a drive and backslashes.
  if [ "$os" = windows ]; then dir=$(cygpath -u "$dir"); fi
  echo "$dir/release/$2$exe"
}

out=$desktop/dist/release
stage=$desktop/dist/stage/$stem
rm -rf "$out" "$desktop/dist/stage"
mkdir -p "$out" "$stage"

echo "building the window for $host"
cargo build --release --package isonomic-desktop
cp "$(built "$desktop" isonomic-desktop)" "$stage/"
cp LICENSE "$stage/"

engine=false
engine_commit=""
services=()
if [ "$os" = linux ] && [ -f "$capsule/Cargo.toml" ]; then
  engine=true
  engine_commit=$(git -C "$capsule" rev-parse HEAD)
  echo "building the engine for $host"
  (cd "$capsule" && ISONOMIC_BUILD=$build ISONOMIC_ENGINE_COMMIT=$engine_commit \
    cargo build --release --package isonomic-capsule)
  cp "$(built "$capsule" isonomic-capsule)" "$stage/"
  # The engine has its own licence, which goes with its program.
  cp "$capsule/LICENSE" "$stage/LICENSE-isonomic-capsule"
  (cd "$capsule" && cargo xtask fetch-sidecars "--target=$host")
  for tree in "$capsule"/sidecars/*-"$host"; do
    [ -d "$tree" ] || continue
    name=$(basename "$tree")
    mkdir -p "$stage/sidecars"
    cp -a "$tree" "$stage/sidecars/$name"
    # What the Mac app leaves out too: headers, stamps, caches and logs.
    rm -rf "$stage/sidecars/$name/include" "$stage/sidecars/$name/.sha256" "$stage/sidecars/$name/.cache"
    find "$stage/sidecars/$name" -maxdepth 1 \( -name 'README*' -o -name '*.log' \) -exec rm -rf {} +
    services+=("${name%-"$host"}")
  done
  if [ ${#services[@]} -gt 0 ]; then
    # We hand out these programs, so their licences travel with them.
    [ -s "$capsule/sidecars/NOTICES.txt" ] || { echo "the engine wrote no licence notices for: ${services[*]}" >&2; exit 1; }
    cp "$capsule/sidecars/NOTICES.txt" "$stage/"
  fi
fi

signed=none
if [ "$os" = windows ] && [ -n "${ISONOMIC_WINDOWS_PFX:-}" ]; then
  signtool=$(command -v signtool || true)
  if [ -z "$signtool" ]; then
    signtool=$(ls -d "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64/signtool.exe 2> /dev/null | sort | tail -1)
  fi
  [ -n "$signtool" ] || { echo "a signing certificate is set but this machine has no signtool" >&2; exit 1; }
  [ -n "${ISONOMIC_WINDOWS_TIMESTAMP_URL:-}" ] || { echo "a signing certificate is set but ISONOMIC_WINDOWS_TIMESTAMP_URL is not" >&2; exit 1; }
  pfx=${RUNNER_TEMP:-${TMPDIR:-/tmp}}/isonomic-sign.pfx
  thumb=""
  # The PowerShell reaches the program with single quotes only (the one
  # double-quoted word is swapped below), so it arrives as written
  # whatever the shell does to double quotes on the way.
  ps_import='$ErrorActionPreference = "Stop"
    if ($env:ISONOMIC_WINDOWS_PFX_PASSWORD) { $password = ConvertTo-SecureString $env:ISONOMIC_WINDOWS_PFX_PASSWORD -AsPlainText -Force }
    else { $password = New-Object System.Security.SecureString }
    $imported = Import-PfxCertificate -FilePath $env:ISONOMIC_SIGN_PFX_FILE -CertStoreLocation Cert:\CurrentUser\My -Password $password
    ($imported | Select-Object -Last 1).Thumbprint'
  ps_import=${ps_import//\"/\'}
  ps_forget='Remove-Item -Path (Join-Path Cert:\CurrentUser\My $env:ISONOMIC_SIGN_THUMBPRINT) -DeleteKey'
  forget() {
    rm -f "$pfx"
    if [ -n "$thumb" ]; then
      ISONOMIC_SIGN_THUMBPRINT=$thumb powershell -NoProfile -NonInteractive -Command "$ps_forget" || true
    fi
  }
  trap forget EXIT
  (umask 077 && printf '%s' "$ISONOMIC_WINDOWS_PFX" | base64 -d > "$pfx")
  # The certificate goes into this account's store for the length of the
  # signing, and the program is signed by its thumbprint. The password is
  # read from the environment inside the import, so it is on no command
  # line, where every account on the machine could read it.
  thumb=$(ISONOMIC_SIGN_PFX_FILE=$(cygpath -w "$pfx") \
    powershell -NoProfile -NonInteractive -Command "$ps_import" | tr -d '\r' | tail -1)
  rm -f "$pfx"
  case $thumb in
    "" | *[!0-9A-Fa-f]*) thumb=""; echo "the signing certificate could not be imported" >&2; exit 1 ;;
  esac
  # MSYS_NO_PATHCONV keeps the /switches from being read as paths.
  MSYS_NO_PATHCONV=1 "$signtool" sign /fd SHA256 /td SHA256 /tr "$ISONOMIC_WINDOWS_TIMESTAMP_URL" \
    /sha1 "$thumb" "$(cygpath -w "$stage/isonomic-desktop.exe")"
  forget
  thumb=""
  signed=authenticode
fi
echo "signing: $signed"

file=$stem.$archive
if [ "$archive" = zip ]; then
  powershell -NoProfile -Command \
    "Compress-Archive -Path '$(cygpath -w "$stage")' -DestinationPath '$(cygpath -w "$out/$file")'"
else
  tar -C "$desktop/dist/stage" -czf "$out/$file" "$stem"
fi
rm -rf "$desktop/dist/stage"

hash=$(sha256sum "$out/$file" | cut -d' ' -f1)
echo "$hash  $file" > "$out/$file.sha256"
size=$(wc -c < "$out/$file" | tr -d '[:space:]')
list=""
for name in ${services[@]+"${services[@]}"}; do list="$list${list:+, }\"$name\""; done
cat > "$out/$stem.json" << JSON
{
  "name": "Isonomic",
  "version": "$version",
  "build": "$build",
  "file": "$file",
  "size_bytes": $size,
  "sha256": "$hash",
  "os": "$os",
  "architectures": ["$arch"],
  "commit": "$(git rev-parse HEAD)",
  "engine": $engine,
  "engine_commit": "$engine_commit",
  "services": [$list],
  "signed": "$signed"
}
JSON

echo "release folder: $out"
ls -l "$out"
