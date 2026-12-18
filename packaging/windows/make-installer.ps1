# Stages the files and builds the MSI and the portable zip: packaging/windows/make-installer.ps1 -Version 0.0.1
# Needs a release build (cargo build --release -p otfft-bench-app), THIRD-PARTY-LICENSES.txt in the repository
# root, and WiX 5.0.2 with its UI extension (D96):
#   dotnet tool install --global wix --version 5.0.2
#   wix extension add --global WixToolset.UI.wixext/5.0.2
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

# a portable archive of the program files
Compress-Archive -Force -Path "$stage\*" -DestinationPath (Join-Path $root "dist\$name-portable.zip")

# The license page wants Rich Text: paragraphs at blank lines, \ { } escaped, other characters as \uN?.
function ConvertTo-Rtf([string]$text) {
    $sb = New-Object System.Text.StringBuilder
    [void]$sb.Append('{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 ')
    $paras = ($text -replace "`r`n", "`n") -split "`n`n"
    for ($i = 0; $i -lt $paras.Count; $i++) {
        if ($i -gt 0) { [void]$sb.Append('\par\par ') }
        $lines = $paras[$i].Trim("`n") -split "`n"
        for ($j = 0; $j -lt $lines.Count; $j++) {
            if ($j -gt 0) { [void]$sb.Append(' ') }
            foreach ($c in $lines[$j].Trim().ToCharArray()) {
                if ('\{}'.Contains($c)) { [void]$sb.Append('\').Append($c) }
                elseif ([int]$c -lt 128) { [void]$sb.Append($c) }
                else {
                    # RTF wants the UTF-16 code unit as a signed 16-bit number
                    $v = [int]$c; if ($v -gt 32767) { $v -= 65536 }
                    [void]$sb.Append('\u').Append($v).Append('?')
                }
            }
        }
    }
    [void]$sb.Append('}')
    $sb.ToString()
}
$rtf = Join-Path $stage 'license.rtf'
Set-Content -Path $rtf -Value (ConvertTo-Rtf (Get-Content -Raw (Join-Path $root 'LICENSE'))) -Encoding ascii -NoNewline

$msi = Join-Path $root "dist\$name.msi"
& wix build (Join-Path $PSScriptRoot 'otfft-bench.wxs') -arch x64 -ext WixToolset.UI.wixext `
    -d "Version=$Version" -d "SourceDir=$stage" `
    -d "IconFile=$(Join-Path $root 'packaging\icons\otfft-bench.ico')" -d "LicenseRtf=$rtf" -o $msi
if ($LASTEXITCODE -ne 0) { throw "wix build failed: $LASTEXITCODE (WiX 5.0.2 and WixToolset.UI.wixext/5.0.2 needed)" }
Get-ChildItem (Join-Path $root 'dist') -File | Select-Object Name, Length
