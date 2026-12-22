#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"
tools="$root/WitchUI/tools"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/native/rust}"
export CC_x86_64_pc_windows_gnu="$PWD/windows/cc"
export AR_x86_64_pc_windows_gnu="$PWD/windows/ar"
export CXX_x86_64_pc_windows_gnu="$tools/zig-cxx"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$tools/zig-cxx"
export PATH="$tools:$PATH"
cargo build --locked --release --features host --target x86_64-pc-windows-gnu --bin editor
mkdir -p "$root/dist"
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/editor.exe" "$root/dist/WitchNotion Editor 0.9.exe"
