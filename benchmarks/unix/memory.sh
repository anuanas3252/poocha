#!/usr/bin/env bash
# memory.sh - measure the RSS of a terminal's process tree.
# Usage: memory.sh <pid>
# Sums the RSS in kB of <pid> and all its descendants.
# Prints: rss_kb_total <N>

set -u

if [ "$#" -ne 1 ]; then
    echo "usage: memory.sh <pid>" >&2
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

pids=$(tree_pids "$pid" | sort -n | uniq | tr '\n' ',' | sed 's/,$//')
total=$(ps -o rss= -p "$pids" | awk '{s += $1} END {print s}')
echo "rss_kb_total $total"
