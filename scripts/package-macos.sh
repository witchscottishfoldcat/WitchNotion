#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked -p witchnotion
app="$PWD/dist/WitchNotion.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/witchnotion "$app/Contents/MacOS/witchnotion"
cp -R assets/licenses "$app/Contents/Resources/"
cp vendor/gpdoc/LICENSE "$app/Contents/Resources/licenses/gpdoc.txt"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>witchnotion</string>
<key>CFBundleName</key><string>WitchNotion</string>
<key>CFBundleDisplayName</key><string>WitchNotion</string>
<key>CFBundleIdentifier</key><string>local.witchcat.witchnotion.editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "$app"
