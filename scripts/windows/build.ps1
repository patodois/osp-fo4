<#
.SYNOPSIS
Builds what setup.ps1, play.ps1 and replay.ps1 run: the window (apps\fo4-view, release, --features script-event),
play_run and play_setup.

.DESCRIPTION
build.ps1 [-Jobs N]
Needs Rust (rustup, the MSVC toolchain) and the Visual Studio Build Tools' C++ workload. The window goes to
target\fo4-view\release\fo4-view.exe, play_run and play_setup to target\release\examples\. The first build fetches
the crates and takes a long time (about half an hour on a two-core machine); later builds are quicker.
#>
param([int]$Jobs = 0)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
$j = @(); if ($Jobs -gt 0) { $j = @('-j', "$Jobs") }
$old = $env:CARGO_TARGET_DIR
try {
    # cargo writes its progress to stderr; with this script's output captured (`build.ps1 *> build.log`), Windows
    # PowerShell 5.1 turns each such line into an error record, which 'Stop' would make fatal. Exit codes decide.
    $ErrorActionPreference = 'Continue'
    Push-Location (Join-Path $RepoRoot 'apps\fo4-view')
    $env:CARGO_TARGET_DIR = Join-Path $RepoRoot 'target\fo4-view'
    cargo build --locked --release --features script-event --bin fo4-view @j
    if ($LASTEXITCODE -ne 0) { throw "the window's build failed (exit $LASTEXITCODE)" }
    Pop-Location
    Push-Location $RepoRoot
    $env:CARGO_TARGET_DIR = Join-Path $RepoRoot 'target'
    cargo build --locked --release -p fo4-play --example play_run --example play_setup @j
    if ($LASTEXITCODE -ne 0) { throw "the build of play_run and play_setup failed (exit $LASTEXITCODE)" }
}
finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $old
}
Write-Host "built: target\fo4-view\release\fo4-view.exe, target\release\examples\play_run.exe and play_setup.exe"
