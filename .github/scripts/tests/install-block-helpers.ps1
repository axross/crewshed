# helpers that the Windows install block tests dot-source: extracting a
# documented block from docs/marshal-cli/install-on-windows.md, refusing a comment
# line in it, and hashing a file. written for Windows PowerShell 5.1 and 7.

function Get-Sha256 {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

# returns the code of the fenced block that follows the marker comment
# `<!-- install-block: <id> -->`, and throws unless the marker occurs exactly once
# and a non-empty fence follows it.
function Get-InstallBlock {
    param([Parameter(Mandatory = $true)][string]$Document, [Parameter(Mandatory = $true)][string]$Id)
    $marker = "<!-- install-block: $Id -->"
    $state = 'outside'
    $markers = 0
    $fences = 0
    $code = New-Object System.Collections.Generic.List[string]
    foreach ($line in (Get-Content -LiteralPath $Document)) {
        if ($state -eq 'outside') {
            if ($line -eq $marker) { $markers++; $state = 'marked' }
        } elseif ($state -eq 'marked') {
            if ($line.Trim() -eq '') { continue }
            if ($line.StartsWith('```')) { $state = 'inside' } else { $state = 'outside' }
        } elseif ($line.StartsWith('```')) {
            $fences++
            $state = 'outside'
        } else {
            $code.Add($line)
        }
    }
    if ($markers -ne 1 -or $fences -ne 1 -or $code.Count -eq 0) {
        throw "$Document does not hold exactly one non-empty fenced block after the marker for '$Id'."
    }
    return ($code.ToArray() -join "`n")
}

function Assert-NoCommentLine {
    param([Parameter(Mandatory = $true)][string]$Id, [Parameter(Mandatory = $true)][string]$Block)
    if ($Block -match '(?m)^\s*#') {
        throw "The block $Id has a comment line."
    }
}
