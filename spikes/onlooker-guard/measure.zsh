#!/bin/zsh
# Spike S13: CPU, energy impact and memory of the onlooker guard's camera
# and Vision loop, and of the system's camera daemon, over a run.
#
#   measure.zsh <seconds> <fps> <size> <out-dir>
#
# Samples `top` every 10 s for the spike and the camera daemon (POWER is
# Activity Monitor's Energy Impact), and the spike's footprint (Activity
# Monitor's Memory) at the start, middle and end. Nothing about the frames
# is recorded: the spike runs with --quiet.
set -eu
seconds=${1:-600}; fps=${2:-3}; size=${3:-640}; out=${4:-.}
here=${0:A:h}
spike=$here/target/release/onlooker-guard
mkdir -p "$out"
tag="${size}-${fps}fps-${seconds}s"
camerad=$(pgrep -x appleh13camerad || pgrep -x appleh16camerad || true)

# The camera daemon at rest, before the camera starts.
if [[ -n $camerad ]]; then
  top -l 7 -s 5 -pid $camerad -stats pid,command,cpu,mem,power | awk '$1 ~ /^[0-9]+$/' > "$out/$tag.camerad-idle.txt"
fi

"$spike" watch --seconds "$seconds" --fps "$fps" --size "$size" --quiet > "$out/$tag.summary.txt" 2>&1 &
pid=$!
sleep 3
samples=$(( seconds / 10 - 1 ))
pids=(-pid $pid)
[[ -n $camerad ]] && pids+=(-pid $camerad)
top -l $samples -s 10 $pids -stats pid,command,cpu,mem,power | awk '$1 ~ /^[0-9]+$/' > "$out/$tag.top.txt" &
topper=$!
mem() { print -n "$1 s: " >> "$out/$tag.footprint.txt"; footprint $pid 2>/dev/null | grep -m1 -i "footprint" >> "$out/$tag.footprint.txt" || echo "?" >> "$out/$tag.footprint.txt"; }
sleep 7; mem 10
sleep $(( seconds / 2 - 10 )); mem $(( seconds / 2 ))
sleep $(( seconds / 2 - 20 )); mem $(( seconds - 10 ))
wait $pid
kill $topper 2>/dev/null || true

# Averages, skipping top's first sample of each process (it has no history).
for p in $pid ${camerad:-}; do
  awk -v p=$p '$1==p { n++; if (n>1) { c+=$3; e+=$NF; k++ } } END { if (k) printf "pid %s: CPU %.2f%%, energy impact %.2f (mean of %d samples)\n", p, c/k, e/k, k }' "$out/$tag.top.txt"
done | tee "$out/$tag.means.txt"
if [[ -n $camerad ]]; then
  awk 'NR>1 { c+=$3; e+=$NF; k++ } END { if (k) printf "camera daemon at rest: CPU %.2f%%, energy impact %.2f\n", c/k, e/k }' "$out/$tag.camerad-idle.txt" | tee -a "$out/$tag.means.txt"
fi
cat "$out/$tag.footprint.txt"
cat "$out/$tag.summary.txt"
