# Update this repository from the newest serenitydock*.zip in Downloads.
#
#   powershell -ExecutionPolicy Bypass -File scripts\update-from-zip.ps1
#
# Stops at the first problem, so a missing or broken zip never leaves the
# repository half updated. Optional: -Zip <path> to use a specific file.

param([string]$Zip)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

if (-not (Test-Path (Join-Path $repo 'Cargo.toml'))) {
    throw "Run this from the serenitydock repository (scripts\update-from-zip.ps1)."
}

$branch = (git -C $repo branch --show-current).Trim()
Write-Host "Branch: $branch"

if (-not $Zip) {
    # The real Downloads folder, also when it was moved (for example into OneDrive).
    $downloads = (New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
    $found = Get-ChildItem -Path $downloads -Filter 'serenitydock*.zip' -File |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $found) {
        throw "No serenitydock*.zip in $downloads. Download it first, or pass -Zip <path>."
    }
    $Zip = $found.FullName
}
Write-Host "Using: $Zip ($((Get-Item $Zip).LastWriteTime))"

Get-Process serenitydock -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process SerenityDock.HwHelper -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$temp = Join-Path $env:TEMP 'sd-new'
if (Test-Path $temp) { Remove-Item $temp -Recurse -Force }
Expand-Archive -Path $Zip -DestinationPath $temp -Force

$source = Join-Path $temp 'serenitydock'
if (-not (Test-Path (Join-Path $source 'Cargo.toml'))) {
    throw "The zip does not contain a serenitydock folder."
}

robocopy $source $repo /E /XD target .git bin obj /NFL /NDL /NJH /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed with code $LASTEXITCODE." }

# Files git tracks that the zip no longer has were removed upstream: remove
# them here too. Untracked files of your own are never touched.
foreach ($file in (git -C $repo ls-files)) {
    if (-not (Test-Path (Join-Path $source $file))) {
        Remove-Item (Join-Path $repo $file) -Force -ErrorAction SilentlyContinue
        Write-Host "Removed (no longer in the project): $file"
    }
}

Remove-Item $temp -Recurse -Force
Write-Host "Updated. Next: cargo build --release --workspace; cargo test --workspace"
