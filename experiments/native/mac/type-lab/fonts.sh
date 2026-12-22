#!/bin/bash
set -eu
mkdir -p "$1"
cd "$1"
fetch() {
  local file="${1##*/}"
  if [[ ! -f "$file" ]]; then
    curl --fail --location --retry 2 "https://raw.githubusercontent.com/adobe-fonts/source-han-sans/release/$1" -o "$file.tmp"
    echo "$2  $file.tmp" | shasum -a 256 -c -
    mv "$file.tmp" "$file"
  fi
  echo "$2  $file" | shasum -a 256 -c -
}
fetch LICENSE.txt fcac737e761ec63dbfbdce11030a1780161920d80315edba9c8beff1c2bac5a2
fetch SubsetOTF/CN/SourceHanSansCN-Regular.otf e2bc8a2e7f37474b774fff8db758681ece40bb6947a90d571bce9dd60671a8e4
fetch SubsetOTF/CN/SourceHanSansCN-Bold.otf 62383707c086a32f3afd5e293f34c7eff64c7fea31f579fdc6cbe34d920519a6
