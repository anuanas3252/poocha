# throughput.ps1 - generate the deterministic bigfile and print its hash.
# Usage: throughput.ps1
# Writes benchmarks/bigfile.txt. The file is exactly 52428800 bytes.
# The bytes are deterministic. They are identical on every OS.
# Prints: sha256 <hash>
# Then run this command inside each terminal, from the repo root:
#   (Measure-Command { cmd /c type benchmarks\bigfile.txt }).TotalSeconds
# The command runs cmd's type command. Measure-Command prints the seconds.
# All Windows terminals use the same writer: cmd's type.

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$out = Join-Path $repoRoot 'benchmarks\bigfile.txt'

# Byte contract. The unix generator must produce the same bytes.
$target = 52428800  # 50 MiB exactly.
$esc = [char]27
$color = "${esc}[31mRED${esc}[0m ${esc}[32mGRN${esc}[0m ${esc}[33mYEL${esc}[0m ${esc}[34mBLU${esc}[0m"

$sb = New-Object System.Text.StringBuilder
$size = 0
$n = 0
while ($size -lt $target) {
    $n += 1
    $line = 'line {0:D8} the quick brown fox jumps over the lazy dog 0123456789' -f $n
    if ($n % 10 -eq 0) {
        $line += ' ' + $color
    }
    $line += "`n"
    [void]$sb.Append($line)
    # All characters are ASCII. The string length is the byte count.
    $size += $line.Length
}

# Cut the extra bytes from the end. The file is exactly $target bytes.
$bytes = [System.Text.Encoding]::ASCII.GetBytes($sb.ToString())
$fs = [System.IO.File]::Create($out)
try {
    $fs.Write($bytes, 0, $target)
} finally {
    $fs.Dispose()
}

$hash = (Get-FileHash -Path $out -Algorithm SHA256).Hash.ToLower()
Write-Output "sha256 $hash"
Write-Output 'run_in_terminal: (Measure-Command { cmd /c type benchmarks\bigfile.txt }).TotalSeconds'
