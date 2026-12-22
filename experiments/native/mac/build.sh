#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
out="$root/target/native"
export CARGO_TARGET_DIR="$out/rust"
cargo build --locked --release
clang -O3 -fobjc-arc mac/main.m "$CARGO_TARGET_DIR/release/libwitch_native.a" -framework QuartzCore -framework Cocoa -framework CoreText -o "$out/witch-native"
app="$root/dist/WitchNotion WitchUI.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$out/witch-native" "$app/Contents/MacOS/witch-native.new"
mv -f "$app/Contents/MacOS/witch-native.new" "$app/Contents/MacOS/witch-native"
cp -R licenses "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>witch-native</string>
<key>CFBundleIdentifier</key><string>local.witchcat.witchnotion.witchui</string>
<key>CFBundleName</key><string>WitchNotion WitchUI</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSEnvironment</key><dict><key>MallocSpaceEfficient</key><string>1</string><key>MallocMaxMagazines</key><string>1</string><key>MallocNanoZone</key><string>0</string></dict>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
