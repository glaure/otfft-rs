# Stages the files and builds the installer: packaging/windows/make-installer.ps1 -Version 0.0.1
# Needs a release build (cargo build --release -p otfft-bench-app) and THIRD-PARTY-LICENSES.txt in the repository root.
param([Parameter(Mandatory = $true)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$name = "otfft-bench-$Version-windows-x86_64"
$stage = Join-Path $root "dist\$name"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $root 'target\release\otfft-bench.exe') $stage
Copy-Item (Join-Path $root 'target\release\otfft-bench-cli.exe') $stage
Copy-Item (Join-Path $root 'LICENSE') $stage
Copy-Item (Join-Path $root 'THIRD-PARTY-LICENSES.txt') $stage
$iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
if (-not $iscc) { $iscc = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe' }
& $iscc "/DAppVersion=$Version" "/DSourceDir=$stage" "/DOutputName=$name-setup" (Join-Path $PSScriptRoot 'otfft-bench.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed: $LASTEXITCODE" }
# a portable archive next to the installer
Compress-Archive -Force -Path "$stage\*" -DestinationPath (Join-Path $root "dist\$name-portable.zip")
Get-ChildItem (Join-Path $root 'dist') -File | Select-Object Name, Length
