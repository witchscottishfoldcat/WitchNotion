#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
stage="$(cd ../.. && pwd)/target/wn-type"
export WITCHUI_HARNESS="$stage/harness-test" WN_TYPE_FONTS="$stage/font"
clang -I "$WITCHUI_HARNESS" -fobjc-arc -framework Cocoa -framework CoreText mac/type-lab/metrics.m -o "$stage/metrics"
"$stage/metrics" > "$stage/metrics.log"
cat "$stage/metrics.log"
clang -I "$WITCHUI_HARNESS" -fobjc-arc -framework Cocoa -framework CoreText mac/type-lab/wrap.m -o "$stage/wrap"
"$stage/wrap"
python3 mac/type-lab/compare.py
for m in 3 2 1 0; do
    export WN_TYPE_MODE=$m
    export WITCHNOTION_HOME="$(mktemp -d "$stage/input.XXXXXX")"
    WN_INPUT=1 "$stage/probe"
    WN_INPUT=1 WN_INPUT_REOPEN=1 "$stage/probe"
    export WITCHNOTION_HOME="$(mktemp -d "$stage/edit.XXXXXX")"
    WN_EDIT=1 "$stage/probe"
done
