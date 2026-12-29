#Requires -Version 5.1
param([Parameter(Mandatory = $true)][string]$WixDirectory)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ARCH -ne 'X64' -or
    [Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'This test creates a user and changes installer policy on a disposable GitHub-hosted Windows x64 runner only.'
}

$stage = Join-Path $env:PUBLIC "cli-msi-$([guid]::NewGuid())"
$null = New-Item -ItemType Directory -Path $stage
try {
    Copy-Item -LiteralPath "$PSScriptRoot\test-cli-msi-user.ps1" -Destination $stage
    foreach ($version in '0.1.0', '0.2.0') {
        $source = (New-Item -ItemType Directory -Path "$stage\$version").FullName
        foreach ($file in 'crewshed.exe', 'crewshed-core.exe', 'THIRD-PARTY-NOTICES.txt') {
            Set-Content -LiteralPath "$source\$file" -Value "$file $version" -Encoding Ascii
        }
        $inputs = @{
            Command = "$source\crewshed.exe"
            Core = "$source\crewshed-core.exe"
            Notices = "$source\THIRD-PARTY-NOTICES.txt"
            Version = $version
            Output = "$stage\$version.msi"
            WixDirectory = $WixDirectory
        }
        & "$PSScriptRoot\..\build-cli-msi.ps1" @inputs
    }

    $password = [securestring]::new()
    $bytes = [byte[]]::new(24)
    $random = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $random.GetBytes($bytes) } finally { $random.Dispose() }
    foreach ($character in ('Aa1!' + [Convert]::ToBase64String($bytes)).ToCharArray()) {
        $password.AppendChar($character)
    }
    $password.MakeReadOnly()
    $account = New-LocalUser -Name 'crewshedmsitest' -Password $password
    try {
        Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $account
        & icacls.exe $stage /grant "*$($account.SID.Value):(OI)(CI)M" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "icacls exited $LASTEXITCODE" }

        $policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Installer'
        $created = -not (Test-Path -LiteralPath $policy)
        if ($created) { $null = New-Item -Path $policy }
        $key = Get-Item -LiteralPath $policy
        $previous = $key.GetValue('DisableMSI')
        if ($null -ne $previous -and $key.GetValueKind('DisableMSI') -ne 'DWord') {
            throw 'Unexpected type of DisableMSI policy.'
        }
        try {
            $null = New-ItemProperty -LiteralPath $policy -Name DisableMSI -PropertyType DWord -Value 0 -Force
            $credential = [pscredential]::new("$env:COMPUTERNAME\$($account.Name)", $password)
            $arguments = @(
                '-NoProfile', '-ExecutionPolicy', 'Bypass'
                '-File', '.\test-cli-msi-user.ps1', '-ExpectedSid', $account.SID.Value
            )
            $process = Start-Process powershell.exe -ArgumentList $arguments -WorkingDirectory $stage -Credential $credential -LoadUserProfile -PassThru
            $null = $process.Handle
            if (-not $process.WaitForExit(15 * 60 * 1000)) {
                & taskkill.exe /F /T /PID $process.Id | Out-Null
                if ($LASTEXITCODE -ne 0) {
                    throw "The standard user test timed out and taskkill exited $LASTEXITCODE. PID $($process.Id) may still be running."
                }
                throw 'The standard user test timed out and was terminated.'
            }
            $logPath = Join-Path $stage 'result.log'
            if (-not (Test-Path -LiteralPath $logPath -PathType Leaf)) {
                throw "The standard user process exited $($process.ExitCode) without writing result.log."
            }
            $log = @(Get-Content -LiteralPath $logPath)
            Write-Output $log
            if ($process.ExitCode -ne 0 -or $log[-1] -cne 'Passed') {
                throw "The standard user test failed (exit $($process.ExitCode))."
            }
        } finally {
            if ($null -ne $previous) {
                Set-ItemProperty -LiteralPath $policy -Name DisableMSI -Value $previous
            } elseif ($null -ne $key.GetValue('DisableMSI')) {
                Remove-ItemProperty -LiteralPath $policy -Name DisableMSI
            }
            if ($key.GetValue('DisableMSI') -ne $previous) { throw 'DisableMSI was not restored.' }
            if ($created -and $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0) {
                Remove-Item -LiteralPath $policy
            }
        }
    } finally {
        Remove-LocalUser -SID $account.SID
    }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
