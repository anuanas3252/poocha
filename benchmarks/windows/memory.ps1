# memory.ps1 - measure the private memory of a terminal's process tree.
# Usage: memory.ps1 <pid>
# Sums the private memory of <pid> and all its descendants.
# Prints: rss_kb_total <N>

$ErrorActionPreference = 'Stop'

if ($args.Count -ne 1) {
    [Console]::Error.WriteLine('usage: memory.ps1 <pid>')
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

$ids = @(Get-TreeIds $rootPid)
$bytes = 0
foreach ($id in $ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($null -ne $p) {
        $bytes += $p.PrivateMemorySize64
    }
}

$kb = [Math]::Round($bytes / 1024)
Write-Output "rss_kb_total $kb"
