#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
stage="$(cd ../.. && pwd)/target/wn-render"
export WITCHUI_HARNESS="$stage/harness-test" MallocMaxMagazines=1 MallocSpaceEfficient=1 MallocNanoZone=0
python3 mac/type-lab/compare.py --render
for m in 3 2 1 0; do
    export WN_TYPE_MODE=$m
    export WITCHNOTION_HOME="$(mktemp -d "$stage/input.XXXXXX")"
    WN_INPUT=1 "$stage/probe"
    WN_INPUT=1 WN_INPUT_REOPEN=1 "$stage/probe"
    export WITCHNOTION_HOME="$(mktemp -d "$stage/edit.XXXXXX")"
    WN_EDIT=1 "$stage/probe"
done
clang -O2 -I "$WITCHUI_HARNESS" -fobjc-arc -framework Cocoa -framework CoreText mac/type-lab/wrap.m -L "$stage" -lSkiaSharp -Wl,-rpath,@executable_path -o "$stage/wrap"
"$stage/wrap"
clang -O2 -fobjc-arc -framework Cocoa mac/render-lab/scroll.m -o "$stage/scroll"
clang -O2 -fobjc-arc -framework Cocoa mac/render-lab/pixels.m -o "$stage/read"
mkdir -p "$stage/screens"
WITCHNOTION_HOME="$(mktemp -d "$stage/roll.XXXXXX")" WN_OPTICAL=0 WN_TYPE_MODE=0 WN_TYPE_SHOT=1 WN_SWITCH=1 WN_ROLL=1 WUI_SHOTS="$stage/screens" "$stage/probe"
(cd "$stage/screens"; ../scroll)
python3 mac/render-lab/browser.py
(cd "$stage"; ./read reference.png > ink.csv)
awk -F, 'NR>1 && ($5!=0 || ($2<3 && $6!=0)) {exit 1} END {if(NR!=445)exit 1}' "$stage/ink.csv"
