#!/usr/bin/env bash
# binary-size.sh - measure the disk usage of a path.
# Usage: binary-size.sh <path>
# Prints: size_kb <N>

set -u

if [ "$#" -ne 1 ]; then
    echo "usage: binary-size.sh <path>" >&2
    exit 1
fi

kb=$(du -sk "$1" | awk '{print $1}')
echo "size_kb $kb"
