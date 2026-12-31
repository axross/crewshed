#Requires -Version 5.1
param([Parameter(Mandatory = $true)][string]$ExpectedSid)

$ErrorActionPreference = 'Stop'
$log = Join-Path $PSScriptRoot 'result.log'
$family = '{4BA3609D-F349-4583-9183-2D65C6B5B9E3}'
$marker = 'HKCU:\Software\axross\crewshed-cli'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$machine = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
$payload = 'crewshed.exe', 'crewshed-core.exe', 'THIRD-PARTY-NOTICES.txt'
$templateSummaryPropertyId = 7
$allInstallContextsMask = 7
$unmanagedUserContext = 2

function Get-RawPath {
    param([string]$Key)
    return (Get-Item -LiteralPath $Key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}

function Get-MsiField {
    param($Object, [string]$Field, [object[]]$Arguments = $null)
    $Object.GetType().InvokeMember($Field, 'GetProperty', $null, $Object, $Arguments)
}

function Assert-Package {
    param([string]$Path)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $summary = Get-MsiField $installer SummaryInformation @($Path, 0)
    if ((Get-MsiField $summary Property @($templateSummaryPropertyId)) -notlike 'x64;*') { throw 'Expected an x64 MSI.' }
    $database = $installer.GetType().InvokeMember('OpenDatabase', 'InvokeMethod', $null, $installer, @($Path, 0))
    $allowed = @{
        'SELECT `UpgradeCode` FROM `Upgrade`' = @($family)
        'SELECT `ComponentId` FROM `Component`' = @(
            '{02FB70C7-BF5F-48F0-8D52-A18E5EF52194}'
            '{735BAC5B-0471-4D0A-8C96-B411CCAACBEF}'
        )
    }
    foreach ($query in $allowed.Keys) {
        $view = $database.GetType().InvokeMember('OpenView', 'InvokeMethod', $null, $database, @($query))
        $null = $view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null)
        $codes = @()
        while ($null -ne ($record = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null))) {
            $codes += Get-MsiField $record StringData @(1)
        }
        $null = $view.GetType().InvokeMember('Close', 'InvokeMethod', $null, $view, $null)
        if (Compare-Object $allowed[$query] @($codes | Sort-Object -Unique)) { throw "Unexpected identity in $query." }
    }
}

function Assert-Installation {
    param([string]$ExpectedPath, [string]$PathKind, [string]$Version, [switch]$OwnsPath)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $codes = @(Get-MsiField $installer RelatedProducts @($family))
    if (-not $Version) {
        if ($codes.Count -ne 0 -or ((Test-Path -LiteralPath $marker) -and
            (Get-Item -LiteralPath $marker).ValueCount -ne 0)) { throw 'CLI registration remains.' }
    } else {
        if ($codes.Count -ne 1) { throw "Expected one CLI registration, found $($codes.Count)." }
        $products = @(Get-MsiField $installer ProductsEx @($codes[0], '', $allInstallContextsMask))
        if ($products.Count -ne 1 -or (Get-MsiField $products[0] Context) -ne $unmanagedUserContext -or
            (Get-MsiField $products[0] InstallProperty @('VersionString')) -ne $Version -or
            (Get-MsiField $products[0] InstallProperty @('ProductName')) -cne 'Crewshed CLI' -or
            (Get-Item -LiteralPath $marker).GetValue('installed') -ne 1) {
            throw "Expected only the unmanaged per-user Crewshed CLI $Version."
        }
        $owner = (Get-Item -LiteralPath $marker).GetValue('path')
        if ($OwnsPath -and $owner -ne 1) { throw 'The MSI lost ownership of its PATH entry.' }
        if (-not $OwnsPath -and $null -ne $owner) { throw 'The MSI claimed an existing PATH entry.' }
    }
    if ((Get-RawPath $machine) -cne $machinePath) { throw 'Machine PATH changed.' }
    if ((Get-RawPath 'HKCU:\Environment') -cne $ExpectedPath) { throw 'User PATH differs from expected entries.' }
    if ((Get-Item -LiteralPath 'HKCU:\Environment').GetValueKind('Path') -ne $PathKind) {
        throw "User PATH did not retain its $PathKind registry type."
    }
    foreach ($file in $payload) {
        $installed = Join-Path $destination $file
        if ($Version) {
            $expected = (Get-FileHash -LiteralPath "$PSScriptRoot\$Version\$file").Hash
            if ((Get-FileHash -LiteralPath $installed).Hash -ne $expected) { throw "Wrong installed bytes for $file." }
        } elseif (Test-Path -LiteralPath $installed) {
            throw "$file remains after removal."
        }
    }
    foreach ($file in $sentinels) {
        if ([IO.File]::ReadAllText($file) -cne $file) { throw "Changed sentinel $file." }
    }
    foreach ($key in $marshalKeys) {
        if ((Get-Item -LiteralPath $key).GetValue('installed') -ne 1) { throw "Changed registration $key." }
    }
    if ((Get-Item -LiteralPath $run).GetValue('Crewshed') -cne 'fixture') { throw 'Changed Marshal login entry.' }
}

function Invoke-Installer {
    param([string]$Operation, [string]$Version)
    Add-Content -LiteralPath $log -Value "msiexec $Operation $Version"
    $arguments = @($Operation, ('"{0}\{1}.msi"' -f $PSScriptRoot, $Version), '/qn', '/norestart')
    $process = Start-Process msiexec.exe -ArgumentList $arguments -Wait -PassThru -NoNewWindow
    $null = $process.Handle
    if ($process.ExitCode -ne 0) { throw "msiexec exited $($process.ExitCode)." }
}

