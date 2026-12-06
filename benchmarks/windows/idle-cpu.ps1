# idle-cpu.ps1 - measure the idle CPU use of a terminal's process tree.
# Usage: idle-cpu.ps1 <pid>
# Waits 60 s. Then takes 10 samples, 6 s apart.
# Each sample sums the CPU percent of <pid> and all its descendants.
# A sample is the CPU time delta over the wall time delta.
# 100 percent means one full CPU core.
# Prints: idle_cpu_avg_percent <N>

$ErrorActionPreference = 'Stop'

if ($args.Count -ne 1) {
    [Console]::Error.WriteLine('usage: idle-cpu.ps1 <pid>')
    exit 1
}

$rootPid = [int]$args[0]
if ($null -eq (Get-Process -Id $rootPid -ErrorAction SilentlyContinue)) {
    [Console]::Error.WriteLine("error: no process with pid $rootPid")
    exit 1
}

# Get-TreeIds <id>: return <id> and all its descendants.
function Get-TreeIds([int]$RootId) {
    $all = Get-CimInstance Win32_Process
    $byParent = @{}
    foreach ($p in $all) {
        $parent = [int]$p.ParentProcessId
        if ($byParent.ContainsKey($parent)) {
            $byParent[$parent] += [int]$p.ProcessId
        } else {
            $byParent[$parent] = @([int]$p.ProcessId)
        }
    }
    $ids = @($RootId)
    $queue = [System.Collections.Generic.Queue[int]]::new()
    $queue.Enqueue($RootId)
    while ($queue.Count -gt 0) {
        $cur = $queue.Dequeue()
        if ($byParent.ContainsKey($cur)) {
            foreach ($child in $byParent[$cur]) {
                $ids += $child
                $queue.Enqueue($child)
            }
        }
    }
    return $ids
}

# Get-TreeCpuSeconds <ids>: sum the CPU seconds of the process tree.
function Get-TreeCpuSeconds([int[]]$Ids) {
    $sum = 0.0
    foreach ($id in $Ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($null -ne $p) {
            $sum += $p.CPU
        }
    }
    return $sum
}

# Let the terminal settle.
Start-Sleep -Seconds 60

$total = 0.0
for ($i = 1; $i -le 10; $i++) {
    $ids = @(Get-TreeIds $rootPid)
    $cpu0 = Get-TreeCpuSeconds $ids
    $wall0 = [DateTimeOffset]::Now.ToUnixTimeMilliseconds()
    Start-Sleep -Seconds 6
    $ids = @(Get-TreeIds $rootPid)
    $cpu1 = Get-TreeCpuSeconds $ids
    $wall1 = [DateTimeOffset]::Now.ToUnixTimeMilliseconds()
    $total += ($cpu1 - $cpu0) * 100000.0 / ($wall1 - $wall0)
}

$avg = $total / 10
$text = $avg.ToString('0.00', [System.Globalization.CultureInfo]::InvariantCulture)
Write-Output "idle_cpu_avg_percent $text"
