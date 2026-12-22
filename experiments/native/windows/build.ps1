$ErrorActionPreference = "Stop"
$priorPath = $env:PATH
$priorCC = $env:CC_x86_64_pc_windows_gnu
$priorAR = $env:AR_x86_64_pc_windows_gnu
$priorTarget = $env:CARGO_TARGET_DIR
Push-Location (Join-Path $PSScriptRoot "..")
try {
    $root = (Resolve-Path "..\..").Path
    $env:CARGO_TARGET_DIR = Join-Path $root "target\native\rust"
    $env:PATH = "$PSScriptRoot;$priorPath"
    $env:CC_x86_64_pc_windows_gnu = Join-Path $PSScriptRoot "cc.cmd"
    $env:AR_x86_64_pc_windows_gnu = Join-Path $PSScriptRoot "ar.cmd"
    cargo build --locked --release --target x86_64-pc-windows-gnu
    if ($LASTEXITCODE) { throw "Rust build failed" }
    New-Item -ItemType Directory -Force (Join-Path $root "dist") | Out-Null
    $lib = Join-Path $env:CARGO_TARGET_DIR "x86_64-pc-windows-gnu\release\libwitch_native.a"
    $exe = Join-Path $root "dist\WitchNotion WitchUI.exe"
    zig c++ -target x86_64-windows-gnu -std=c++17 -Os -fno-exceptions -fno-rtti "-Wl,--subsystem,windows" windows/main.cpp $lib -lshell32 -ldwrite -ld2d1 -limm32 -luserenv -lws2_32 -lbcrypt -lntdll -luser32 -lgdi32 -lapi-ms-win-core-synch-l1-2-0 -o $exe
    if ($LASTEXITCODE) { throw "Windows link failed" }
    Write-Output $exe
} finally {
    $env:PATH = $priorPath
    $env:CC_x86_64_pc_windows_gnu = $priorCC
    $env:AR_x86_64_pc_windows_gnu = $priorAR
    $env:CARGO_TARGET_DIR = $priorTarget
    Pop-Location
}
