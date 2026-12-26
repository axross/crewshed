# reads back the security descriptor of a live control pipe that the debug
# helper or the core opens, and fails unless it grants the current user alone;
# docs/core/foreground-instance.md describes the test. CI runs it under PowerShell 7 on
# the Windows hosted runner.
param(
    [Parameter(Mandatory = $true)]
    [string] $Helper,
    [Parameter(Mandatory = $true)]
    [string] $Core
)

$ErrorActionPreference = 'Stop'

# connects to the pipe $Name and fails unless it is this user's and grants this
# user alone.
function Test-PipeAccess {
    param([string] $Name)

    $prefix = '\\.\pipe\'
    $user = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
    if (-not $Name.StartsWith("${prefix}crewshed-control-$($user.Value)")) {
        throw "The control pipe $Name is not named for the current user $($user.Value)."
    }
    Write-Output "Control pipe: $Name"

    $client = [System.IO.Pipes.NamedPipeClientStream]::new(
        '.', $Name.Substring($prefix.Length), [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $client.Connect(5000)
        $security = [System.IO.Pipes.PipesAclExtensions]::GetAccessControl($client)
        Write-Output "Access control list: $($security.GetSecurityDescriptorSddlForm('Access'))"

        if (-not $security.AreAccessRulesProtected) {
            throw 'The access control list inherits entries, so others may be granted access.'
        }
        $rules = @($security.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier]))
        if ($rules.Count -ne 1) {
            throw "The access control list has $($rules.Count) entries, not one for the current user."
        }
        $rule = $rules[0]
        if ($rule.AccessControlType -ne [System.Security.AccessControl.AccessControlType]::Allow) {
            throw 'The only entry does not allow access.'
        }
        if ($rule.IdentityReference.Value -ne $user.Value) {
            throw "The only entry is for $($rule.IdentityReference.Value), not the current user $($user.Value)."
        }
        # creating the pipe maps the generic GA right to the pipe's full access, so
        # the entry holds either
        $rights = [int64] $rule.PipeAccessRights
        $full = [int64] [System.IO.Pipes.PipeAccessRights]::FullControl
        $genericAll = [int64] 0x10000000
        if ((($rights -band $full) -ne $full) -and ($rights -ne $genericAll)) {
            throw ('The current user is granted 0x{0:X}, not full access.' -f $rights)
        }
        Write-Output 'The control pipe grants the current user alone.'
    }
    finally {
        $client.Dispose()
    }
}

function Test-ControlPipe {
    param([string] $Program, [string] $Mode)

    $root = Join-Path ([System.IO.Path]::GetTempPath()) "crewshed-pipe-security-$PID-$Mode"
    New-Item -ItemType Directory -Path $root | Out-Null

    $start = [System.Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Program).Path)
    $start.ArgumentList.Add($Mode)
    $start.ArgumentList.Add('--root')
    $start.ArgumentList.Add($root)
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $process = [System.Diagnostics.Process]::Start($start)
    try {
        $name = $process.StandardOutput.ReadLine()
        $prefix = '\\.\pipe\'
        if (-not $name -or -not $name.StartsWith($prefix)) {
            throw "The helper did not open the control pipe; it printed: $name"
        }
        Test-PipeAccess -Name $name
    }
    finally {
        $process.StandardInput.Close()
        $ended = $process.WaitForExit(10000)
        if (-not $ended) {
            $process.Kill()
            $process.WaitForExit()
        }
        # the helper has exited either way, so its root can go before any check throws
        Remove-Item -LiteralPath $root -Recurse -Force
        if (-not $ended) {
            throw 'The helper did not end when its input closed.'
        }
        if ($process.ExitCode -ne 0) {
            throw "The helper exited with code $($process.ExitCode), not 0."
        }
    }
}

# the foreground instance's channel, and the agent's, which serves protocol version 2
# on the same pipe name with the same descriptor
foreach ($mode in 'serve', 'serve-agent') {
    Write-Output "Mode: $mode"
    Test-ControlPipe -Program $Helper -Mode $mode
}

# the core's own channel, on the same kind of pipe. it does not print the pipe's
# name, which its log gives once the channel is open.
function Test-CorePipe {
    param([string] $Program)

    $root = Join-Path ([System.IO.Path]::GetTempPath()) "crewshed-pipe-security-$PID-core"
    New-Item -ItemType Directory -Path $root | Out-Null

    $start = [System.Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Program).Path)
    $start.ArgumentList.Add('--test-root')
    $start.ArgumentList.Add($root)
    # the runner's user is an administrator, whom the core refuses; the pipes are
    # what is tested here
    $start.ArgumentList.Add('--test-elevated')
    $start.ArgumentList.Add('no')
    $start.UseShellExecute = $false
    $process = [System.Diagnostics.Process]::Start($start)
    try {
        $name = $null
        for ($attempt = 0; -not $name -and $attempt -lt 100; $attempt++) {
            if ($process.HasExited) {
                throw "The core ended with code $($process.ExitCode)."
            }
            Start-Sleep -Milliseconds 100
            # Get-Content, unlike Select-String, reads a file that is open for writing
            $said = Get-ChildItem -Path (Join-Path $root 'logs') -Filter '*.log' -ErrorAction SilentlyContinue |
                ForEach-Object { Get-Content -LiteralPath $_.FullName } |
                Select-String -Pattern 'Its channel is (\S+)\.$' |
                Select-Object -First 1
            if ($said) {
                $name = $said.Matches[0].Groups[1].Value
            }
        }
        if (-not $name) {
            throw 'The core did not say where its channel is.'
        }
        Test-PipeAccess -Name $name
    }
    finally {
        if (-not $process.HasExited) {
            $process.Kill()
        }
        $process.WaitForExit()
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}

Write-Output 'Mode: core'
Test-CorePipe -Program $Core
