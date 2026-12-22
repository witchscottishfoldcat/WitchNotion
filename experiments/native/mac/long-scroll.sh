#!/bin/bash
# Build the same native view with a longer probe only. Do not modify the app.
set -eu
cd "$(dirname "$0")/.."
out="$(cd ../../target/native && pwd)"
export CARGO_TARGET_DIR="$out/rust"
src="${1:-$PWD}"
lib="${2:-$CARGO_TARGET_DIR/release/libwitch_native.a}"
if [[ $# == 0 ]]; then cargo build --release --locked; fi
out="${3:-$out}"
mkdir -p "$out"
cd "$src"
python3 - "$out" <<'PY'
from pathlib import Path
import sys
src=Path('mac/main.m').read_text()
assert 'if (k == 230)' in src and 'wn_scroll(view->editor, 208.);' in src
src=src.replace('if (k == 230)', 'if (k == 2350)').replace('wn_scroll(view->editor, 208.);', 'wn_scroll(view->editor, k<1250?600.:-600.);').replace('sample("scrolled");','sample("scrolled");printf("OFFSET_END,%.1f\\n",wn_origin(view->editor));').replace('double before = now();','if(k==1250)printf("OFFSET_TURN,%.1f\\n",wn_origin(view->editor)); double before = now();')
Path(sys.argv[1],'long.m').write_text(src)
PY
clang -Imac -O3 -fobjc-arc "$out/long.m" "$lib" -framework QuartzCore -framework Cocoa -framework CoreText -o "$out/long"
MallocMaxMagazines=1 MallocSpaceEfficient=1 MallocNanoZone=0 WN_PROBE=2 "$out/long" >"$out/long.log"
grep -E '^(STAT|OFFSET|OK)' "$out/long.log"
