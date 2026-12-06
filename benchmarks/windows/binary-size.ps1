# binary-size.ps1 - measure the size of a path.
# Usage: binary-size.ps1 <path>
# Prints: size_kb <N>
# The unix script uses du (disk usage). This script sums file lengths.
# The numbers can differ slightly.

$ErrorActionPreference = 'Stop'

if ($args.Count -ne 1) {
    [Console]::Error.WriteLine('usage: binary-size.ps1 <path>')
    exit 1
}

$path = $args[0]
if (-not (Test-Path -LiteralPath $path)) {
    [Console]::Error.WriteLine("error: no such path: $path")
    exit 1
}

$item = Get-Item -LiteralPath $path
if ($item.PSIsContainer) {
    $bytes = (Get-ChildItem -LiteralPath $path -Recurse -File -Force |
        Measure-Object -Property Length -Sum).Sum
} else {
    $bytes = $item.Length
}
if ($null -eq $bytes) {
    $bytes = 0
}

$kb = [Math]::Round($bytes / 1024)
Write-Output "size_kb $kb"
