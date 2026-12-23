#Requires -Version 5.1
<#
.SYNOPSIS
    runs the Windows uninstall block of docs/marshal-cli/install-on-windows.md against stand-ins.

.DESCRIPTION
    runs the uninstall block, extracted from the document, with stand-ins for
    msiexec (through Start-Process), Get-Process, and the Windows Installer COM
    object. each stand-in records its calls, so every refusal is produced and a
    case asserts what ran and what did not. LOCALAPPDATA points into a temporary
    directory. runs under Windows PowerShell 5.1 and PowerShell 7. see
    docs/marshal-cli/install-on-windows.md.
#>
param(
    [string]$Document = (Join-Path (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))) 'docs/marshal-cli/install-on-windows.md')
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'install-block-helpers.ps1')

$script:Document = $Document
$UpgradeCode = '{F53C5F78-BA20-4941-9091-988AFDFD656B}'
$script:Failures = 0
$script:Cases = 0
$script:CaseName = ''
$script:Scenario = @{}
$script:Calls = New-Object System.Collections.Generic.List[string]
$script:Result = $null

Add-Type -TypeDefinition @'
using System.Runtime.CompilerServices;
public class FakeWindowsInstaller {
    public string[] Codes = new string[0];
    public string LastUpgradeCode;
    [IndexerName("RelatedProducts")]
    public string[] this[string upgradeCode] {
        get { LastUpgradeCode = upgradeCode; return Codes; }
    }
}
'@

# the stand-ins -----------------------------------------------------------------

# stands in for msiexec, which the uninstall block starts through Start-Process
# with /x; it records the call, and any other switch throws.
function Start-Process {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'a stand-in must shadow the cmdlet the block calls')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'a stand-in changes no state')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSReviewUnusedParameter', '', Justification = 'the block passes -Wait and -PassThru')]
    param([string]$FilePath, $ArgumentList, [switch]$Wait, [switch]$PassThru)
    $arguments = @($ArgumentList)
    $script:Calls.Add("Start-Process $FilePath $($arguments -join ' ')")
    if ($FilePath -ne 'msiexec.exe') { throw "The block started $FilePath, not msiexec.exe." }
    if ($arguments[0] -ne '/x') { throw "The block ran msiexec.exe $($arguments -join ' ')." }
    return [pscustomobject]@{ ExitCode = $script:Scenario.RemoveExit; Handle = 0 }
}

# stands in for Get-Process, which the uninstall block calls to find a running app.
function Get-Process {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'a stand-in must shadow the cmdlet the block calls')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSReviewUnusedParameter', '', Justification = 'the block passes -ErrorAction')]
    param([string[]]$Name, $ErrorAction)
    $script:Calls.Add("Get-Process $($Name -join ',')")
    foreach ($path in @($script:Scenario.Running)) { [pscustomobject]@{ Name = 'marshal-app'; Path = $path } }
}

function New-Object {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'a stand-in must shadow the cmdlet the block calls')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseShouldProcessForStateChangingFunctions', '', Justification = 'a stand-in changes no state')]
    param([Parameter(Position = 0)][string]$TypeName, [Parameter(Position = 1)]$ArgumentList, [string]$ComObject)
    if ($ComObject -eq 'WindowsInstaller.Installer') {
        $script:Calls.Add('New-Object -ComObject WindowsInstaller.Installer')
        if ($script:Scenario.InstallerFail) { throw 'Windows Installer is not available.' }
        $installer = Microsoft.PowerShell.Utility\New-Object FakeWindowsInstaller
        $installer.Codes = @($script:Scenario.Products)
        $script:Scenario.Installer = $installer
        return $installer
    }
    Microsoft.PowerShell.Utility\New-Object @PSBoundParameters
}

# the harness -------------------------------------------------------------------

$Work = Join-Path ([IO.Path]::GetTempPath()) ('marshal-install-blocks-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$OriginalLocalAppData = $env:LOCALAPPDATA

function Fail {
    param([string]$Message)
    Write-Output "FAIL $($script:CaseName): $Message"
    $script:Failures++
}

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { Fail $Message }
}

# Open-Case <name>: a fresh directory, an empty call log, and the default scenario.
function Open-Case {
    param([string]$Name)
    $script:Cases++
    $script:CaseName = $Name
    $script:FailuresAtStart = $script:Failures
    $script:CaseDirectory = Join-Path $Work 'case'
    if (Test-Path -LiteralPath $script:CaseDirectory) { Remove-Item -LiteralPath $script:CaseDirectory -Recurse -Force }
    $env:LOCALAPPDATA = Join-Path $script:CaseDirectory 'local'
    New-Item -ItemType Directory -Force -Path $env:LOCALAPPDATA | Out-Null
    $script:Calls.Clear()
    $script:Result = $null
    $script:Scenario = @{
        RemoveExit = 0
        Running = @()
        Products = @()
        InstallerFail = $false
    }
}

