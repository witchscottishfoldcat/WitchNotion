#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
stage="$root/target/wn-md"
features=markdown
name="WitchNotion Markdown"
identifier=markdown
if [[ "${WN_SYNC:-0}" = 1 ]]; then
  stage="$root/target/wn-sync"
  features=mdsync
  name="WitchNotion Vault"
  identifier=vault
  if [[ "${WN_MOTION_PREVIEW:-0}" = "1" ]];then
    identifier=motion
    name="WitchNotion Motion"
  fi
fi
mkdir -p "$stage"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}"
python3 markdown/fixtures.py "$stage/samples"
mode=${1:-app}
case "$mode" in
  base|test|app) ;;
  *) exit 2 ;;
esac
if [[ "$mode" == base ]]; then
  unset WITCHUI_HARNESS
else
  # Same Skia D + optical correction host as the last macOS comparison.
  skia="$root/target/wn-render/libSkiaSharp.dylib"
  if [[ ! -f "$skia" ]];then bash mac/render-lab/build.sh test;fi
  cp "$skia" "$stage/libSkiaSharp.dylib.new"
  mv "$stage/libSkiaSharp.dylib.new" "$stage/libSkiaSharp.dylib"
  export WITCHUI_HARNESS="$stage/harness-$mode"
  python3 mac/type-lab/stage.py "$WITCHUI_HARNESS" "$mode" render
  python3 markdown/tune.py "$WITCHUI_HARNESS"
  if [[ "$mode" == test ]];then
    python3 - "$WITCHUI_HARNESS/mac.m" <<'PY'
from pathlib import Path
import sys
p=Path(sys.argv[1])
s=p.read_text()
needle='      statline("idle");'
assert s.count(needle)==1
s=s.replace('        shot(v, "end");', '        if(getenv("WN_MD_RUN"))wnTypeText(v,@"末尾汉字🌿");\n        shot(v, "end");')
body=Path("markdown/benchmark.inc").read_text()
if "wn-sync" in str(p):
    body=Path("markdown/motion.inc").read_text()+"\n"+Path("markdown/sync.inc").read_text()+"\n"+body
p.write_text(s.replace(needle,needle+'\n'+body))
PY
  fi
fi
cargo build --release --locked --features "$features" --bin editor
if [[ "$mode" != app ]];then
  cp "$CARGO_TARGET_DIR/release/editor" "$stage/$mode.new"
  mv "$stage/$mode.new" "$stage/$mode"
  exit
fi
app="${WN_BUNDLE_DIRECTORY:-$root/dist}/$name.app"
mkdir -p "$app/Contents/"{MacOS,Frameworks,Resources/licenses,Resources/Samples}
cp "$CARGO_TARGET_DIR/release/editor" "$app/Contents/MacOS/editor.new"
mv "$app/Contents/MacOS/editor.new" "$app/Contents/MacOS/editor"
cp "$stage/samples/"*.md "$app/Contents/Resources/Samples/"
if [[ "$features" = mdsync ]];then
  cp markdown/sync-licenses/* "$app/Contents/Resources/licenses/"
  cp markdown/garden.json "$app/Contents/Resources/Samples/02 · 周末的植物园.wnsample"
  if [[ "$identifier" = motion ]];then
    cp markdown/motion.md "$app/Contents/Resources/Samples/01 · 试试交互动效.md"
  else
    cp markdown/welcome.md "$app/Contents/Resources/Samples/01 · 试试完整备份.md"
  fi
fi
cp -R licenses "$app/Contents/Resources/"
cp markdown/licenses/* "$app/Contents/Resources/licenses/"
cp artwork/WitchNotion.icns "$app/Contents/Resources/"
cp "$root/WitchUI/LICENSE-MIT" "$app/Contents/Resources/licenses/WitchUI-MIT"
cp "$stage/libSkiaSharp.dylib" "$app/Contents/Frameworks/libSkiaSharp.dylib.new"
mv "$app/Contents/Frameworks/libSkiaSharp.dylib.new" "$app/Contents/Frameworks/libSkiaSharp.dylib"
for license in LICENSE.txt THIRD-PARTY-NOTICES.txt;do
  unzip -p "$root/target/wn-render/skia.zip" "$license" > "$app/Contents/Resources/licenses/SkiaSharp-$license"
done
sed -n '/^<?xml/,/^<\/dict><\/plist>/p' mac/local.sh |sed -e "s/local.witchnotion.workspace/local.witchnotion.$identifier/" -e "s/WitchNotion Local/$name/g" > "$app/Contents/Info.plist"
if [[ "$identifier" = motion ]];then
  plutil -insert LSEnvironment.WN_MOTION_PREVIEW -string 1 "$app/Contents/Info.plist"
fi
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
