#!/bin/bash
# Prepare isolated experiment trees and alternate cases to avoid fixed order.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
work="$root/target/cg-compact"
python3 "$root/experiments/coregraphics-low/prepare.py"
python3 "$here/prepare.py"
cd "$work"
mkdir -p results code-run/results all-code/results
cp "$here/measure.py" run.py
cp "$here/check.sha256" results/check.sha256
cp "$here/code.sha256" code-run/results/check.sha256
cp "$here/only.sha256" all-code/results/check.sha256
for v in base compact; do
    folder="$work"
    if [ "$v" = base ]; then folder="$root/target/cg-low"; fi
    (
        cd "$folder"
        cargo build --release --locked --bin witch-cg --features probe
        cp target/release/witch-cg "$work/$v"
        cargo build --release --locked --bin witch-cg --features code-probe
        cp target/release/witch-cg "$work/code-run/$v"
    )
done
for i in 1 2 3 4 5; do
    for path in . code-run; do
        (
            cd "$path"
            if [ $((i % 2)) -eq 1 ]; then
                python3 "$work/run.py" "base:chunk:r$i" "compact:chunk:r$i"
            else
                python3 "$work/run.py" "compact:chunk:r$i" "base:chunk:r$i"
            fi
        )
    done
done
python3 "$here/code_only.py"
python3 "$here/summarize.py"
