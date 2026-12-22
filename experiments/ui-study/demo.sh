#!/bin/bash
set -eu
cd "$(dirname "$0")"
python3 renderers.py
out="$(cd ../../target/ui-study && pwd)"
export CARGO_TARGET_DIR="$out/queue-target"
cargo test --manifest-path demo/Cargo.toml --release
cargo build --manifest-path demo/Cargo.toml --release
clang -O3 -fobjc-arc -I"$out" demo/mac.m "$CARGO_TARGET_DIR/release/libqueue_demo.a" -framework QuartzCore -framework Cocoa -framework CoreText -o "$out/queue"
if [[ "${1:-}" == windows ]]; then
  cargo build --manifest-path demo/Cargo.toml --release --target x86_64-pc-windows-gnu
  "${ZIG:-zig}" c++ -target x86_64-windows-gnu -std=c++17 -Os -fno-exceptions -fno-rtti -I"$out" -Wl,--subsystem,windows demo/windows.cpp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/libqueue_demo.a" -ldwrite -ld2d1 -luserenv -lws2_32 -lbcrypt -lntdll -luser32 -lgdi32 -lapi-ms-win-core-synch-l1-2-0 -o "$out/queue.exe"
  file "$out/queue.exe"
fi