try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ($identity.User.Value -ne $ExpectedSid) { throw 'Secondary logon SID differs from the new test account.' }
    if ($identity.Name -ne "$([Environment]::MachineName)\crewshedmsitest") {
        throw 'Secondary logon did not use the local crewshedmsitest account.'
    }
    $groups = @($identity.Groups | ForEach-Object { $_.Value })
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if ($groups -contains 'S-1-5-32-544' -or $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'The test account has an administrator token.'
    }
    if ($groups -notcontains 'S-1-5-32-545') { throw 'The test token lacks the local Users group.' }
    if ($groups -notcontains 'S-1-5-4') { throw 'Secondary logon did not issue an interactive token.' }

    $env:USERPROFILE = (Get-Item "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$ExpectedSid").GetValue('ProfileImagePath')
    if (-not $env:USERPROFILE -or [Environment]::GetFolderPath('UserProfile') -ne $env:USERPROFILE) {
        throw 'The loaded user profile differs from the test account profile.'
    }
    $env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
    $env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
    if (-not $env:LOCALAPPDATA.StartsWith("$env:USERPROFILE\", [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Local AppData is outside the test account profile.'
    }
    Add-Content -LiteralPath $log -Value 'Verified the interactive standard account, SID and profile.'
    $env:TEMP = Join-Path $env:LOCALAPPDATA 'Temp'
    $env:TMP = $env:TEMP
    $null = New-Item -ItemType Directory -Path $env:TEMP -Force
    foreach ($root in 'HKCU:', 'HKLM:') {
        $policy = "$root\Software\Policies\Microsoft\Windows\Installer"
        if ((Test-Path $policy) -and (Get-Item $policy).GetValue('AlwaysInstallElevated') -eq 1) {
            throw 'Installer elevation policy invalidates this test.'
        }
    }
    Assert-Package "$PSScriptRoot\0.1.0.msi"
    Assert-Package "$PSScriptRoot\0.2.0.msi"
    $machinePath = Get-RawPath $machine
    $destination = Join-Path $env:LOCALAPPDATA 'Programs\crewshed-cli'
    $sentinels = @(
        "$destination\keep.txt"
        "$env:LOCALAPPDATA\Programs\marshal\marshal-app.exe"
        "$env:LOCALAPPDATA\Programs\marshal\marshal.exe"
        "$env:LOCALAPPDATA\crewshed\config.toml"
        "$env:LOCALAPPDATA\crewshed\logs\keep.log"
    )
    foreach ($file in $sentinels) {
        $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
        [IO.File]::WriteAllText($file, $file)
    }
    $marshalKeys = 'HKCU:\Software\axross\marshal-app', 'HKCU:\Software\axross\marshal'
    foreach ($key in $marshalKeys) {
        $null = New-Item -Path $key -Force
        $null = New-ItemProperty -LiteralPath $key -Name installed -PropertyType DWord -Value 1
    }
    if (-not (Test-Path $run)) { $null = New-Item -Path $run }
    $null = New-ItemProperty -LiteralPath $run -Name Crewshed -Value 'fixture'

    $other = "$destination-old;%USERPROFILE%\Other Tools"
    $expandable = '%LOCALAPPDATA%\Programs\crewshed-cli'
    $profileEntry = '%USERPROFILE%\AppData\Local\Programs\crewshed-cli'
    $quotedTargets = @($destination, $expandable)
    $profileMatches = [Environment]::ExpandEnvironmentVariables($profileEntry) -eq $destination
    if ($profileMatches) {
        $quotedTargets += $profileEntry
    } else {
        Add-Content -LiteralPath $log -Value 'Skipped profile-relative PATH cases because Local AppData is redirected.'
    }
    $baselines = @(
        $other
        $destination
        "$destination;$other"
        "$other;$destination"
        "$destination\;$other"
        "$expandable;$other"
        "$other;$expandable"
        "$expandable\;$other"
        "$other;$expandable\"
        if ($profileMatches) { "$profileEntry;$other" }
        foreach ($target in $quotedTargets) {
            foreach ($entry in $target, "$target\") {
                '"{0}";{1}' -f $entry, $other
                '{0};"{1}"' -f $other, $entry
            }
        }
    )
    foreach ($baseline in $baselines) {
        $kind = if ($baseline -eq $destination) { 'String' } else { 'ExpandString' }
        Add-Content -LiteralPath $log -Value "Testing $kind user PATH baseline $baseline"
        $null = New-ItemProperty -LiteralPath 'HKCU:\Environment' -Name Path -PropertyType $kind -Value $baseline -Force
        $ownsPath = $baseline -eq $other
        $expected = if ($ownsPath) { "$other;$destination" } else { $baseline }
        Assert-Installation $baseline $kind
        foreach ($version in '0.1.0', '0.2.0', '0.2.0') {
            Invoke-Installer /i $version
            Assert-Installation $expected $kind $version -OwnsPath:$ownsPath
        }
        Invoke-Installer /x '0.2.0'
        Assert-Installation $baseline $kind
    }
    Add-Content -LiteralPath $log -Value 'Passed'
} catch {
    Add-Content -LiteralPath $log -Value "Line $($_.InvocationInfo.ScriptLineNumber) failed: $($_.Exception.Message)"
    exit 1
}
