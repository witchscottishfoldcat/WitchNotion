<p align="center">
  <img src="experiments/native/artwork/app-icon.png" width="96" alt="WitchNotion cat in a witch hat">
</p>

<h1 align="center">WitchNotion</h1>

<p align="center"><strong>A local-first block editor for macOS and Windows, built in Rust.</strong></p>
<p align="center">
  <a href="https://github.com/witchscottishfoldcat/WitchNotion/actions/workflows/native.yml"><img alt="Native editor CI" src="https://github.com/witchscottishfoldcat/WitchNotion/actions/workflows/native.yml/badge.svg?branch=main"></a>
</p>
<p align="center">
  <a href="#download">Download</a> · <a href="#quick-start">Build from source</a> ·
  <a href="#editing-in-two-apps">Markdown sync</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Write a note in blocks, edit the same text in Vim, then return to WitchNotion to arrange it in columns or link to a particular paragraph. Your workspace lives on your computer. You can write, search and back up your notes offline without an account.

![A garden journal in WitchNotion with side-by-side notes, a nested checklist, a merged table heading and a block link](docs/screenshots/garden-journal.png)

*Development preview. These screenshots show the native macOS app with sample notes. The interface is currently in Simplified Chinese.*

## Download

| macOS · Apple Silicon | Windows · x64 |
| --- | --- |
| [Download WitchNotion 0.6.0 (.dmg)](https://github.com/witchscottishfoldcat/WitchNotion/releases/download/v0.6.0/WitchNotion-0.6.0-macOS-arm64.dmg) | [Download WitchNotion 0.6.0 Setup (.exe)](https://github.com/witchscottishfoldcat/WitchNotion/releases/download/v0.6.0/WitchNotion-0.6.0-Windows-x64-Setup.exe) |

On Mac, drag the app to Applications. On Windows, run Setup and open WitchNotion from Start. The Mac preview is ad-hoc signed without notarization. The Windows installer is unsigned. Read the [installation and verification guide](docs/releases/v0.6.0.md) before installing.

Check for newer versions in **Settings → About & Updates** (设置 → 关于与更新). Startup checks are optional. [Latest release and checksums](https://github.com/witchscottishfoldcat/WitchNotion/releases/latest)

## What you can do

- **Write and rearrange.** Type `/` to insert a block, drag its handle to move it, or select across blocks to format text. Work with nested tasks, quotes, code, formulas, images, columns and tables.
- **Connect your notes.** Nest pages in a tree, reference another page or copy a link to a specific block. Search the current page or the whole workspace.
- **Edit outside the app.** Save ordinary text as UTF-8 Markdown. WitchNotion watches a dedicated folder, imports new files and checks competing edits against the last shared version.
- **Back up and restore.** Create a portable workspace backup, restore into a separate directory and keep the previous workspace available.
- **Adjust the workspace.** Choose an accent color, cover, text size and reading width. Enable reduced motion to skip transitions.

| Personalization | Conflicting edits |
| --- | --- |
| [![Theme colors and cover choices](docs/screenshots/personalization.png)](docs/screenshots/personalization.png) | [![Conflict dialog comparing local and external text and offering to keep both versions](docs/WitchNotion-markdown/M2-M3/conflict.png)](docs/WitchNotion-markdown/M2-M3/conflict.png) |

## Quick start

Install stable Rust, Git and your platform's native build tools. On macOS, install Xcode Command Line Tools. On Windows, use the MSVC Rust toolchain, Visual Studio C++ Build Tools and the Windows SDK.

```sh
git clone --recurse-submodules https://github.com/witchscottishfoldcat/WitchNotion.git
cd WitchNotion
cargo run --manifest-path experiments/native/Cargo.toml --release --locked --features mdsync --bin editor
```

The current editor lives in [experiments/native](experiments/native). The root Cargo manifest builds an earlier GPUI experiment. If you cloned without submodules, run `git submodule update --init --recursive` to fetch the pinned version of [WitchUI](https://github.com/witchscottishfoldcat/WitchUI).

<details>
<summary>Build the macOS demo with the garden journal and large sample documents</summary>

From the repository root, run the following commands with Python 3 and the native tools installed. The first build downloads and verifies the macOS SkiaSharp library. The demo uses a separate workspace named WitchNotion Motion.

```sh
WN_SYNC=1 WN_MOTION_PREVIEW=1 bash experiments/native/markdown/build.sh app
open "dist/WitchNotion Motion.app"
```

</details>

## Editing in two apps

1. Create a page with **⌘N** on macOS or **Ctrl+N** on Windows. Add a paragraph and wait for **已同步到 MD** in the lower-right corner.
2. Click that status, then **打开同步文件夹** (Open sync folder). Open the matching file in your preferred text editor, change a sentence and save. You can also copy an existing `.md` or `.markdown` file into the folder.
3. Return to WitchNotion. Independent changes to separate blocks can merge automatically. If both apps changed the same block, **两份都保留** (Keep both) leaves the external file in place and creates a separate page for your local version.

**Import MD** (`导入 MD`) creates a copy. The app only writes back inside the workspace's `Notes` folder. Sync here means local file synchronization. There is no hosted sync service.

### What to take with you

| What you want to keep | What to copy |
| --- | --- |
| Ordinary text and standard formatting | The Markdown file |
| Published pages, images, block identities and advanced formatting | The entire synchronized `Notes/` directory, including `assets/` and the hidden `.witchnotion/` directory |
| Everything, including unpublished edits, preferences, trash and recovery history | A full `.wnbackup` file from **备份与恢复** (Backup and restore) |

Columns, merged cells, colors and internal links can require more information than standard Markdown carries. Other editors show these sections as readable fenced text. Keep the fence identifiers and numbered boundaries intact when editing. If the app cannot map a change safely, it stops writing that page and asks you to review it.

The default workspace lives under `~/Library/Application Support/WitchNotion Vault` on macOS or `%LOCALAPPDATA%\WitchNotion Vault` on Windows. After a restore, use **Open sync folder** again to find the active copy. Backups contain plaintext notes and history. Store them privately and restore only trusted files.

## Performance

WitchNotion uses native windows and text rendering without an embedded browser. It decodes unchanged blocks near the viewport, retains edited blocks separately and runs file reconciliation off the input path. Animation frames stop when transitions finish.

On an Apple M6 Mac, the 50,000-block document used **13.99 MB at idle**. In the short runs, the 95th percentile for input handling was **0.181 ms**. The same document reached **19.78 MB** during the longer runs.

| Document | Scroll steps | Idle memory | Peak memory | Input P95 | Scroll P95 | Scroll CPU time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 blocks | 180 | 14.14 MB | 17.94 MB | 0.212 ms | 1.641 ms | 182 ms |
| 10,000 blocks | 1,800 | 14.26 MB | 20.91 MB | 0.117 ms | 1.340 ms | 1,551 ms |
| 50,000 blocks | 180 | 13.99 MB | 15.11 MB | 0.181 ms | 1.624 ms | 197 ms |
| 50,000 blocks | 1,800 | 13.99 MB | 19.78 MB | 0.238 ms | 1.291 ms | 1,283 ms |

Each row summarizes three native window runs on macOS. Peak is the largest macOS physical footprint recorded through the jump edits. Other columns are medians across runs. CPU time is cumulative over the scroll segment. Input and scroll timings end when the display update call returns. They exclude monitor latency. Comparable Windows UI timings are still pending.

[Method and reproduction steps](docs/benchmarks/README.md) · [180-step data](docs/benchmarks/short.csv) · [1,800-step data](docs/benchmarks/long.csv)

## Architecture

| Layer | Role | Source |
| --- | --- | --- |
| Native UI | WitchUI 0.9.1 uses AppKit and Core Graphics on macOS, and Win32, Direct2D and DirectWrite on Windows. The editor owns selection, IME composition and interaction state. | [Host](experiments/native/src/host.rs) · [Motion](experiments/native/src/local/transitions.rs) |
| Document model | A compact row index addresses immutable Markdown spans and edited blocks. A height index locates the visible range. The macOS renderer reuses unchanged strips. | [Block store](experiments/native/src/store.rs) · [Rendering](experiments/native/src/local/tiles.rs) |
| Local persistence | The save worker commits edited blocks and the corresponding write-back requests in one SQLite transaction. Search indexes are rebuilt on demand. | [Storage](experiments/native/src/local/storage.rs) |
| Markdown and sync | The codec preserves unchanged source bytes. A worker checks file changes, compares local and external versions with a shared baseline, and verifies replacements. | [Codec](experiments/native/src/markdown) · [Sync](experiments/native/src/local/storage/sync) |
| Recovery | A versioned manifest records file sizes and hashes. Restore verifies the files, database and native blocks in a fresh directory before switching workspaces. | [Backup format and restore](experiments/native/src/local/storage/pack.rs) |

## Development

Run these commands from the repository root to build and test the native editor with the locked dependency graph.

```sh
cd experiments/native
cargo fmt --all -- --check
cargo build --release --locked --features mdsync --bin editor
cargo test --release --locked --features mdsync --lib
cargo clippy --release --locked --features mdsync --bin editor --lib --tests -- -D warnings
```

[Native editor CI](.github/workflows/native.yml) also runs the compiled executable against generated Markdown documents, verifies external edits and write-back after reopening, and exercises Vim saves on macOS. These checks cover native builds and data integrity. Interactive typography, IME candidate placement and animation timing still benefit from hands-on testing.

[Chinese engineering notes](README.zh-CN.md) · [Storage design](docs/WitchNotion-markdown/README.md) · [Third-party notices](experiments/native/licenses) · [Markdown dependencies](experiments/native/markdown/licenses) · [Sync dependencies](experiments/native/markdown/sync-licenses)
