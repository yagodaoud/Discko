# Builds and assembles the installer and the zip in target\packages. Needs Rust and Inno Setup 6.
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
# keeps the builder's folder name out of the executable
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=. --remap-path-prefix=$PWD=discko"
cargo build --release -p app
if ($LASTEXITCODE) { exit 1 }
New-Item -ItemType Directory -Force target\packages | Out-Null
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing: winget install JRSoftware.InnoSetup' }
& $iscc /Qp "/DVersion=$version" windows\discko.iss
if ($LASTEXITCODE) { exit 1 }
Compress-Archive -Force -Path target\release\discko.exe -DestinationPath target\packages\Discko-Windows-Portable.zip
Get-ChildItem target\packages | Select-Object Name, Length
