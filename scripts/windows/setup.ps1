<#
.SYNOPSIS
Writes the opening's local files from your own game data (play_setup), outside the repository.

.DESCRIPTION
setup.ps1 [-Data DIR] [-Out DIR] [-AcceptUnmeasured]

Runs target\release\examples\play_setup.exe (built by build.ps1) on the game's Data folder (from -Data, FO4_DATA or
the Steam libraries, as play.ps1 finds it; only read) and writes into -Out (default
%LOCALAPPDATA%\osp-fo4\opening, which must lie outside the game's folder and outside any Git repository):
manifest.json, opening.local.args, opening.run.args, MISSING.txt, setup.txt and out\. Run it again after the game
updates; the same data gives the same files.

What it cannot write is in MISSING.txt and in opening.local.args as '# missing:' lines; play.ps1 refuses to start
while they are there (README.md, "Run on Windows").
#>
param(
    [string]$Data,
    [string]$Out = (Join-Path $env:LOCALAPPDATA 'osp-fo4\opening'),
    [switch]$AcceptUnmeasured
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
$exe = Join-Path $RepoRoot 'target\release\examples\play_setup.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "No play_setup at ${exe}: build it first (scripts\windows\build.ps1)." }
$dataDir = Find-FO4Data $Data
$argv = @($dataDir, $Out)
if ($AcceptUnmeasured) { $argv += '--accept-unmeasured' }
& $exe @argv
if ($LASTEXITCODE -ne 0) { throw "play_setup refused (exit $LASTEXITCODE): the line above says why." }
Write-Host "next: read $(Join-Path $Out 'MISSING.txt'); then scripts\windows\play.ps1 -LocalArgs $(Join-Path $Out 'opening.local.args')"
