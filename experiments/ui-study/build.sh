#!/bin/bash
set -eu
cd "$(dirname "$0")"
python3 prepare.py
root="$(cd ../.. && pwd)"
out="$root/target/ui-study"
export CARGO_TARGET_DIR="$out/rust"
cd "$out/experiments/native"
cargo build --release --offline
cargo test --release --locked
app="$out/split.app/Contents"
mkdir -p "$app/MacOS"
cp "$root/dist/WitchNotion Native Plus 4.app/Contents/Info.plist" "$app/"
clang -O3 -fobjc-arc mac/main.m "$out/rust/release/libwitch_native.a" -framework QuartzCore -framework Cocoa -framework CoreText -o "$app/MacOS/witch-native"
codesign --force --sign - "$out/split.app"
