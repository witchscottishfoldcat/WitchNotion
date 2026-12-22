#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
export CARGO_TARGET_DIR="$root/target/native/rust"
export CC_x86_64_pc_windows_gnu="$PWD/windows/cc" AR_x86_64_pc_windows_gnu="$PWD/windows/ar" PATH="$PWD/windows:$PATH"
cargo build --locked --release --target x86_64-pc-windows-gnu
mkdir -p "$root/dist"
"${ZIG:-zig}" c++ -target x86_64-windows-gnu -std=c++17 -Os -fno-exceptions -fno-rtti -Wl,--subsystem,windows windows/main.cpp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/libwitch_native.a" -lshell32 -ldwrite -ld2d1 -limm32 -luserenv -lws2_32 -lbcrypt -lntdll -luser32 -lgdi32 -lapi-ms-win-core-synch-l1-2-0 -o "$root/dist/WitchNotion WitchUI.exe"
