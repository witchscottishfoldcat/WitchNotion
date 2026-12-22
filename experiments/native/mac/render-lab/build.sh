#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
root="$(cd ../.. && pwd)"
stage="$root/target/wn-render"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}"
mode="${1:-app}"
[[ "$mode" == app || "$mode" == test ]] || exit 2
mkdir -p "$stage"
(
  cd "$stage"
  if [[ ! -f skia.zip ]]; then
    curl --fail -LsS --retry 2 https://api.nuget.org/v3-flatcontainer/skiasharp.nativeassets.macos/3.119.1/skiasharp.nativeassets.macos.3.119.1.nupkg -o skia.tmp
    mv skia.tmp skia.zip
  fi
  echo 'd1024670ef753162d2790a44e19367fca515a0745cacf7836ca925c42541d34a  skia.zip' | shasum -a 256 -c -
  unzip -p skia.zip runtimes/osx/native/libSkiaSharp.dylib > universal
  lipo universal -thin "$(uname -m)" -output libSkiaSharp.dylib
  codesign --force --sign - libSkiaSharp.dylib
)
export WITCHUI_HARNESS="$stage/harness-$mode"
python3 mac/type-lab/stage.py "$WITCHUI_HARNESS" "$mode" render
cargo build --release --locked --features local --bin editor
if [[ "$mode" = test ]];then
  cp "$CARGO_TARGET_DIR/release/editor" "$stage/probe.new"
  mv "$stage/probe.new" "$stage/probe"
  exit 0
fi
app="$root/dist/WitchNotion Render Lab.app"
mkdir -p "$app/Contents/"{MacOS,Frameworks,Resources/licenses}
cp "$CARGO_TARGET_DIR/release/editor" "$app/Contents/MacOS/editor.new"
mv -f "$app/Contents/MacOS/editor.new" "$app/Contents/MacOS/editor"
cp -R licenses "$app/Contents/Resources/"
cp artwork/WitchNotion.icns "$app/Contents/Resources/"
cp "$root/WitchUI/LICENSE-MIT" "$app/Contents/Resources/licenses/WitchUI-MIT"
cp "$stage/libSkiaSharp.dylib" "$app/Contents/Frameworks/libSkiaSharp.dylib.new"
mv -f "$app/Contents/Frameworks/libSkiaSharp.dylib.new" "$app/Contents/Frameworks/libSkiaSharp.dylib"
for name in LICENSE.txt THIRD-PARTY-NOTICES.txt;do
  unzip -p "$stage/skia.zip" "$name" > "$app/Contents/Resources/licenses/SkiaSharp-$name"
done
sed -n '/^<?xml/,/^<\/dict><\/plist>/p' mac/local.sh |sed -e 's/local.witchnotion.workspace/local.witchnotion.renderlab/' -e 's/WitchNotion Local/WitchNotion Render Lab/g' > "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
