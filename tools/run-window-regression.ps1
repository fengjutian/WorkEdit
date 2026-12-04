# The window-level regression, run one script after another.
#
# The editor has thirty-one checks under this folder. Each one of them opens
# the editor, does one thing in the window, and says whether it worked. Run
# them one by one, and the result is a picture of what the window really does.
#
# Why a runner:
#
# 1. The checks take the desktop over: they open windows, move the mouse and
#    type keys. Running them all at once makes them fight each other, so the
#    runner runs them one after another and waits for each one to finish.
# 2. A check that hangs would keep the machine busy forever, so every check
#    has a time limit and the runner kills it when the limit is reached.
# 3. A check that leaves the editor running would make the next one find the
#    wrong window, so the runner closes what the check left behind.
# 4. The result has to be written down: the report says which check passed,
#    which one failed and how long each one took.
#
# Two groups of checks:
#
# - window: the checks that need the desktop. They open the editor and drive
#   it with the mouse and the keyboard.
# - external: the checks that need a real program instead of the desktop
#   (a real language server, a real debugger, a real extension host, a real
#   git). They do not take the desktop over, so they are safe to run while
#   somebody is working.
#
# Usage:
#
#   pwsh -File tools\run-window-regression.ps1                 # the window group
#   pwsh -File tools\run-window-regression.ps1 -Group external # no desktop
#   pwsh -File tools\run-window-regression.ps1 -Filter 'git*'  # only some
#
# The runner never runs a check on its own: it runs them in the order of
# their names and writes the report to .dev-logs\regression.

