#!/bin/bash
# Share one native host between the release app and its window tests.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"
mode="${1:-app}"
[[ $mode = app || $mode = test ]] || exit 2
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
stage="${WN_STAGE:-$CARGO_TARGET_DIR/macos}"
mkdir -p "$stage"
stage="$(cd "$stage" && pwd)"
cache="${WN_SKIA_CACHE:-$root/target/wn-render}"
mkdir -p "$cache"
(
  cd "$cache"
  if [[ ! -f skia.zip ]]; then
    curl --fail -LsS --retry 2 https://api.nuget.org/v3-flatcontainer/skiasharp.nativeassets.macos/3.119.1/skiasharp.nativeassets.macos.3.119.1.nupkg -o skia.tmp
    mv skia.tmp skia.zip
  fi
  echo 'd1024670ef753162d2790a44e19367fca515a0745cacf7836ca925c42541d34a  skia.zip' | shasum -a 256 -c -
  unzip -p skia.zip runtimes/osx/native/libSkiaSharp.dylib > "$stage/libSkiaSharp.universal"
  lipo "$stage/libSkiaSharp.universal" -thin "$(uname -m)" -output "$stage/libSkiaSharp.dylib"
  codesign --force --sign - "$stage/libSkiaSharp.dylib"
)
export WITCHUI_HARNESS="$stage/harness-$mode"
python3 platform/macos/prepare.py "$WITCHUI_HARNESS" "$mode"
cargo build --release --locked --bin editor
if [[ $mode = test ]];then
  python3 tools/fixtures.py "$stage/samples"
  cp "$CARGO_TARGET_DIR/release/editor" "$stage/test"
  exit
fi
app="$stage/WitchNotion.app"
resources="$app/Contents/Resources"
mkdir -p "$app/Contents/"{MacOS,Frameworks} "$resources/Samples" "$resources/licenses"
cp "$CARGO_TARGET_DIR/release/editor" "$app/Contents/MacOS/editor"
cp "$stage/libSkiaSharp.dylib" "$app/Contents/Frameworks/"
cp -R licenses/. "$resources/licenses/"
cp WitchUI/LICENSE-MIT "$resources/licenses/WitchUI-MIT"
for license in LICENSE.txt THIRD-PARTY-NOTICES.txt;do
  unzip -p "$cache/skia.zip" "$license" > "$resources/licenses/SkiaSharp-$license"
done
cp assets/WitchNotion.icns "$resources/"
python3 tools/fixtures.py "$resources/Samples"
cp assets/samples/garden.json "$resources/Samples/02 · 周末的植物园.wnsample"
cp assets/samples/welcome.md "$resources/Samples/01 · 试试完整备份.md"
version=$(sed -n 's/^version *= *"\(.*\)"$/\1/p' Cargo.toml)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
plist="$app/Contents/Info.plist"
cp platform/macos/Info.plist "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -lint "$plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
