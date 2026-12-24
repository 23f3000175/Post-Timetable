# Builds the app, adds the .NET runtime it needs, and makes the installer.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (Test-Path out) { Remove-Item out -Recurse -Force }

dotnet publish App -c Release -o out
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

# Take the runtime from the installed SDK: the newest .NET 10 that has both parts.
$dotnet = Split-Path (Get-Command dotnet).Source
$version = Get-ChildItem "$dotnet\shared\Microsoft.WindowsDesktop.App" -Directory |
    Where-Object { $_.Name -match '^10\.\d+\.\d+$' -and (Test-Path "$dotnet\shared\Microsoft.NETCore.App\$($_.Name)") -and (Test-Path "$dotnet\host\fxr\$($_.Name)") } |
    Sort-Object { [version]$_.Name } | Select-Object -Last 1 -ExpandProperty Name
if (-not $version) { throw 'Install the .NET 10 SDK first.' }
foreach ($part in 'host\fxr', 'shared\Microsoft.NETCore.App', 'shared\Microsoft.WindowsDesktop.App') {
    New-Item "out\runtime\$part" -ItemType Directory -Force | Out-Null
    Copy-Item "$dotnet\$part\$version" "out\runtime\$part\$version" -Recurse
}
foreach ($notice in 'LICENSE.txt', 'ThirdPartyNotices.txt') { if (Test-Path "$dotnet\$notice") { Copy-Item "$dotnet\$notice" out\runtime } }
Copy-Item App\Assets\OFL.txt out\Barlow-font-license.txt

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
if (-not (Test-Path $makensis)) { throw 'Install NSIS first: https://nsis.sourceforge.io/Download' }
New-Item dist -ItemType Directory -Force | Out-Null
& $makensis /V2 installer.nsi
if ($LASTEXITCODE -ne 0) { throw 'The installer could not be made.' }
Write-Host "Done: dist\PostTimetable-Setup.exe (with .NET $version)"
