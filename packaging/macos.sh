#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == arm64 ]] || { echo 'Build on Apple Silicon' >&2; exit 1; }
out="${WN_DIST_DIR:-$PWD/dist}"
mkdir -p "$out"
bash platform/macos/build.sh app
app="${WN_STAGE:-${CARGO_TARGET_DIR:-$PWD/target}/macos}/WitchNotion.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
stage=$(mktemp -d "${TMPDIR:-/tmp}/WitchNotion.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/image"
ditto "$app" "$stage/image/WitchNotion.app"
ln -s /Applications "$stage/image/Applications"
hdiutil create -quiet -srcfolder "$stage/image" -volname "WitchNotion $version" -format UDZO -fs HFS+ "$stage/package.dmg"
hdiutil verify "$stage/package.dmg"
mv "$stage/package.dmg" "$out/WitchNotion-$version-macOS-arm64.dmg"
