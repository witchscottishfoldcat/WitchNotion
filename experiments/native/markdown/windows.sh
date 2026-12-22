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
name="WitchNotion Markdown"
features=markdown
if [[ "${WN_SYNC:-0}" = 1 ]];then name="WitchNotion Vault";features=mdsync;fi
cargo build --locked --release --features "$features" --target x86_64-pc-windows-gnu --bin editor
mkdir -p "$root/dist"
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/editor.exe" "$root/dist/$name.exe"
if [[ "$features" = mdsync ]];then
  bundle="$root/target/wn-plus/windows"
  mkdir -p "$bundle/Samples" "$bundle/licenses"
  cp "$root/dist/$name.exe" "$bundle/"
  python3 markdown/fixtures.py "$bundle/Samples"
  cp markdown/garden.json "$bundle/Samples/02 · 周末的植物园.wnsample"
  cp markdown/welcome.md "$bundle/Samples/01 · 试试完整备份.md"
  cp -R licenses "$bundle/"
  cp markdown/licenses/* markdown/sync-licenses/* "$bundle/licenses/"
  cp "$root/WitchUI/LICENSE-MIT" "$bundle/licenses/WitchUI-MIT"
  printf '%s\r\n' '@echo off' 'setlocal' 'set "WN_MD_SAMPLES=%~dp0Samples"' 'start "" "%~dp0WitchNotion Vault.exe"' > "$bundle/Start.cmd"
  # Explicit UTF-8 names for Explorer. Rebuild the zip without stale entries.
  python3 - "$bundle" "$root/dist/WitchNotion-Vault-Windows-x64.zip" <<'PACK'
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import sys
folder, target = map(Path, sys.argv[1:])
with ZipFile(target.with_suffix(".partial"), "w", ZIP_DEFLATED) as z:
    for p in sorted(folder.rglob("*")):
        if p.is_file() and p.name != ".DS_Store":
            z.write(p, p.relative_to(folder).as_posix())
with ZipFile(target.with_suffix(".partial")) as z:
    assert z.testzip() is None and "Samples/02 · 周末的植物园.wnsample" in z.namelist()
target.with_suffix(".partial").replace(target)
PACK
fi
