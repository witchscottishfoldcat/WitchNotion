#!/bin/bash
# Run when the source artwork changes, not on every application launch.
set -eu
cd "$(dirname "$0")/../artwork"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
icons="$temp/WitchNotion.iconset"
mkdir -p "$icons"
for s in 16 32 128 256 512; do
  sips -Z "$s" app-icon.png --out "$icons/icon_${s}x${s}.png" >/dev/null
  sips -Z "$((s*2))" app-icon.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o WitchNotion.icns
sips -Z 408 witchcat-note.png --out note.png >/dev/null
