param(
  [Parameter(Mandatory = $true)][string]$Command,
  [Parameter(Mandatory = $true)][string]$Core,
  [Parameter(Mandatory = $true)][string]$Notices,
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$Output,
  [Parameter(Mandatory = $true)][string]$WixDirectory
)

$ErrorActionPreference = 'Stop'

if ($Version -notmatch '\A(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,4})\z' -or
    [int]$Matches[1] -gt [byte]::MaxValue -or [int]$Matches[2] -gt [byte]::MaxValue -or
    [int]$Matches[3] -gt [uint16]::MaxValue) {
  throw 'Expected an MSI version X.Y.Z within 255.255.65535.'
}

$wix = Join-Path $WixDirectory 'wix.exe'
$source = Join-Path $PSScriptRoot 'crewshed-cli.wxs'
foreach ($required in @($Command, $Core, $Notices, $wix, $source)) {
  if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw "$required does not exist." }
}
if (Test-Path -LiteralPath $Output) { throw "$Output already exists." }
if ([IO.Path]::GetExtension($Output) -ne '.msi') { throw 'Expected an .msi output path.' }

$arguments = @(
  'build', '-acceptEula', 'wix7', '-arch', 'x64', '-pdbtype', 'none'
  '-d', "CliCommand=$Command"
  '-d', "CliCore=$Core"
  '-d', "CliNotices=$Notices"
  '-d', "CliVersion=$Version"
  '-o', $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
  $source
)
& $wix @arguments
if ($LASTEXITCODE -ne 0) { throw "wix build exited $LASTEXITCODE." }
if (-not (Test-Path -LiteralPath $Output -PathType Leaf)) { throw "wix build wrote no $Output." }
Write-Output "Built $Output at version $Version."
