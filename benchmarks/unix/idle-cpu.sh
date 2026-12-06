#!/usr/bin/env bash
# idle-cpu.sh - measure the idle CPU use of a terminal's process tree.
# Usage: idle-cpu.sh <pid>
# Waits 60 s. Then takes 10 samples, 6 s apart.
# Each sample sums the CPU percent of <pid> and all its descendants.
# Prints: idle_cpu_avg_percent <N>

set -u

if [ "$#" -ne 1 ]; then
    echo "usage: idle-cpu.sh <pid>" >&2
    exit 1
fi

pid=$1
if ! kill -0 "$pid" 2>/dev/null; then
    echo "error: no process with pid $pid" >&2
    exit 1
fi

# tree_pids <pid>: print <pid> and all its descendants, one per line.
tree_pids() {
    printf '%s\n' "$1"
    for child in $(pgrep -P "$1" 2>/dev/null); do
        tree_pids "$child"
    done
}

# Let the terminal settle.
sleep 60

total=0
i=1
while [ "$i" -le 10 ]; do
    pids=$(tree_pids "$pid" | sort -n | uniq | tr '\n' ',' | sed 's/,$//')
    sample=$(ps -o %cpu= -p "$pids" | awk '{s += $1} END {printf "%.4f", s}')
    total=$(awk -v a="$total" -v b="$sample" 'BEGIN {printf "%.4f", a + b}')
    i=$((i + 1))
    if [ "$i" -le 10 ]; then
        sleep 6
    fi
done

awk -v t="$total" 'BEGIN {printf "idle_cpu_avg_percent %.2f\n", t / 10}'
