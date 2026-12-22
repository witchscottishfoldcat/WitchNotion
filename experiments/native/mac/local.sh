#!/bin/bash
# Build the integrated window separately from the standalone legacy host.
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}"
cargo build --locked --release --features local --bin editor
app="$root/dist/WitchNotion Local.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$CARGO_TARGET_DIR/release/editor" "$app/Contents/MacOS/editor.new"
mv -f "$app/Contents/MacOS/editor.new" "$app/Contents/MacOS/editor"
cp -R licenses "$app/Contents/Resources/"
cp artwork/WitchNotion.icns "$app/Contents/Resources/"
cp ../../WitchUI/LICENSE-MIT "$app/Contents/Resources/licenses/WitchUI-MIT"
cat >"$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIconFile</key><string>WitchNotion.icns</string>
<key>CFBundleExecutable</key><string>editor</string>
<key>CFBundleIdentifier</key><string>local.witchnotion.workspace</string>
<key>CFBundleName</key><string>WitchNotion Local</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.5.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSEnvironment</key><dict>
<key>MallocSpaceEfficient</key><string>1</string>
<key>MallocMaxMagazines</key><string>1</string>
<key>MallocNanoZone</key><string>0</string>
</dict></dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
