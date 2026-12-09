#!/bin/sh
# S4: kill -9 a writer mid-save, then verify. Usage: scripts/s4_kill.sh [runs]
set -u
N=${1:-20}
D=$(mktemp -d "${TMPDIR:-/tmp}/s4.XXXXXX")
cargo build -q -p lethe-store --release --example s4_kill || exit 1
B="${CARGO_TARGET_DIR:-target}/release/examples/s4_kill"
pass=0
i=1
while [ "$i" -le "$N" ]; do
  db="$D/s4_$i.db"
  "$B" write "$db" > "$D/out_$i" &
  pid=$!
  while ! grep -q SAVED "$D/out_$i" 2>/dev/null; do sleep 0.01; done
  sleep "0.$(( (i * 37) % 100 + 5 ))"   # varied 0.05-1.04s
  kill -9 "$pid"; wait "$pid" 2>/dev/null
  r=$("$B" verify "$db"); echo "run $i: $r"
  case $r in PASS*) pass=$((pass+1));; esac
  i=$((i+1))
done
echo "RESULT $pass/$N PASS"
[ "$pass" -eq "$N" ]
