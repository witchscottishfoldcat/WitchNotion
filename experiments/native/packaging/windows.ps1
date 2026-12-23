# PowerShell 7, MSVC, Python 3.11+ and Inno Setup 6. Test in a disposable CI user profile.
param([switch]$Smoke)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/.."
$version = python -c "import tomllib; print(tomllib.load(open('Cargo.toml','rb'))['package']['version'])"
if ($LASTEXITCODE -or $version -notmatch '^\d+\.\d+\.\d+$') {throw "Bad version"}
$compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (!(Test-Path $compiler)) { $compiler = (Get-Command ISCC.exe).Source }
cargo +stable build --locked --release --features mdsync --bin editor
if ($LASTEXITCODE) { throw 'Build failed' }
$target = if ($env:CARGO_TARGET_DIR) {$env:CARGO_TARGET_DIR} else {"$PWD\target"}
$out = "$PWD\..\..\dist"
$stage = Join-Path $target ("setup-"+[guid]::NewGuid())
$resources = "$stage\Resources"
$samples = "$resources\Samples"
New-Item -Force -ItemType Directory -Path "$stage\bin",$samples,$out | Out-Null
Copy-Item "$target\release\editor.exe" "$stage\bin\WitchNotion.exe"
Copy-Item artwork/WitchNotion.ico $stage
Copy-Item -Recurse licenses $resources
Copy-Item markdown/licenses/*,markdown/sync-licenses/* "$resources\licenses"
Copy-Item ../../WitchUI/LICENSE-MIT "$resources\licenses\WitchUI-MIT"
Copy-Item markdown/welcome.md "$samples\01 · 试试完整备份.md"
Copy-Item markdown/garden.json "$samples\02 · 周末的植物园.wnsample"
python markdown/fixtures.py "$samples"
if ($LASTEXITCODE) {throw "Sample generation failed"}
# Redistribute the MSVC runtime alongside the executable for clean machines.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName -Descending | Select-Object -First 1
if (!$crt) {throw 'MSVC redistributable not found'}
Copy-Item "$($crt.FullName)\*.dll" "$stage\bin"
& $compiler "/DVersion=$version" "/DStage=$stage" "/O$out" "$PSScriptRoot\windows.iss"
if ($LASTEXITCODE) { throw 'Installer compilation failed' }
if (!$Smoke) {return}
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Smoke mode is for disposable hosted runners only' }
$setup="$out\WitchNotion-$version-Windows-x64-Setup.exe"
$install="$env:LOCALAPPDATA\Programs\WitchNotion"
$env:WITCHNOTION_HOME="$env:RUNNER_TEMP\installer test workspace"
if (Test-Path $install) {throw 'Expected a clean runner'}
function Invoke-Checked([string]$Program,[string]$Arguments) {
    $proc=Start-Process -FilePath $Program -ArgumentList $Arguments -PassThru
    if (!$proc.WaitForExit(90000) -or $proc.ExitCode -ne 0) {throw "Failed $Program $($proc.ExitCode)"}
}
foreach ($phase in 'install','upgrade') {
    Invoke-Checked $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-'
    $app="$install\bin\WitchNotion.exe"
    $export="$env:RUNNER_TEMP\$phase.md"
    Invoke-Checked $app "--md-export 1 `"$export`""
    if ((Get-FileHash $export).Hash -ne (Get-FileHash markdown/welcome.md).Hash) {throw "Installed editor failed $phase"}
    if ($phase -eq 'install') {Set-Content "$env:WITCHNOTION_HOME\canary.txt" 'Keep me'}
    if (!(Test-Path "$env:WITCHNOTION_HOME\canary.txt")) {throw 'Lost workspace'}
    Write-Host "$phase smoke passed"
}
Invoke-Checked "$install\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
if ((Test-Path $app) -or !(Test-Path "$env:WITCHNOTION_HOME\workspace.sqlite3") -or !(Test-Path "$env:WITCHNOTION_HOME\canary.txt")) {throw 'Uninstall check failed'}
Write-Host 'Uninstall preserved workspace'