param(
    # Which checks to run.
    [ValidateSet('window', 'external', 'all')]
    [string]$Group = 'window',

    # Only the checks whose file name matches this pattern.
    [string]$Filter = '*',

    # How long one check may take, in seconds.
    [int]$TimeoutSeconds = 300,

    # Where the report and the logs of the checks are written.
    [string]$ReportDirectory = '',

    # Do not build the editor before the checks.
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$reportDir = if ($ReportDirectory) {
    $ReportDirectory
} else {
    Join-Path $root '.dev-logs\regression'
}
New-Item -ItemType Directory -Force -Path $reportDir | Out-Null

# The checks that drive the window are the ones that look for a window whose
# title ends with the name of the editor. The rest need a real program.
$windowChecks = @()
$externalChecks = @()
foreach ($file in Get-ChildItem -Path $PSScriptRoot -Filter '*-check.ps1' -File | Sort-Object Name) {
    $text = Get-Content -Path $file.FullName -Raw
    if ($text -like '*EndsWith("CodeWeaver")*') {
        $windowChecks += $file
    } else {
        $externalChecks += $file
    }
}

$selected = switch ($Group) {
    'window' { $windowChecks }
    'external' { $externalChecks }
    'all' { $windowChecks + $externalChecks }
}
$selected = @($selected | Where-Object { $_.Name -like $Filter })
if ($selected.Count -eq 0) {
    Write-Output "No check matches '$Filter' in the group '$Group'."
    exit 2
}

Write-Output ("Checks to run: {0} ({1})" -f $selected.Count, $Group)

# The checks open the editor, so it has to be built. The build is skipped when
# the binary is already there and the caller says so.
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
if (-not $SkipBuild) {
    Write-Output 'Building the editor...'
    $env:TEMP = Join-Path $root '.tmp-tests\regression'
    $env:TMP = $env:TEMP
    New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
    Push-Location $root
    try {
        & cargo build -p codeweaver-editor
        if ($LASTEXITCODE -ne 0) {
            Write-Output 'The editor did not build, so no check can run.'
            exit 3
        }
    } finally {
        Pop-Location
    }
} elseif (-not (Test-Path $exe)) {
    Write-Output "The editor is not built yet ($exe). Run without -SkipBuild."
    exit 3
}

# Closes the editor a check left behind, so the next check does not find the
# window of the check before it.
function Stop-StrayEditor {
    Get-Process -Name 'codeweaver-editor' -ErrorAction SilentlyContinue |
        ForEach-Object {
            try { $_.Kill() } catch { }
        }
    Start-Sleep -Milliseconds 300
}

$results = @()
foreach ($check in $selected) {
    $name = $check.BaseName
    $stdout = Join-Path $reportDir "$name.out.log"
    $stderr = Join-Path $reportDir "$name.err.log"
    Write-Output "--- $name"
    Stop-StrayEditor

    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath 'powershell.exe' `
        -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$($check.FullName)`"") `
        -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $finished = $process.WaitForExit($TimeoutSeconds * 1000)
    if (-not $finished) {
        try { $process.Kill() } catch { }
        $watch.Stop()
        $results += [pscustomobject]@{
            name = $name; group = $Group; result = 'timeout'
            seconds = [int]$watch.Elapsed.TotalSeconds; exit = -1; log = $stdout
            assertions = @(); note = ''
        }
        Write-Output ("    timed out after {0}s" -f $TimeoutSeconds)
        continue
    }
    $watch.Stop()
    # The exit code is only there once the process is really done.
    $process.WaitForExit()
    $code = $process.ExitCode
    if ($null -eq $code) { $code = -1 }
    $verdict = if ($code -eq 0) { 'passed' } else { 'failed' }

    # The check writes down what it found, one line per thing it looked at.
    # The exit code says only that something went wrong; the lines say what,
    # and that is what a reader of the report needs.
    $assertions = @()
    $note = ''
    $own = Join-Path $root ".dev-logs\$name.json"
    if (Test-Path $own) {
        try {
            $found = Get-Content -Path $own -Raw -Encoding UTF8 | ConvertFrom-Json
            foreach ($one in @($found.checks)) {
                $assertions += [pscustomobject]@{
                    name = $one.name; ok = [bool]$one.ok; detail = [string]$one.detail
                }
            }
            $note = ("{0} of {1} things it looked at" -f $found.passed, ($found.passed + $found.failed))
        } catch {
            $note = 'the report of the check could not be read'
        }
    } elseif ($verdict -ne 'passed') {
        $note = 'the check stopped before it could write its report'
    }

    $results += [pscustomobject]@{
        name = $name; group = $Group; result = $verdict
        seconds = [int]$watch.Elapsed.TotalSeconds; exit = $code; log = $stdout
        assertions = $assertions; note = $note
    }
    Write-Output ("    {0} ({1}s, exit {2}) {3}" -f $verdict, [int]$watch.Elapsed.TotalSeconds, $code, $note)
}
Stop-StrayEditor

$failed = @($results | Where-Object { $_.result -ne 'passed' })
$stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'

# How many things the checks looked at, and how many of them went wrong.
$looked = 0
$lookedBad = 0
foreach ($result in $results) {
    foreach ($one in @($result.assertions)) {
        $looked += 1
        if (-not $one.ok) { $lookedBad += 1 }
    }
}

$report = Join-Path $reportDir 'report.md'
# The report of the group is written next to the report of the run: two
# groups do not overwrite each other's evidence.
$groupReport = Join-Path $reportDir "report-$Group.md"
$lines = @()
$lines += '# The window-level regression'
$lines += ''
$lines += ("Run at {0}. Group: {1}. {2} checks, {3} passed, {4} failed." -f $stamp, $Group, $results.Count, ($results.Count - $failed.Count), $failed.Count)
$lines += ''
$lines += ("Of the things the checks looked at, {0} went wrong." -f $lookedBad)
$lines += ''
$lines += '## The machine'
$lines += ''
# The session is not a desktop that somebody is sitting at when the runner
# runs the agent as a service. The checks that click with the mouse need
# one, and a check that fails only there is not proof of a fault.
$lines += ('- the session is interactive: {0}' -f [Environment]::UserInteractive)
$lines += ('- the system: {0}' -f [System.Environment]::OSVersion.VersionString)
$lines += ''
$lines += '| check | result | seconds | exit | log |'
$lines += '|---|---|---:|---:|---|'
foreach ($result in $results) {
    $lines += ('| {0} | {1} | {2} | {3} | `{4}` |' -f $result.name, $result.result, $result.seconds, $result.exit, (Split-Path -Leaf $result.log))
}
$lines += ''
if ($failed.Count -gt 0) {
    $lines += '## What failed'
    $lines += ''
    foreach ($result in $failed) {
        $lines += ("### {0} ({1})" -f $result.name, $result.result)
        $lines += ''
        if ($result.note) {
            $lines += $result.note
            $lines += ''
        }
        $bad = @($result.assertions | Where-Object { -not $_.ok })
        if ($bad.Count -gt 0) {
            $lines += '| what it looked at | result | what it saw |'
            $lines += '|---|---|---|'
            foreach ($one in $bad) {
                $lines += ('| {0} | FAILED | {1} |' -f $one.name, $one.detail)
            }
            $lines += ''
        }
        $lines += ('The error output of the check is in `{0}`.' -f (Split-Path -Leaf $result.log))
        $lines += ''
    }
}
[System.IO.File]::WriteAllLines($report, $lines, (New-Object System.Text.UTF8Encoding($false)))
[System.IO.File]::WriteAllLines($groupReport, $lines, (New-Object System.Text.UTF8Encoding($false)))

$json = Join-Path $reportDir 'report.json'
[System.IO.File]::WriteAllText($json, ($results | ConvertTo-Json -Depth 4), (New-Object System.Text.UTF8Encoding($false)))

Write-Output ''
Write-Output ("Report: {0}" -f $report)
Write-Output ("{0} passed, {1} failed." -f ($results.Count - $failed.Count), $failed.Count)
if ($failed.Count -gt 0) {
    exit 1
}
exit 0
