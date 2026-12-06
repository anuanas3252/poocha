#!/usr/bin/env bash
# throughput.sh - generate the deterministic bigfile and print its hash.
# Usage: throughput.sh
# Writes benchmarks/bigfile.txt. The file is exactly 52428800 bytes.
# The bytes are deterministic. They are identical on every OS.
# Prints: sha256 <hash>
# Then run this command inside each terminal, from the repo root:
#   time cat benchmarks/bigfile.txt

set -u

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
out="$repo_root/benchmarks/bigfile.txt"

BIGFILE_PATH="$out" python3 - <<'PYEOF'
import hashlib
import os

# Byte contract. The Windows generator must produce the same bytes.
TARGET = 52428800  # 50 MiB exactly.
COLOR = "\x1b[31mRED\x1b[0m \x1b[32mGRN\x1b[0m \x1b[33mYEL\x1b[0m \x1b[34mBLU\x1b[0m"

path = os.environ["BIGFILE_PATH"]
parts = []
size = 0
n = 0
while size < TARGET:
    n += 1
    line = "line %08d the quick brown fox jumps over the lazy dog 0123456789" % n
    if n % 10 == 0:
        line += " " + COLOR
    line += "\n"
    block = line.encode("ascii")
    parts.append(block)
    size += len(block)

# Cut the extra bytes from the end. The file is exactly TARGET bytes.
data = b"".join(parts)[:TARGET]
with open(path, "wb") as f:
    f.write(data)

print("sha256 " + hashlib.sha256(data).hexdigest())
PYEOF

echo "run_in_terminal: time cat benchmarks/bigfile.txt"
