#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}/editor-probe"
export WITCHUI_HARNESS="$root/WitchUI/tools/harness"
CFLAGS="-DWUI_TEST -DWUI_PLATFORM" cargo build --locked --release --features host --bin editor
export WUI_EDITOR=1 MallocMaxMagazines=1 MallocNanoZone=0 MallocSpaceEfficient=1
"$CARGO_TARGET_DIR/release/editor"
