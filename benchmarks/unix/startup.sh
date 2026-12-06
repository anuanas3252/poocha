#!/usr/bin/env bash
# startup.sh - measure terminal startup time.
# Usage: startup.sh <name> <launch-prefix...>
# Runs 10 launches of: <launch-prefix...> sh -c 'echo x > <stamp>'
# Prints: startup_median_ms <N>
# Quit every instance of the terminal before you run this script.
# A running instance makes the run measure a handoff, not a launch.

set -u

if [ "$#" -lt 2 ]; then
    echo "usage: startup.sh <name> <launch-prefix...>" >&2
    exit 1
fi

name=$1
shift

stamp="/tmp/poocha_startup_stamp_${name}_$$"
rm -f "$stamp"

# kill_tree <pid>: kill the children of <pid> first, then <pid>.
kill_tree() {
    for child in $(pgrep -P "$1" 2>/dev/null); do
        kill_tree "$child"
    done
    kill "$1" 2>/dev/null
}

times=""
i=1
while [ "$i" -le 10 ]; do
    rm -f "$stamp"
    # Record the time just before the launch.
    t0=$(python3 -c 'import time; print(time.time())')
    "$@" sh -c "echo x > '$stamp'" &
    launcher=$!
    # Poll for the stamp file every 5 ms. Print the elapsed ms.
    ms=$(STAMP="$stamp" T0="$t0" python3 -c '
import os, sys, time
stamp = os.environ["STAMP"]
start = float(os.environ["T0"])
deadline = time.time() + 60
while not os.path.exists(stamp):
    if time.time() > deadline:
        sys.exit("error: stamp file did not appear within 60 s")
    time.sleep(0.005)
print(round((time.time() - start) * 1000))
')
    rc=$?
    # Kill the launched process tree. Some terminals keep helpers alive.
    kill_tree "$launcher"
    wait "$launcher" 2>/dev/null
    if [ "$rc" -ne 0 ]; then
        echo "$ms" >&2
        rm -f "$stamp"
        exit 1
    fi
    times="$times $ms"
    i=$((i + 1))
done

median=$(TIMES="$times" python3 -c '
import os, statistics
xs = sorted(float(x) for x in os.environ["TIMES"].split())
print(round(statistics.median(xs)))
')

rm -f "$stamp"
echo "startup_median_ms $median"
