<#
.SYNOPSIS
Replays a play.ps1 session's record headless with play_run and compares the outputs with the session's.

.DESCRIPTION
replay.ps1 [-Name NAME] [-Record FILE] [-Reference DIR] [-Tag replay] [-PlayRun EXE] [-Sessions DIR]

With no -Name, the newest session in build\play (or -Sessions DIR). play_run gets the session's manifest (the first line of its
local.args), the record (record.input, or -Record), the play options the window read (local.args and preset.args:
every --play-* option and --walk-speed or --run-speed, not the window's own) and the session's run switches
(run.args, with the replay's own --timeline). Outputs go to build\play\NAME\TAG (+ TAG.timeline, TAG.log, TAG.err),
then each output is compared byte for byte with the session's (out\ and run.timeline, or -Reference DIR with
DIR.timeline beside it), play.txt also without the lines holding this machine's timings.

The last line says REPLAY NAME: SAME (exit 0), DIFF (exit 1) or CUT (exit 2). CUT: the window stopped the session's
run without Escape (its graphics device lost, the window closed) and the record does not end with `closed` at that
second (records made before it did), so the replay goes on past it; the timeline up to the stop and the track are
compared, the other files count what came after and are not. A record that ends with `closed` replays to the same
stop and compares as any other. Runs in Windows PowerShell 5.1 and PowerShell 7.
#>
param(
    [string]$Name,
    [string]$Record,
    [string]$Reference,
    [string]$Tag = 'replay',
    [string]$PlayRun,
    [string]$Sessions
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
$root = if ($Sessions) { $Sessions } else { Join-Path $RepoRoot 'build\play' }
if (-not $Name) {
    $newest = Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'record.input') } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $newest) { throw "No session with a record in ${root}: play one with play.ps1 first, or give -Name." }
    $Name = $newest.Name
    Write-Host "replaying the newest session: $Name"
}
$session = Join-Path $root $Name
if (-not $PlayRun) { $PlayRun = Join-Path $RepoRoot 'target\release\examples\play_run.exe' }
if (-not (Test-Path -LiteralPath $PlayRun)) { throw "No play_run at ${PlayRun}: build it first (scripts\windows\build.ps1)." }
if (-not $Record) { $Record = Join-Path $session 'record.input' }
if (-not $Reference) { $Reference = Join-Path $session 'out'; $refTimeline = Join-Path $session 'run.timeline' }
else { $refTimeline = "$Reference.timeline" }

$local = @(Read-ArgLines (Join-Path $session 'local.args'))
$opts = Get-PlayOptions ($local + @(Read-ArgLines (Join-Path $session 'preset.args')))
$run = @(Read-ArgLines (Join-Path $session 'run.args'))
$kept = New-Object System.Collections.Generic.List[string]
for ($j = 0; $j -lt $run.Count; $j++) { if ($run[$j] -eq '--timeline') { $j++ } else { $kept.Add($run[$j]) } }
$out = Join-Path $session $Tag
New-Item -ItemType Directory -Force $out | Out-Null
Write-Lines "$out.opts" $opts
$argv = @($local[0], $Record) + $opts + @($out, '--') + $kept.ToArray() + @('--timeline', "$out.timeline")
$t0 = Get-Date
$code = Invoke-Logged $PlayRun $argv "$out.log" "$out.err"
$secs = [math]::Round(((Get-Date) - $t0).TotalSeconds, 1)
$stages = @(Get-Content -LiteralPath "$out.timeline" -ErrorAction SilentlyContinue | Where-Object { $_.StartsWith('stage') })
Write-Host "$Name-$Tag exit $code in $secs s; stages $($stages.Count)"
if ($code -ne 0) { Get-Content -LiteralPath "$out.err" -Tail 15; exit $code }

# Compare-PlayOutputs reads REF.timeline beside the folder: give it the session's.
$cmp = @(Compare-PlayOutputs $Reference $out)
if ($refTimeline -ne "$Reference.timeline") {
    $same = Test-SameFile $refTimeline "$out.timeline"
    $cmp = @($cmp | ForEach-Object { if ($_ -like '* timeline') { if ($same) { 'SAME timeline' } else { 'DIFF timeline' } } else { $_ } })
}
Write-Lines "$out.cmp" $cmp
$cmp | ForEach-Object { Write-Host $_ }
$all = @($cmp | Where-Object { $_ -match '^(SAME|DIFF) ' })
$diff = @($all | Where-Object { $_.StartsWith('DIFF ') } | ForEach-Object { $_.Substring(5) })
$untimed = $cmp -contains 'SAME-UNTIMED play.txt'
if ($diff.Count -eq 0 -or (($diff.Count -eq 1) -and ($diff[0] -eq 'play.txt') -and $untimed)) {
    Write-Host "REPLAY ${Name}: SAME ($($all.Count - $diff.Count) of $($all.Count) files byte for byte, play.txt the same without timings)"
    exit 0
}
# The window stopped the run without Escape and the record does not say where: compare up to the stop.
$refPlay = Join-Path $Reference 'play.txt'
$stopped = (Test-Path -LiteralPath $refPlay) -and (Select-String -LiteralPath $refPlay -SimpleMatch 'play: input stopped the run' -Quiet)
$closed = Select-String -LiteralPath $Record -Pattern '^\s*[0-9.eE+-]+\s+closed\s*$' -Quiet
if ($stopped -and -not $closed -and (Test-Path -LiteralPath $refTimeline) -and (Test-Path -LiteralPath "$out.timeline")) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $live = Get-TimedLines $refTimeline ([double]::MaxValue)
    $cut = ($live | ForEach-Object { [double]::Parse($_.Split("`t")[1], $inv) } | Measure-Object -Maximum).Maximum
    $tl = if (((Get-TimedLines "$out.timeline" $cut) -join "`n") -ceq ($live -join "`n")) { 'SAME' } else { 'DIFF' }
    $track = if ($cmp -contains 'SAME play-track.txt') { 'SAME' } else { 'DIFF' }
    $at = $cut.ToString('0.000', $inv)
    [System.IO.File]::AppendAllText("$out.cmp", "CUT $at timeline $tl track $track`n")
    if ($tl -eq 'SAME' -and $track -eq 'SAME') {
        Write-Host "REPLAY ${Name}: CUT at $at s: the window stopped this run without Escape and its record does not say where, so the replay goes on past it; up to there the timeline and the track are the same; the other files count what came after and are not compared"
        exit 2
    }
    Write-Host "REPLAY ${Name}: DIFF before the cut at $at s (timeline $tl, track $track): the window stopped this run without Escape"
    exit 1
}
Write-Host "REPLAY ${Name}: DIFF ($($all.Count - $diff.Count) of $($all.Count) files the same; differ: $($diff -join ' '))"
exit 1
