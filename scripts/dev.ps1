# Runs the launcher in development with a game kit you built yourself (docs/development.md).
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1 -Kit C:\kits\ie-recomp-kit-0.1.58-windows.zip
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1 -Built   # the exe of "npm run tauri build"
#
# -Kit: a kit .zip or an unpacked kit folder (IE_RECOMP_DEV_KIT). Without it, the newest
#       ie-recomp-kit-*-windows.zip in ..\ie-recomp-engine\build\release (or ..\kits, ..\ie2-recomp\build\release).
# The development launcher uses its own folders, laid out like the player's (paths.rs):
# %APPDATA%\IE Recomp Dev (settings, saves, mods, savestates, logs, backups),
# %LOCALAPPDATA%\IE Recomp Dev (cartridge copy, prepared game, kit, web view data) and
# Pictures\IE Recomp Dev (screenshots); never the player's real folders.
# -Dir: everything in this single folder instead (IE_RECOMP_DIR), for a throwaway test.
param(
    [string]$Kit = "",
    [string]$Dir = "",
    [switch]$Built
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

if (-not $Kit) {
    $parent = Split-Path -Parent $root
    $release = @((Join-Path $parent "ie-recomp-engine\build\release"), (Join-Path $parent "kits"),
                 (Join-Path $parent "ie2-recomp\build\release"))
    $found = Get-ChildItem -Path $release -Filter "ie-recomp-kit-*-windows.zip" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $found) { throw "No kit given (-Kit) and no ie-recomp-kit-*-windows.zip in $($release -join ' or ')" }
    $Kit = $found.FullName
}
if (-not (Test-Path -LiteralPath $Kit)) { throw "Kit not found: $Kit" }
$env:IE_RECOMP_DEV_KIT = (Resolve-Path -LiteralPath $Kit).ProviderPath
$env:IE_RECOMP_DEV = "1"
# To test « Report a bug » against your bot locally, set $env:IE_REPORT_URL before running this script.
Write-Host "Kit:     $env:IE_RECOMP_DEV_KIT"
if ($Dir) {
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    $env:IE_RECOMP_DIR = (Resolve-Path -LiteralPath $Dir).ProviderPath
    Write-Host "Folder:  $env:IE_RECOMP_DIR"
} else {
    Remove-Item Env:IE_RECOMP_DIR -ErrorAction SilentlyContinue
    Write-Host "Folders: $(Join-Path $env:APPDATA 'IE Recomp Dev'), $(Join-Path $env:LOCALAPPDATA 'IE Recomp Dev')"
}

Push-Location $root
try {
    if ($Built) {
        $exe = Join-Path $root "src-tauri\target\release\ie2-launcher.exe"
        if (-not (Test-Path -LiteralPath $exe)) { throw "Not built yet: run npm run tauri build" }
        & $exe
    } else {
        if (-not (Test-Path -LiteralPath "node_modules")) {
            npm ci
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
        }
        npm run tauri dev
    }
} finally {
    Pop-Location
}
