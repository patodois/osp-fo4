<#
.SYNOPSIS
Plays the opening in the window (fo4-view --play-keys with the play preset), keeping one session folder.

.DESCRIPTION
play.ps1 -LocalArgs opening.local.args [-Data DIR] [-Name NAME] [-ShotEvery SECONDS] [-- more window arguments]

The local argument file is yours (the repository keeps no game record ids): one argument a line, as README.md,
"Play the opening", describes. @DATA@ in it (and in a manifest it names whose text holds @DATA@) stands for the
game's Data folder, found from -Data, FO4_DATA or the Steam libraries. The run switches file it names after
--play-run is copied into the session with the session's --timeline, and --play-out is the session's.

Everything goes to build\play\NAME (NAME defaults to the date and time): local.args, preset.args, run.args (what
the window read), record.input (your commands, for replay.ps1), out\ and run.timeline (the run's outputs and
stages), frames.tsv, window.log, window.err, and shots\ with -ShotEvery.

Keys: W A S D move, Shift runs, hold the left mouse button and move the mouse (or the arrow keys) to look, E uses
what the crosshair meets, P pauses, Escape ends the input (the run writes its outputs, then the window closes).

Exit 0 when the window ended by Escape or was closed. If the graphics device is lost (out of memory, a driver
reset), the window closes, the run and the record are written up to that second (the record then ends with
`closed`, so replay.ps1 stops there too), and the script ends with a FAILED line saying why and a non-zero exit.
#>
param(
    [Parameter(Mandatory = $true)][string]$LocalArgs,
    [string]$Data,
    [string]$Name = ('jogar-' + (Get-Date -Format 'yyyyMMdd-HHmmss')),
    [string]$Preset,
    [string]$View,
    [double]$ShotEvery = 0,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
if (-not $Preset) { $Preset = Join-Path $RepoRoot 'apps\fo4-view\presets\play-opening.args' }
if (-not $View) { $View = Join-Path $RepoRoot 'target\fo4-view\release\fo4-view.exe' }
if (-not (Test-Path -LiteralPath $View)) { throw "No viewer at ${View}: build it first (scripts\windows\build.ps1)." }
$dataDir = Find-FO4Data $Data
$session = Join-Path $RepoRoot "build\play\$Name"
New-Item -ItemType Directory -Force (Join-Path $session 'out') | Out-Null
# The same path in the manifest as on the command line, escaped for JSON.
$dataJson = $dataDir.Replace('\', '\\')

# A local file written by play_setup says what your data did not give, one '# missing:' line each (its MISSING.txt):
# the window cannot reach the surface without them, so the play does not start until you add them and remove the lines.
$missing = @(Get-Content -LiteralPath $LocalArgs | Where-Object { $_.StartsWith('# missing:') })
if ($missing.Count -gt 0) {
    $missing | ForEach-Object { Write-Host $_ }
    throw "$LocalArgs still has $($missing.Count) '# missing:' lines (above; MISSING.txt beside it says what each stands for). play_setup could not find them in your data by a rule; the play needs them to start."
}
$lines = @(Read-ArgLines (Resolve-Path -LiteralPath $LocalArgs).Path | ForEach-Object { $_.Replace('@DATA@', $dataDir) })
$local = New-Object System.Collections.Generic.List[string]
$sawOut = $false; $sawRun = $false
for ($i = 0; $i -lt $lines.Count; $i++) {
    $l = $lines[$i]
    if ($l -like '*.json' -and (Test-Path -LiteralPath $l) -and (Get-Content -Raw -LiteralPath $l).Contains('@DATA@')) {
        $m = Join-Path $session 'manifest.json'
        Write-Lines $m @((Get-Content -Raw -LiteralPath $l).Replace('@DATA@', $dataJson).TrimEnd("`r", "`n"))
        $local.Add($m); continue
    }
    if ($l -eq '--play-run' -and $i + 1 -lt $lines.Count) {
        $run = @(Read-ArgLines $lines[$i + 1] | ForEach-Object { $_.Replace('@DATA@', $dataDir) })
        $kept = New-Object System.Collections.Generic.List[string]
        for ($j = 0; $j -lt $run.Count; $j++) { if ($run[$j] -eq '--timeline') { $j++ } else { $kept.Add($run[$j]) } }
        $kept.Add('--timeline'); $kept.Add((Join-Path $session 'run.timeline'))
        Write-Lines (Join-Path $session 'run.args') $kept.ToArray()
        $local.Add('--play-run'); $local.Add((Join-Path $session 'run.args')); $i++; $sawRun = $true; continue
    }
    if ($l -eq '--play-out' -and $i + 1 -lt $lines.Count) {
        $local.Add('--play-out'); $local.Add((Join-Path $session 'out')); $i++; $sawOut = $true; continue
    }
    $local.Add($l)
}
if (-not $sawRun) { throw "$LocalArgs gives no --play-run FILE (the opening's new-game switches)." }
if (-not $sawOut) { $local.Add('--play-out'); $local.Add((Join-Path $session 'out')) }
Write-Lines (Join-Path $session 'local.args') $local.ToArray()
Write-Lines (Join-Path $session 'preset.args') @(Get-Content -LiteralPath $Preset | ForEach-Object { $_.TrimEnd() })

$argv = @('--args', (Join-Path $session 'local.args'), '--args', (Join-Path $session 'preset.args'),
    '--play-record', (Join-Path $session 'record.input'), '--frame-log', (Join-Path $session 'frames.tsv'))
if ($ShotEvery -gt 0) {
    New-Item -ItemType Directory -Force (Join-Path $session 'shots') | Out-Null
    $argv += @('--play-shots', (Join-Path $session 'shots'), '--play-shot-every',
        $ShotEvery.ToString([System.Globalization.CultureInfo]::InvariantCulture))
}
if ($Rest) { $argv += $Rest }
Write-Host "play: $Name; Data $dataDir"
Write-Host "session $session (window.log, window.err); Escape ends the input"
$code = Invoke-Logged $View $argv (Join-Path $session 'window.log') (Join-Path $session 'window.err')
$stages = 0
if (Test-Path -LiteralPath (Join-Path $session 'run.timeline')) {
    $stages = @(Get-Content -LiteralPath (Join-Path $session 'run.timeline') | Where-Object { $_.StartsWith('stage') }).Count
}
Write-Host "ended: $Name, exit $code, stages $stages; replay: scripts\windows\replay.ps1 -Name $Name"
if ($code -ne 0) {
    $err = Join-Path $session 'window.err'
    Get-Content -LiteralPath $err -Tail 15
    # The window's own line when its graphics device was lost (or another render error stopped the drawing).
    $lost = @(Select-String -LiteralPath $err -Pattern '^window: (the graphics device .*): the drawing stops, the run stops' | Select-Object -Last 1)
    if ($lost.Count -gt 0) {
        Write-Host "FAILED: $($lost[0].Matches[0].Groups[1].Value); the window closed, the run and your record were written up to there (exit $code)"
    }
    else { Write-Host "FAILED: the window ended with exit $code (the lines above are the end of window.err)" }
}
exit $code
