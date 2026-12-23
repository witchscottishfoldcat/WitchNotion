#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
[[ $(uname -m) == arm64 ]] || { echo 'Build on Apple Silicon' >&2; exit 1; }
version=$(sed -n 's/^version="\(.*\)"$/\1/p' Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
mkdir -p "$root/target" "$root/dist"
stage=$(mktemp -d "$root/target/mac-release.XXXXXX")
trap 'rm -rf "$stage"' EXIT
export WN_BUNDLE_DIRECTORY="$stage/image" WN_DISTRIBUTION=1 WN_SYNC=1 WN_MOTION_PREVIEW=0
bash markdown/build.sh app
app="$stage/image/WitchNotion.app"
mv "$stage/image/WitchNotion Vault.app" "$app"
plist="$app/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string io.github.witchscottishfoldcat.WitchNotion "$plist"
plutil -replace CFBundleName -string WitchNotion "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert LSMinimumSystemVersion -string 11.0 "$plist"
plutil -lint "$plist"
codesign --force --sign - "$app/Contents/Frameworks/libSkiaSharp.dylib"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ln -s /Applications "$stage/image/Applications"
hdiutil create -quiet -srcfolder "$stage/image" -volname "WitchNotion $version" -format UDZO -fs HFS+ "$stage/package.dmg"
hdiutil verify "$stage/package.dmg"
mv "$stage/package.dmg" "$root/dist/WitchNotion-$version-macOS-arm64.dmg"
