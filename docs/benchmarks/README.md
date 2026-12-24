# Native editor measurements

[Short runs](short.csv) · [Long runs](long.csv) · [Window driver](../../tools/macos/benchmark.inc) · [Measurement script](../../tools/bench.py)

These are measurements of the macOS editor, not a performance target for every machine. The test uses a native application window and a separate temporary workspace for each trial. The Windows build runs the same document integrity tests in CI. We have no equivalent Windows window-timing data yet.

## Setup

- Apple M6, macOS 27.2.1, arm64, Rust 1.100.1, release profile. The tested repository revision was [6459959](https://github.com/witchscottishfoldcat/WitchNotion/commit/6459959f5399df6601f9daf0b7e267445a9af4ea).
- One 1,190 × 785 point window. The macOS measurement host uses the Skia text mode with optical alignment. The default Cargo build uses the standard WitchUI host.
- [Generated UTF-8 documents](../../tools/fixtures.py) with headings, CJK paragraphs, emoji, inline formatting, nested checklists, quotations, tables, code, links and numbered lists. Files contain 10,000 or 50,000 top-level blocks. They represent text-heavy notes, not image-heavy workspaces.
- Three rounds per size and workload. Document order alternates between rounds. The Markdown sync worker is active. Screenshot capture is off.

## What a trial does

1. Launch the editor with a new workspace and one Markdown source. Wait for the native test window to be ready.
2. Insert the character `测` and press Backspace alternately for 90 operations. Verify that the original heading is back.
3. Send 180 or 1,800 scroll events, reversing direction halfway. Each step requests a display update and schedules the next step after 1/60 of a second.
4. Jump to two distant positions, edit the text and close the window. Reopen the workspace and verify the first heading and the final paragraph.
5. Check the block count and the sparse edits in SQLite. Compare the original, the exported copy and the file published to `Notes/` against their expected bytes.

## How to read the CSV files

| Column | Measurement |
| --- | --- |
| `first_idle_ms`, `reopen_idle_ms` | Process launch to the test host's first idle signal, including its startup wait |
| `idle_MB` | macOS physical footprint at that signal in decimal MB |
| `peak_MB` | Lifetime maximum physical footprint sampled after the jump edits, before close |
| `scroll_cpu_ms` | Process CPU time across the entire scrolling segment, including work on background threads |
| `input_p50_ms`, `input_p95_ms` | Native text insertion or Backspace through the return of the display update call |
| `scroll_p50_ms`, `scroll_p95_ms` | Native scroll event through the display update, excluding the delay between events |
| `reopen_peak_MB` | Peak footprint of the separate reopen process |

The main README uses the median of the three per-trial input and scroll percentiles, and the largest observed peak across each set of three trials. Input timings exclude hardware delivery, display scanout and the later file write. Peak figures do not cover shutdown, backups or external whole-document replacement. Large images, window scale and platform caches can change the result.

## Reproduce on macOS

From the repository root with the WitchUI submodule initialized, Python 3, stable Rust and Xcode Command Line Tools installed, run the following commands in a graphical session.

```sh
export ROUNDS=3
bash platform/macos/build.sh test
python3 tools/bench.py
python3 tools/bench.py --long
```

The script writes `short.csv`, `long.csv` and per-trial logs under `target/macos/` at the repository root. The initial build fetches the pinned SkiaSharp macOS package and checks its SHA-256 digest. Each trial uses a disposable copy of the fixtures.

[Previous editor measurements](https://github.com/witchscottishfoldcat/WitchNotion/blob/896b657b0f0eb472e7dbbceacf7e3b5899e65e6e/docs/WitchNotion-markdown/M4-M5/compare-long.csv) include peaks above 23 MB. A single run under 20 MB should not be read as a fixed memory budget.
