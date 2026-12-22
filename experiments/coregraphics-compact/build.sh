#!/bin/bash
set -eu
cd "$(dirname "$0")"
root="$(cd ../.. && pwd)"
python3 prepare.py
cd "$root/target/cg-compact"
if [ "${1:-}" = test ]; then
    cargo test --release --locked -p witch-cg -- --test-threads=1
    exit
fi
cargo build --locked --release --bin witch-cg
app="$root/dist/WitchNotion CG Compact.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/witch-cg "$app/Contents/MacOS/witch-cg"
cp -R "$root/assets/licenses" "$app/Contents/Resources/"
cp vendor/gpdoc/LICENSE "$app/Contents/Resources/licenses/gpdoc.txt"
cp platform/LICENSE-APACHE "$app/Contents/Resources/licenses/gpui-platform.txt"
cp "$root/experiments/coregraphics-compact/NOTICE" "$app/Contents/Resources/NOTICE"
cp -R "$root/experiments/coregraphics-compact/licenses" "$app/Contents/Resources/licenses/onig"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>witch-cg</string>
<key>CFBundleName</key><string>WitchNotion CG Compact</string>
<key>CFBundleDisplayName</key><string>WitchNotion CG Compact</string>
<key>CFBundleIdentifier</key><string>local.witchcat.witchnotion.cg-compact</string>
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
