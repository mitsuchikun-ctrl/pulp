#!/bin/bash
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds Pulp for Apple silicon and Intel Macs and packs it as a DMG:
#
#     bash tools/dmg.sh [output folder, default ./release]
#
# Paths on this Mac are left out of the binary, and the build stops if any remain.
# Not signed with a Developer ID or notarized: macOS asks for permission the first time it is opened.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
out=${1:-$root/release}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target}
export CARGO_PROFILE_RELEASE_STRIP=true
# The last rule that matches wins.
sep=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home${sep}--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo${sep}--remap-path-prefix=$root=/pulp"

npx tauri build --bundles app --target universal-apple-darwin
app=$CARGO_TARGET_DIR/universal-apple-darwin/release/bundle/macos/Pulp.app
version=$(/usr/libexec/PlistBuddy -c "Print CFBundleShortVersionString" "$app/Contents/Info.plist")

while IFS= read -r -d '' file; do
  if LC_ALL=C /usr/bin/grep -aqF -e "$HOME" -e "$(id -un)" "$file"; then
    echo "error: a private path is still in $file" >&2
    exit 1
  fi
done < <(find "$app" -type f -print0)
codesign --verify --deep --strict "$app"
archs=" $(lipo -archs "$app/Contents/MacOS/pulp") "
[[ $archs == *" arm64 "* && $archs == *" x86_64 "* ]] || { echo "error: built only for$archs" >&2; exit 1; }

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Pulp.app"
ln -s /Applications "$stage/Applications"
mkdir -p "$out"
dmg=$out/Pulp-$version.dmg
hdiutil create -quiet -volname "Pulp" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"
hdiutil verify -quiet "$dmg"
(cd "$out" && shasum -a 256 "Pulp-$version.dmg" | tee "Pulp-$version.dmg.sha256")
