# Builds the hardware helper and puts it where serenitydock.exe looks for it:
# a "hwhelper" folder next to the executable.
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1                 # next to target\release\serenitydock.exe
#   powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1 -BuildProfile debug  # next to target\debug\serenitydock.exe
#   powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1 -Runtime win-arm64 -Out dist\hwhelper
#
# Needs the .NET 8 SDK:  winget install Microsoft.DotNet.SDK.8
param(
    [ValidateSet("release", "debug")] [string] $BuildProfile = "release",
    [ValidateSet("win-x64", "win-arm64")] [string] $Runtime = "win-x64",
    [string] $Out = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Out) { $Out = Join-Path $root "target\$BuildProfile\hwhelper" }

dotnet publish (Join-Path $root "helper\SerenityDock.HwHelper") `
    -c Release -r $Runtime --self-contained true `
    -p:PublishSingleFile=true `
    -p:IncludeNativeLibrariesForSelfExtract=true `
    -p:EnableCompressionInSingleFile=true `
    -o $Out
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host ""
Write-Host "Helper built: $Out\SerenityDock.HwHelper.exe"
Write-Host "Register it once with:  serenitydock --install-helper"
