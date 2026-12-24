#!/bin/bash
# Exercise the installed binary against a disposable workspace.
set -euo pipefail
[[ $# == 1 && -f $1 ]] || { echo "Usage: $0 path/to/WitchNotion.dmg" >&2; exit 2; }
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/WitchNotion-verify.XXXXXXXX")"
mount="$work/disk"
mkdir "$mount"
mounted=0
cleanup() {
  if [[ $mounted == 1 ]]; then
    hdiutil detach "$mount" || return 1
  fi
  rm -r -- "$work"
}
trap cleanup EXIT
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$1"
mounted=1
test "$(readlink "$mount/Applications")" = /Applications
app="$work/WitchNotion.app"
ditto "$mount/WitchNotion.app" "$app"
hdiutil detach "$mount"
mounted=0
codesign --verify --strict --deep "$app"
editor="$app/Contents/MacOS/editor"
# Xcode 16 treats every argument after -verify_arch as an architecture.
lipo "$editor" -verify_arch arm64
export WITCHNOTION_HOME="$work/Test Workspace"
unset WN_MD_SAMPLES
"$editor" --md-export 1 "$work/welcome.md"
cmp "$root/assets/samples/welcome.md" "$work/welcome.md"
"$editor" --md-export 4 "$work/large.md"
cmp "$app/Contents/Resources/Samples/50000 块 · 城市手记.md" "$work/large.md"
echo "DMG signature, installed editor, welcome page and 50,000-block export verified."
