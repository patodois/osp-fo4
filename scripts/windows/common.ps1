# Helpers for the Windows scripts in this folder (dot-sourced; Windows PowerShell 5.1 or PowerShell 7).
# What they do mirrors the window's argument files (`fo4-view --args`, apps/fo4-view/src/cli.rs) and the
# headless replay (`play_run`, crates/fo4-play/examples/play_run.rs); nothing here reads the game's data.

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

# The game's Data folder: the argument, else FO4_DATA, else Fallout 4 under each Steam library the Steam
# registry keys and libraryfolders.vdf name, else the usual Steam folders. Throws when none holds Fallout4.esm.
function Find-FO4Data([string]$Given) {
    $tried = New-Object System.Collections.Generic.List[string]
    $candidates = New-Object System.Collections.Generic.List[string]
    if ($Given) { $candidates.Add($Given) }
    elseif ($env:FO4_DATA) { $candidates.Add($env:FO4_DATA) }
    else {
        $steams = New-Object System.Collections.Generic.List[string]
        foreach ($k in 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam', 'HKLM:\SOFTWARE\Valve\Steam') {
            $p = (Get-ItemProperty -Path $k -Name InstallPath -ErrorAction SilentlyContinue).InstallPath
            if ($p) { $steams.Add($p) }
        }
        $p = (Get-ItemProperty -Path 'HKCU:\Software\Valve\Steam' -Name SteamPath -ErrorAction SilentlyContinue).SteamPath
        if ($p) { $steams.Add(($p -replace '/', '\')) }
        foreach ($s in @("${env:ProgramFiles(x86)}\Steam", "$env:ProgramFiles\Steam")) { $steams.Add($s) }
        $libraries = New-Object System.Collections.Generic.List[string]
        foreach ($s in $steams) {
            $libraries.Add($s)
            $vdf = Join-Path $s 'steamapps\libraryfolders.vdf'
            if (Test-Path -LiteralPath $vdf) {
                foreach ($m in [regex]::Matches((Get-Content -Raw -LiteralPath $vdf), '"path"\s+"([^"]+)"')) {
                    $libraries.Add(($m.Groups[1].Value -replace '\\\\', '\'))
                }
            }
        }
        foreach ($l in $libraries) { $candidates.Add((Join-Path $l 'steamapps\common\Fallout 4\Data')) }
    }
    foreach ($c in $candidates) {
        if ($tried.Contains($c)) { continue }
        $tried.Add($c)
        if (Test-Path -LiteralPath (Join-Path $c 'Fallout4.esm')) { return (Resolve-Path -LiteralPath $c).Path }
    }
    throw "No Fallout 4 Data folder found (looked in: $($tried -join '; ')). Give it with -Data or FO4_DATA."
}

# An argument file's arguments: one a line, blank lines and lines starting with # left out, as --args reads them.
function Read-ArgLines([string]$Path) {
    @(Get-Content -LiteralPath $Path | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
}

# Writes lines as UTF-8 without a byte order mark, LF line ends (what the Mac's files hold).
function Write-Lines([string]$Path, [string[]]$Lines) {
    $text = ($Lines -join "`n") + "`n"
    [System.IO.File]::WriteAllText($Path, $text, (New-Object System.Text.UTF8Encoding($false)))
}

# The play options a play_run replay takes from the window's argument files: every --play-* option and
# --walk-speed or --run-speed with the values after it, except the window's own options.
$WindowOnly = @('--play-run', '--play-out', '--play-input', '--play-keys', '--play-hud', '--play-record',
    '--play-keys-from', '--play-shots', '--play-shot-every', '--play-shots-between', '--play-from',
    '--play-pad', '--play-pad-no-reset', '--play-keys-after', '--play-waits-rows')
function Get-PlayOptions([string[]]$Lines) {
    $out = New-Object System.Collections.Generic.List[string]
    $take = $false
    foreach ($t in $Lines) {
        if ($t.StartsWith('--')) {
            $take = ($t.StartsWith('--play-') -or $t -eq '--walk-speed' -or $t -eq '--run-speed') -and -not ($WindowOnly -contains $t)
        }
        if ($take) { $out.Add($t) }
    }
    , $out.ToArray()
}

# One command line from arguments, each quoted as the C runtime reads it back.
function Join-CommandLine([string[]]$Arguments) {
    ($Arguments | ForEach-Object {
            if ($_ -ne '' -and $_ -notmatch '[\s"]') { $_ }
            else { '"' + ($_ -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' }
        }) -join ' '
}

# Runs EXE with ARGS, its output and errors to two files; returns the exit code.
function Invoke-Logged([string]$Exe, [string[]]$Arguments, [string]$Log, [string]$Err, [hashtable]$Environment = @{}) {
    $old = @{}
    foreach ($k in $Environment.Keys) { $old[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $Environment[$k]) }
    try {
        $p = Start-Process -FilePath $Exe -ArgumentList (Join-CommandLine $Arguments) -NoNewWindow -Wait -PassThru `
            -RedirectStandardOutput $Log -RedirectStandardError $Err
        $p.ExitCode
    }
    finally {
        foreach ($k in $old.Keys) { [Environment]::SetEnvironmentVariable($k, $old[$k]) }
    }
}

# A file's SHA-256, from .NET. Not Get-FileHash: a Windows PowerShell 5.1 started from PowerShell 7 (its
# Start-Process) inherits PowerShell 7's module path, loads PowerShell 7's Utility module, and has no Get-FileHash.
function Get-Sha256([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = [System.IO.File]::OpenRead((Get-Item -LiteralPath $Path).FullName)
    try { [System.BitConverter]::ToString($sha.ComputeHash($stream)) }
    finally { $stream.Dispose(); $sha.Dispose() }
}

# Whether two files hold the same bytes (both must exist).
function Test-SameFile([string]$A, [string]$B) {
    (Test-Path -LiteralPath $A) -and (Test-Path -LiteralPath $B) -and ((Get-Sha256 $A) -eq (Get-Sha256 $B))
}

# A timeline's timed lines (every line but its header, notes and labels: the second is the second field) up to
# SECONDS, in the file's order.
function Get-TimedLines([string]$Path, [double]$Until) {
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    @(Get-Content -LiteralPath $Path | Where-Object {
            $w = $_.Split("`t")
            $w.Count -ge 2 -and -not (@('osp-run-timeline', 'note', 'label') -contains $w[0]) -and
            [double]::Parse($w[1], $inv) -le $Until
        })
}

# Compares a replay's outputs with a session's, file by file (byte for byte), and play.txt also without the
# lines that hold this machine's timings. Returns the lines "SAME name" / "DIFF name" / "SAME-UNTIMED play.txt".
function Compare-PlayOutputs([string]$Reference, [string]$Replay) {
    $files = 'play-track.txt', 'quest-run-census.txt', 'quest-run-names.txt', 'quest-run-next-blockers.txt',
    'quest-run-next-blockers-names.txt', 'play.txt'
    $pairs = @($files | ForEach-Object { , @((Join-Path $Reference $_), (Join-Path $Replay $_), $_) })
    $pairs += , @("$Reference.timeline", "$Replay.timeline", 'timeline')
    foreach ($p in $pairs) {
        if (Test-SameFile $p[0] $p[1]) { "SAME $($p[2])" } else { "DIFF $($p[2])" }
    }
    $timed = '^seconds:|^cost:| in [0-9.]+ s|s in all|, [0-9.]+ s$'
    $a = Join-Path $Reference 'play.txt'; $b = Join-Path $Replay 'play.txt'
    if ((Test-Path -LiteralPath $a) -and (Test-Path -LiteralPath $b) -and
        ((@(Get-Content -LiteralPath $a | Where-Object { $_ -notmatch $timed }) -join "`n") -ceq
        (@(Get-Content -LiteralPath $b | Where-Object { $_ -notmatch $timed }) -join "`n"))) { 'SAME-UNTIMED play.txt' }
    else { 'DIFF-UNTIMED play.txt' }
}
