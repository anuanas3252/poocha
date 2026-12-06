# startup.ps1 - measure terminal startup time.
# Usage: startup.ps1 <name> <launch-prefix...>
# Runs 10 launches of: <launch-prefix...> cmd /c "echo x > <stamp>"
# Prints: startup_median_ms <N>
# Quit every instance of the terminal before you run this script.
# A running instance makes the run measure a handoff, not a launch.

$ErrorActionPreference = 'Stop'

if ($args.Count -lt 2) {
    [Console]::Error.WriteLine('usage: startup.ps1 <name> <launch-prefix...>')
    exit 1
}

$name = $args[0]
$prefix = @($args[1..($args.Count - 1)])
$exe = $prefix[0]
$rest = @()
if ($prefix.Count -gt 1) {
    $rest = @($prefix[1..($prefix.Count - 1)])
}

$stamp = Join-Path $env:TEMP "poocha_startup_stamp_${name}_$PID"
Remove-Item -LiteralPath $stamp -Force -ErrorAction SilentlyContinue

# The command that runs inside the terminal. It writes the stamp file.
# The quotes around the path let the path contain spaces.
$stampCmd = 'echo x > "' + $stamp + '"'
$argList = @($rest + @('cmd', '/c', $stampCmd))

# Kill-Tree <id>: kill the children of <id> first, then <id>.
function Kill-Tree([int]$Id) {
    $children = Get-CimInstance Win32_Process -Filter "ParentProcessId = $Id"
    foreach ($child in $children) {
        Kill-Tree ([int]$child.ProcessId)
    }
    Stop-Process -Id $Id -Force -ErrorAction SilentlyContinue
}

$times = @()
for ($i = 1; $i -le 10; $i++) {
    Remove-Item -LiteralPath $stamp -Force -ErrorAction SilentlyContinue
    # Record the time just before the launch.
    $t0 = [DateTimeOffset]::Now.ToUnixTimeMilliseconds()
    $proc = Start-Process -FilePath $exe -ArgumentList $argList -PassThru
    $deadline = [DateTimeOffset]::Now.ToUnixTimeMilliseconds() + 60000
    # Poll for the stamp file every 5 ms.
    while (-not (Test-Path -LiteralPath $stamp)) {
        if ([DateTimeOffset]::Now.ToUnixTimeMilliseconds() -gt $deadline) {
            Kill-Tree $proc.Id
            Remove-Item -LiteralPath $stamp -Force -ErrorAction SilentlyContinue
            [Console]::Error.WriteLine('error: stamp file did not appear within 60 s')
            exit 1
        }
        Start-Sleep -Milliseconds 5
    }
    $ms = [DateTimeOffset]::Now.ToUnixTimeMilliseconds() - $t0
    # Kill the launched process tree. Some terminals keep helpers alive.
    Kill-Tree $proc.Id
    $times += $ms
}

$sorted = @($times | Sort-Object)
$median = [Math]::Round(($sorted[4] + $sorted[5]) / 2)

Remove-Item -LiteralPath $stamp -Force -ErrorAction SilentlyContinue
Write-Output "startup_median_ms $median"
