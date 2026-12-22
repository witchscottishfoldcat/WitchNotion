#!/bin/bash
# Build the previous release in a separate tree, with the non-key-window probe.
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
v="$root/target/native/rev3"
src="$v/baseline"
build="$v/reference-tree"
mkdir -p "$build/experiments/native" "$build/src"
cp -R "$src"/{Cargo.toml,Cargo.lock,src,build.rs} "$build/experiments/native/"
cp -R icons "$build/experiments/native/"
cp "$root"/src/{session-plan.png,fixture.rs} "$build/src/"
python3 mac/isolate.py "$src/mac/main.m" "$v/previous.m"
CARGO_TARGET_DIR="$build/target" cargo build --release --locked --manifest-path "$build/experiments/native/Cargo.toml"
clang -O3 -fobjc-arc -I"$src/mac" "$v/previous.m" "$build/target/release/libwitch_native.a" -framework QuartzCore -framework Cocoa -framework CoreText -o "$v/previous"
