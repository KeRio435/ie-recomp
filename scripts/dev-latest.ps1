# Runs the development launcher with the newest of everything, in one command (VS Code task
# "Launcher: newest of everything"):
#   1. git pull of this launcher (branch dev);
#   2. the newest DS test kit: the last successful Windows build of NassCT/ie-recomp-engine (dev);
#   3. the newest 3DS test kit: the last successful build of NassCT/ie-recomp-engine-3ds (ie3-parity);
#   4. scripts\dev.ps1 with both kits, the online server and its own test folder.
# Kits go to ..\kits (next to this repository) and are downloaded again only when a newer build
# exists (the run number is kept in ..\kits\*.run). Needs the GitHub CLI (gh), signed in.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev-latest.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev-latest.ps1 -Dir "..\test-1221" -Branch3ds dev
param(
    [string]$Dir = "..\test-latest",
    [string]$BranchDs = "dev",
    [string]$Branch3ds = "ie3-parity",
    [string]$Server = "https://api.ierecomp.com",
    [switch]$NoPull
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$kits = Join-Path (Split-Path -Parent $repo) "kits"
New-Item -ItemType Directory -Force -Path $kits | Out-Null

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) is needed: https://cli.github.com, then 'gh auth login'."
}

if (-not $NoPull) {
    Write-Host "== Launcher: git pull ($((git -C $repo branch --show-current)))"
    git -C $repo pull --ff-only
    if ($LASTEXITCODE) { throw "git pull failed: commit or stash your changes first." }
}

# The newest run of workflow "Build" on a branch whose given job succeeded. The run itself may still
# be going or fail: a macOS job waiting for a machine must not hide a finished Windows kit.
function Get-LatestRun([string]$Repo, [string]$Branch, [string]$Job) {
    $runs = gh api "repos/$Repo/actions/runs?branch=$Branch&per_page=20" | ConvertFrom-Json
    foreach ($r in $runs.workflow_runs) {
        if ($r.name -ne "Build") { continue }
        $jobs = gh api "repos/$Repo/actions/runs/$($r.id)/jobs" | ConvertFrom-Json
        $ok = $jobs.jobs | Where-Object { $_.name -like $Job -and $_.conclusion -eq "success" }
        if ($ok) { return $r }
    }
    throw "No successful '$Job' build on $Repo ($Branch)."
}

function Update-Kit([string]$Label, [string]$Repo, [string]$Branch, [string]$Job, [string]$Artifact, [string]$Target) {
    $run = Get-LatestRun $Repo $Branch $Job
    $stamp = Join-Path $kits "$Label.run"
    $have = if (Test-Path $stamp) { (Get-Content $stamp -Raw).Trim() } else { "" }
    $dest = Join-Path $kits $Target
    if ($have -eq "$($run.id)" -and (Test-Path $dest)) {
        Write-Host "== ${Label}: up to date (run $($run.id), $($run.head_sha.Substring(0,7)))"
        return
    }
    Write-Host "== ${Label}: downloading run $($run.id) ($($run.head_sha.Substring(0,7)), $($run.created_at))"
    $tmp = Join-Path $kits "$Label.download"
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    gh run download $run.id -R $Repo -n $Artifact -D $tmp
    if ($LASTEXITCODE) { throw "Download of $Artifact failed." }
    Remove-Item -Recurse -Force $dest -ErrorAction SilentlyContinue
    Move-Item $tmp $dest
    Set-Content -Path $stamp -Value $run.id
}

Update-Kit "ds" "NassCT/ie-recomp-engine" $BranchDs "windows*" "dev-kit-windows" "ds-dev"
Update-Kit "3ds" "NassCT/ie-recomp-engine-3ds" $Branch3ds "*windows*" "ie-recomp-kit-3ds-windows-2025" "3ds-dev"

# The 3DS artifact holds a zip: unpack it once per download.
$zip3 = Get-ChildItem (Join-Path $kits "3ds-dev") -Filter "ie-recomp-kit-3ds-windows-*.zip" | Select-Object -First 1
$dir3 = Join-Path $kits "3ds-dev\unpacked"
if ($zip3 -and -not (Test-Path $dir3)) { Expand-Archive $zip3.FullName -DestinationPath $dir3 -Force }
$kit3 = Get-ChildItem $dir3 -Directory | Where-Object { Test-Path (Join-Path $_.FullName "version.txt") } | Select-Object -First 1
if (-not $kit3) { throw "The 3DS kit has no version.txt after unpacking." }

$kitDs = Get-ChildItem (Join-Path $kits "ds-dev") -Recurse -Filter "ie-recomp-kit-*-windows.zip" | Select-Object -First 1
if (-not $kitDs) { throw "The DS kit zip is missing from $kits\ds-dev." }

$env:IE_3DS_KIT_DIR = $kit3.FullName
$env:IE_SERVER_URL = $Server
Write-Host "== DS kit:  $($kitDs.FullName)"
Write-Host "== 3DS kit: $($kit3.FullName)"
Write-Host "== Server:  $Server"
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "dev.ps1") -Kit $kitDs.FullName -Dir $Dir
exit $LASTEXITCODE
