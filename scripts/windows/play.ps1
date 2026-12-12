<#
.SYNOPSIS
Plays the opening in the window (fo4-view --play-keys with the play preset), keeping one session folder.

.DESCRIPTION
play.ps1 -LocalArgs opening.local.args [-Data DIR] [-Name NAME] [-ShotEvery SECONDS] [-Situation FILE] [-Measured [-MeasuredLocal FILE]] [-Rest WINDOW_ARGUMENT]

-Rest gives the window more arguments, for example -Rest --debug-walk-lines. Use -Rest, not a bare `--`: started as
`powershell -File play.ps1 ...` (Start-Process, a shortcut), Windows PowerShell 5.1 reads `--` as a parameter with an
empty name and stops with AmbiguousParameter (the W1 session on Windows); `-Rest VALUE` binds there. From a PowerShell
prompt (`.\scripts\windows\play.ps1 ...`) -Rest takes several: -Rest '--debug-walk-lines','--play-hud'.

The local argument file is yours (the repository keeps no game record ids): one argument a line, as README.md,
"Play the opening", describes. @DATA@ in it (and in a manifest it names whose text holds @DATA@) stands for the
game's Data folder, found from -Data, FO4_DATA or the Steam libraries. The run switches file it names after
--play-run is copied into the session with the session's --timeline, and --play-out is the session's.

Everything goes to build\play\NAME (NAME defaults to the date and time): local.args, preset.args, run.args (what
the window read), record.input (your commands, for replay.ps1), out\ and run.timeline (the run's outputs and
stages), frames.tsv, window.log, window.err, and shots\ with -ShotEvery.

-Measured adds --measured to the run's switches (spec/play.md, The measured preset): every rule the registry marks
supported that has a switch is on, nothing pending or observed; the window's title and first play: line say so, and every output
starts with MEASURED lines. The models it turns on need values that name your game's records: the player's base
(--player-base EDITOR_ID), the actor-value store's six --actor-value-role lines and the damage model's
--damage-resist-av. play_setup does not find them by a rule (its MISSING.txt); -MeasuredLocal FILE adds the ones your
run switches lack, one argument a line, from a file of yours. Without them those models stay off and the window's
first lines say which.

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
    [string]$Situation,
    [switch]$Measured,
    [string]$MeasuredLocal,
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
# -Situation FILE (spec/play.md, Jumping to a situation; a test aid, never game behaviour): the file is copied into the
# session's situation\ folder under its own name (the title and every output name it) and given to the window as
# --play-situation. A file with a `start` line gives the start cell, the eye and the
# look, so the local file's missing start (play_setup's MISSING.txt) does not stop it; the run's start comes from it.
$jumpStart = $null
if ($Situation) {
    $sitLines = @(Get-Content -LiteralPath $Situation | ForEach-Object { $_.Trim() })
    $startLine = @($sitLines | Where-Object { $_ -match '^start\s' } | Select-Object -First 1)
    $cellLine = @($sitLines | Where-Object { $_ -match '^cell\s' } | Select-Object -First 1)
    if ($startLine.Count -gt 0) {
        $w = $startLine[0] -split '\s+'
        $inv = [System.Globalization.CultureInfo]::InvariantCulture
        $cell = ($w[1] -split '/')[0]
        if ($cellLine.Count -gt 0) { $cell = (($cellLine[0] -split '\s+')[1] -split '/')[0] }
        $x = [double]::Parse($w[2], $inv)
        $jumpStart = @($cell, '--eye', "$($w[2]),$($w[3]),$($w[4])", '--look', "$(($x + 1).ToString($inv)),$($w[3]),$($w[4])")
        $missing = @($missing | Where-Object { -not $_.StartsWith("# missing: the local file's start cell") })
    }
}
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
        if ($Measured) {
            $kept.Add('--measured')
            if ($MeasuredLocal) { foreach ($ml in @(Read-ArgLines (Resolve-Path -LiteralPath $MeasuredLocal).Path)) { $kept.Add($ml) } }
        }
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
if ($Situation) {
    # Its own file name, kept (W2): the window's title and the outputs' JUMP lines name the file. Sessions from before
    # W2 hold situation.txt; replay.ps1 takes the path from the session's local.args, so they replay as they are.
    $sitDir = Join-Path $session 'situation'
    New-Item -ItemType Directory -Force $sitDir | Out-Null
    $sitCopy = Join-Path $sitDir (Split-Path -Leaf $Situation)
    Copy-Item -LiteralPath $Situation -Destination $sitCopy
    # No start cell in the local file (play_setup leaves it out): the situation's, with an eye and a look the window
    # replaces by the start's point and heading.
    if ($jumpStart -and $local.Count -ge 3 -and $local[2].StartsWith('--')) { $local.InsertRange(2, [string[]]$jumpStart) }
    $local.Add('--play-situation'); $local.Add($sitCopy)
    Write-Host "JUMP: $Situation (a test aid, not game behaviour); every output of this session says so"
}
if ($MeasuredLocal -and -not $Measured) { throw "-MeasuredLocal goes with -Measured." }
if ($Measured) { Write-Host "MEASURED: the run's switches get --measured (measured rules only; every output of this session says so)" }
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
