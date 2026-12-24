# Building WitchNotion

The desktop app is a single Rust package at the repository root. The default binary is `editor`. Markdown sync, local storage and motion are enabled in the standard build. Older commands using `experiments/native` or `--features mdsync` no longer apply.

## 1. Get the source

```sh
git clone --recurse-submodules https://github.com/witchscottishfoldcat/WitchNotion.git
cd WitchNotion
git submodule status
```

If you already have a checkout, run `git submodule update --init --recursive` after pulling changes. The pinned [WitchUI](https://github.com/witchscottishfoldcat/WitchUI) submodule provides the native window host. A source ZIP from GitHub may omit its contents.

## 2. Prepare the tools

| Platform | Local development | Packaging |
| --- | --- | --- |
| Apple Silicon Mac | Stable Rust via rustup, Git and Xcode Command Line Tools | Python 3, curl, unzip, lipo, codesign, plutil and hdiutil |
| Windows x64 | Stable MSVC Rust via rustup, Git, Visual Studio C++ Build Tools with the Windows SDK | PowerShell 7, Python 3.11 or newer, Inno Setup 6 with ISCC on PATH or in the standard location |

The Windows build bundles SQLite. macOS uses the system SQLite library. For the formatter and linter, install the Rust components once.

```sh
rustup toolchain install stable --profile minimal --component rustfmt,clippy
rustc +stable -Vv
```

## 3. Run the editor

```sh
cargo +stable run --release --locked
```

This opens your default Vault workspace. To test on disposable data, set `WITCHNOTION_HOME` to a fresh directory before launching. An existing workspace can be open in only one process at a time.

**macOS**

```sh
WITCHNOTION_HOME="$(mktemp -d)" cargo +stable run --release --locked
```

**Windows PowerShell**

```powershell
$env:WITCHNOTION_HOME = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
cargo +stable run --release --locked
Remove-Item Env:WITCHNOTION_HOME
```

## 4. Package a desktop build

### macOS

```sh
bash packaging/macos.sh
bash tools/macos/verify-dmg.sh dist/WitchNotion-*-macOS-arm64.dmg
```

With multiple versions in `dist/`, pass the exact DMG path to the verification script. The script mounts the disk image read-only, copies the app, ejects the image, checks the signature and architecture, and compares two exports with their source files.

To produce the app bundle alone, use `bash platform/macos/build.sh app`. The bundle lives under `target/macos/WitchNotion.app`. This packaging path adds the Skia text renderer to an isolated copy of the WitchUI host. The first build downloads SkiaSharp from NuGet and checks its pinned SHA-256. The app is ad-hoc signed for local testing. It has no Apple Developer ID signature or notarization.

### Windows

Run in a PowerShell 7 session on Windows with an x64 MSVC toolchain.

```powershell
pwsh -File packaging/windows.ps1
```

The script builds the editor, stages sample documents, licenses and the MSVC runtime, then invokes Inno Setup. The per-user installer is unsigned. The `-Smoke` option installs, reinstalls and uninstalls the program in a disposable GitHub Actions runner. Leave it off on a personal machine.

### Windows cross-build from macOS

Install Zig 0.14.1 and make `zig` available on PATH, or set `ZIG` to its absolute path.

```sh
rustup target add x86_64-pc-windows-gnu
bash tools/windows/cross.sh
```

This produces `target/x86_64-pc-windows-gnu/release/editor.exe` and runs Clippy for that target. Native MSVC builds and installer tests run on Windows.

### Output locations

| Output | Default path |
| --- | --- |
| Native executable | `target/release/editor` or `target/release/editor.exe` |
| macOS disk image | `dist/WitchNotion-<version>-macOS-arm64.dmg` |
| Windows installer | `dist/WitchNotion-<version>-Windows-x64-Setup.exe` |

`CARGO_TARGET_DIR` changes the Cargo output directory. On macOS, `WN_STAGE` overrides the app and test staging directory, `WN_SKIA_CACHE` selects the download cache, and `WN_DIST_DIR` selects the DMG output directory. Use absolute paths for overrides. Packaging reads the version from [Cargo.toml](Cargo.toml). Use a separate output directory if you need to keep a previous build of the same version.

## 5. Verify changes

Run these checks from the repository root.

```sh
cargo +stable fmt --all -- --check
cargo +stable build --release --locked --bin editor
cargo +stable test --release --locked --lib
cargo +stable clippy --release --locked --bin editor --lib --tests -- -D warnings
```

Set `WN_SYNC_FIXTURES` to a scratch directory before the large-document tests. The generator writes two Markdown files there. For macOS, use `export WN_SYNC_FIXTURES="$PWD/target/wn-documents"`. In PowerShell, use `$env:WN_SYNC_FIXTURES = Join-Path $PWD 'target/wn-documents'`.

```sh
python3 tools/ci_roundtrip.py
cargo +stable test --release --locked --lib local::tests::synced::large_external_edits_round_trip -- --ignored --exact --nocapture
```

On Windows use `python` if `python3` is unavailable. On macOS, also run the Vim integration test.

```sh
cargo +stable test --release --locked --lib local::tests::synced::vim_real_file_saves -- --ignored --exact
```

[Native editor CI](.github/workflows/native.yml) runs on pushes to main, pull requests and manual dispatch. The workflow publishes tested packages as run artifacts. Publishing a GitHub Release is a separate step. The live update test contacts GitHub and downloads a public installer, so it is excluded from routine CI.

See [native benchmarks](docs/benchmarks/README.md) for window timing and memory measurements.
