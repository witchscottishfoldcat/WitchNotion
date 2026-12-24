#!/bin/bash
# Cross-link the same editor with Zig on macOS. Use MSVC for Windows Setup.
set -euo pipefail
cd "$(dirname "$0")/../.."
export CC_x86_64_pc_windows_gnu="$PWD/tools/windows/zig-cc"
export AR_x86_64_pc_windows_gnu="$PWD/WitchUI/tools/zig-ar"
export CXX_x86_64_pc_windows_gnu="$PWD/WitchUI/tools/zig-cxx"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$PWD/WitchUI/tools/zig-cxx"
export PATH="$PWD/WitchUI/tools:$PATH"
if [[ -z "${ZIG:-}" && -x target/native/toolchain/ziglang/zig ]];then
    export ZIG="$PWD/target/native/toolchain/ziglang/zig"
fi
cargo build --release --locked --target x86_64-pc-windows-gnu --bin editor
cargo clippy --release --locked --target x86_64-pc-windows-gnu --bin editor --lib --tests -- -D warnings
