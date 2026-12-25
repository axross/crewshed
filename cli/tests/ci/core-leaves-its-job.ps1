# runs the one test of crewshed that cargo ignores, that a core leaves the job it
# was started from, and fails unless it passes. cargo runs a test in a job that lets
# nothing leave, and a hosted runner runs its steps in one, so the WMI service is
# asked to start the built test executable: what it starts is its child and not this
# script's. CI runs this under PowerShell 7 on the Windows hosted runner.
param(
    # the built `windows` test executable of crewshed
    [Parameter(Mandatory = $true)]
    [string] $Test,
    # given to the process that this script has WMI make, and by nothing else: the
    # folder that it writes what the test said to
    [string] $Report,
    # and this script's temporary folder, where the test makes its root
    [string] $Temp
)

$ErrorActionPreference = 'Stop'

if ($Report) {
    # the process that WMI makes has an environment of its own
    $env:TEMP = $Temp
    $env:TMP = $Temp
    $output = Join-Path $Report 'output.txt'
    try {
        & $Test --ignored --exact a_core_leaves_a_job_that_lets_it_and_outlives_the_job *> $output
        $code = $LASTEXITCODE
    }
    catch {
        $_ | Out-File -LiteralPath $output -Append
        $code = 1
    }
    # moved into place, so it is never read half written
    $partial = Join-Path $Report 'status.partial'
    Set-Content -LiteralPath $partial -Value $code
    Move-Item -LiteralPath $partial -Destination (Join-Path $Report 'status.txt')
    exit 0
}

$Test = (Resolve-Path -LiteralPath $Test).Path
# no backslash at the end, which would escape the quote after it on a command line
$Temp = [System.IO.Path]::GetTempPath().TrimEnd('\')
$Report = Join-Path $Temp "crewshed-leave-job-$PID"
New-Item -ItemType Directory -Path $Report | Out-Null
try {
    $line = '"{0}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{1}" -Test "{2}" -Report "{3}" -Temp "{4}"' -f
        (Get-Process -Id $PID).Path, $PSCommandPath, $Test, $Report, $Temp
    $made = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $line }
    if ($made.ReturnValue -ne 0) {
        throw "WMI made no process; it answered $($made.ReturnValue)."
    }

    $deadline = [DateTime]::UtcNow.AddMinutes(3)
    do {
        Start-Sleep -Milliseconds 500
        $running = Get-Process -Id $made.ProcessId -ErrorAction SilentlyContinue
    } while ($running -and [DateTime]::UtcNow -lt $deadline)
    if ($running) {
        $running.Kill($true)
    }

    $output = Join-Path $Report 'output.txt'
    if (Test-Path -LiteralPath $output) {
        Get-Content -LiteralPath $output
    }
    if ($running) {
        throw 'The test did not end within 3 minutes.'
    }
    $status = Join-Path $Report 'status.txt'
    if (-not (Test-Path -LiteralPath $status)) {
        throw 'The process that WMI made wrote no exit code.'
    }
    $code = (Get-Content -LiteralPath $status -Raw).Trim()
    if ($code -ne '0') {
        throw "The test ended with code $code."
    }
    if (-not (Select-String -LiteralPath $output -Pattern 'test result: ok\. 1 passed' -Quiet)) {
        throw 'The test did not run.'
    }
}
finally {
    # what cannot be removed must not hide why the test failed
    Remove-Item -LiteralPath $Report -Recurse -Force -ErrorAction SilentlyContinue
}
