#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
root="$(cd ../.. && pwd)"
stage="$root/target/wn-type"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}"
mode="${1:-app}"
[[ "$mode" == app || "$mode" == test ]] || exit 2
bash mac/type-lab/fonts.sh "$stage/font"
export WITCHUI_HARNESS="$stage/harness-$mode"
python3 mac/type-lab/stage.py "$WITCHUI_HARNESS" "$mode"
cargo build --release --locked --features local --bin editor
if [[ "$mode" = test ]];then
  cp "$CARGO_TARGET_DIR/release/editor" "$stage/probe";exit 0
fi
app="$root/dist/WitchNotion Typography.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
cp "$CARGO_TARGET_DIR/release/editor" "$app/Contents/MacOS/editor.new"
mv -f "$app/Contents/MacOS/editor.new" "$app/Contents/MacOS/editor"
cp -R licenses "$app/Contents/Resources/"
cp artwork/WitchNotion.icns "$app/Contents/Resources/"
cp "$root/WitchUI/LICENSE-MIT" "$app/Contents/Resources/licenses/WitchUI-MIT"
cp "$stage/font/SourceHanSansCN-"{Regular,Bold}.otf "$app/Contents/Resources/"
cp "$stage/font/LICENSE.txt" "$app/Contents/Resources/licenses/SourceHanSans-OFL.txt"
sed -n '/^<?xml/,/^<\/dict><\/plist>/p' mac/local.sh |sed -e 's/local.witchnotion.workspace/local.witchnotion.typography/' -e 's/WitchNotion Local/WitchNotion Typography/g' > "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
