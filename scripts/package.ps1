# Build and package HoodTuber for Windows (x86_64 MSVC)
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    cargo build --release

    $Dist = Join-Path $Root "dist\HoodTuber-Windows"
    if (Test-Path $Dist) { Remove-Item -Recurse -Force $Dist }
    New-Item -ItemType Directory -Path $Dist | Out-Null

    Copy-Item "target\release\hoodtuber.exe" (Join-Path $Dist "hoodtuber.exe")
    Copy-Item -Recurse "character" (Join-Path $Dist "characters")
    Get-ChildItem -Path (Join-Path $Dist "characters") -Directory -Recurse -Filter "plates" | Remove-Item -Recurse -Force
    Get-ChildItem -Path (Join-Path $Dist "characters") -Force -Recurse -Filter ".*" | Remove-Item -Recurse -Force
    Copy-Item "README.md" (Join-Path $Dist "README.md")

    $Zip = Join-Path $Root "dist\HoodTuber-Windows.zip"
    if (Test-Path $Zip) { Remove-Item -Force $Zip }
    Compress-Archive -Path "$Dist\*" -DestinationPath $Zip

    Write-Host "Built $Dist and $Zip"
} finally {
    Pop-Location
}