function Complete-Case {
    if ($script:Failures -gt $script:FailuresAtStart) {
        Write-Output "not ok $($script:CaseName)"
    } else {
        Write-Output "ok   $($script:CaseName)"
    }
}

# Invoke-Block <id>: runs the documented block, and keeps what it wrote and how it
# ended.
function Invoke-Block {
    param([string]$Id)
    $block = Get-InstallBlock -Document $script:Document -Id $Id
    Assert-NoCommentLine -Id $Id -Block $block
    $scriptBlock = [scriptblock]::Create($block)
    $failure = $null
    $output = @()
    try {
        $output = @(& $scriptBlock *>&1 | ForEach-Object { "$_" })
    } catch {
        $failure = $_.Exception.Message
    }
    $script:Result = [pscustomobject]@{ Output = ($output -join "`n"); Failure = $failure }
}

function Assert-Passed {
    if ($null -ne $script:Result.Failure) { Fail "the block failed: $($script:Result.Failure)" }
}

function Assert-Refused {
    param([string]$Text)
    $failure = $script:Result.Failure
    if ($null -eq $failure) { Fail "the block passed, expected a refusal containing '$Text': $($script:Result.Output)"; return }
    if (-not $failure.StartsWith('refused: ')) { Fail "the block failed without 'refused:': $failure"; return }
    if ($failure.IndexOf($Text, [StringComparison]::Ordinal) -lt 0) { Fail "the refusal '$failure' does not contain '$Text'" }
}

function Assert-Called {
    param([string]$Text)
    if (-not (@($script:Calls | Where-Object { $_.Contains($Text) }).Count -gt 0)) {
        Fail "'$Text' was not called; calls: $($script:Calls -join '; ')"
    }
}

function Assert-NotCalled {
    param([string]$Text)
    if (@($script:Calls | Where-Object { $_.Contains($Text) }).Count -gt 0) {
        Fail "'$Text' was called; calls: $($script:Calls -join '; ')"
    }
}

# the uninstall block -----------------------------------------------------------

$InstalledApp = { Join-Path $env:LOCALAPPDATA 'Programs\marshal\marshal-app.exe' }

Open-Case 'uninstall: no product is installed'
Invoke-Block -Id 'windows-uninstall'
Assert-Passed
Assert-True ($script:Result.Output.Contains('nothing to uninstall')) "no note: $($script:Result.Output)"
Assert-NotCalled 'Start-Process'
Assert-True ($script:Scenario.Installer.LastUpgradeCode -eq $UpgradeCode) "the products were looked up by '$($script:Scenario.Installer.LastUpgradeCode)', not Marshal's upgrade code"
Complete-Case

Open-Case 'uninstall: the product is removed'
$script:Scenario.Products = @('{11111111-2222-3333-4444-555555555555}')
$script:Scenario.Running = @('C:\elsewhere\marshal-app.exe')
Invoke-Block -Id 'windows-uninstall'
Assert-Passed
Assert-Called 'Get-Process marshal-app'
Assert-Called 'Start-Process msiexec.exe /x {11111111-2222-3333-4444-555555555555} /qn /norestart'
Assert-NotCalled 'msiexec.exe /i'
Assert-True ($script:Result.Output -like '*tokens in Credential Manager stay*') "the block did not say the tokens stay in Credential Manager: $($script:Result.Output)"
Assert-True ($script:Scenario.Installer.LastUpgradeCode -eq $UpgradeCode) 'the products were not looked up by the fixed upgrade code'
Complete-Case

Open-Case 'uninstall: Marshal is running from the install path'
$script:Scenario.Products = @('{11111111-2222-3333-4444-555555555555}')
$script:Scenario.Running = @((& $InstalledApp).ToUpperInvariant())
Invoke-Block -Id 'windows-uninstall'
Assert-Refused 'Marshal is running; quit it from its menu first'
Assert-NotCalled 'msiexec.exe /x'
Complete-Case

Open-Case 'uninstall: an installer that cannot be listed'
$script:Scenario.InstallerFail = $true
Invoke-Block -Id 'windows-uninstall'
Assert-Refused 'the installed products could not be listed'
Assert-NotCalled 'Start-Process'
Complete-Case

Open-Case 'uninstall: msiexec that fails'
$script:Scenario.Products = @('{11111111-2222-3333-4444-555555555555}')
$script:Scenario.RemoveExit = 1603
Invoke-Block -Id 'windows-uninstall'
Assert-Refused 'exit code 1603'
Complete-Case

# ------------------------------------------------------------------------------

$env:LOCALAPPDATA = $OriginalLocalAppData
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue

Write-Output ''
if ($script:Failures -ne 0) {
    Write-Output "$($script:Failures) failure(s) in $($script:Cases) cases."
    exit 1
}
Write-Output "$($script:Cases) install block cases passed under PowerShell $($PSVersionTable.PSVersion)."
exit 0
