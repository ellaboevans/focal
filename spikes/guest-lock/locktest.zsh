#!/bin/zsh
# A real Guest Lock, tested without a person (S11, finding 15).
#
# Runs the Focal built in this repo as a second, separate copy (its own
# HOME, so its own settings, log, command socket and single-instance lock),
# locks it to the window in front, brings Finder forward on the locked
# desktop, switches desktop with Ctrl-arrow and back, and reports the order
# of the windows, the lock's log lines, and the brightness of a spot under
# the blur and of the locked window's middle, from a recording of that
# display that is deleted afterwards.
#
# A lock can't be unlocked from a script. It is ended by freezing the test
# Focal, killing its fail-closed helper, then killing it: the order in
# which the helper can neither lock the screen nor be started again. A
# safety timer does the same after 24 s whatever happens.
#
# Needs Accessibility (to post Ctrl-arrow) and Screen Recording for the
# terminal. Usage, from the repo root, after `cargo build` and
# `cargo build --release` in spikes/guest-lock:
#   W=<an empty work folder>
#   swiftc -O spikes/guest-lock/lock-scene.swift -o $W/scene
#   swiftc -O spikes/guest-lock/spaces-measure.swift -o $W/measure
#   zsh spikes/guest-lock/locktest.zsh $W $PWD <a running Focal's binary, to pause its blur, or /usr/bin/true>
D="$1"; R="$2"; UF="$3"
mkdir -p "$D/home" "$HOME/.cache"; H="$HOME/.cache/glt-home"; rm -f "$H"; ln -s "$D/home" "$H"   # a short path: a socket path may be 103 bytes
BIN="$R/target/debug/focal"; KEY="$R/spikes/guest-lock/target/release/guest-lock"
rm -f "$D/lock.mov"
SCENE=$("$D/scene")
echo "$SCENE" | grep -q '^BLUR [0-9]' || { echo "no spot to measure: $SCENE"; exit 1; }
DISP=(${=$(echo "$SCENE" | grep '^DISPLAY' | cut -d' ' -f2-)})
BLUR=(${=$(echo "$SCENE" | grep '^BLUR' | cut -d' ' -f2-)})
HOLE=(${=$(echo "$SCENE" | grep '^HOLE' | cut -d' ' -f2-)})
HIDDEN_BEFORE=$("$D/scene" hidden)
end_lock() {
  kill -STOP $MINE 2>/dev/null
  pkill -9 -f -- "$BIN --lock-guard" 2>/dev/null
  sleep 0.15
  pgrep -f -- "$BIN --lock-guard" >/dev/null && echo "A HELPER IS STILL THERE" 
  kill -9 $MINE 2>/dev/null
}
"$UF" off >/dev/null 2>&1; sleep 0.5
HOME="$H" FOCAL_LOG=debug "$BIN" > "$D/mine.out" 2>&1 &
MINE=$!
( sleep 24; kill -STOP $MINE 2>/dev/null; pkill -9 -f -- "$BIN --lock-guard" 2>/dev/null; sleep 0.2; kill -9 $MINE 2>/dev/null ) &
SAFETY=$!
sleep 2.0
/usr/sbin/screencapture -v -x -V 11 -R "${DISP[1]},${DISP[2]},${DISP[3]},${DISP[4]}" "$D/lock.mov" &
REC=$!
sleep 1.3
grep -q "listening for the command line" "$D/mine.out" || echo "THE TEST FOCAL IS NOT LISTENING"
HOME="$H" "$BIN" lock >/dev/null 2>"$D/lock.err"; echo "lock command exit: $? $(head -c 200 "$D/lock.err")"
HOME="$H" "$BIN" get locked 2>&1 | sed "s/^/locked, says the test Focal: /"
sleep 1.3
echo "locked:        $("$D/scene" order | tr '\n' ';')"
/usr/bin/open -a Finder   # another app comes forward on the locked desktop
sleep 0.9
echo "after Finder:  $("$D/scene" order | tr '\n' ';')  hidden apps: $("$D/scene" hidden | wc -w | tr -d ' ') (was $(echo $HIDDEN_BEFORE | wc -w | tr -d ' '))"
"$KEY" spaces key right
sleep 1.8
echo "next desktop:  $("$D/scene" order | tr '\n' ';')"
end_lock
sleep 0.4
echo "lock ended:    $("$D/scene" order | tr '\n' ';')  test Focal still running: $(kill -0 $MINE 2>/dev/null && echo yes || echo no)"
"$KEY" spaces key left
sleep 1.6
wait $REC 2>/dev/null
kill $SAFETY 2>/dev/null
"$UF" on >/dev/null 2>&1
echo "your Focal: $("$UF" get state 2>&1)"
rm -f "$H"
HIDDEN_AFTER=$("$D/scene" hidden)
NEW=(); for p in ${=HIDDEN_AFTER}; do [[ " $HIDDEN_BEFORE " == *" $p "* ]] || NEW+=($p); done
if (( ${#NEW} )); then "$D/scene" unhide $NEW; echo "apps the test left hidden, shown again: ${#NEW}"; else echo "apps left hidden by the test: none"; fi
echo "--- the test Focal's log (lock lines):"
grep -E "guest lock|click catchers|new Space|sliding|slide ended|Locked to|panicked|RUST_BACKTRACE|command Unlock" "$D/mine.out" | sed -E 's/^[0-9.]+ //; s/OverlayPlan \{ display: ([0-9]+), visible: (true|false), below: ([A-Za-z0-9()]+), mask: \[[^]]*\] \}/display \1 visible \2 below \3/g' | cut -c1-190 | head -40
echo "--- brightness in the recording (1: a spot the blur covers, 2: the middle of the locked window):"
"$D/measure" "$D/lock.mov" ${DISP[3]} ${DISP[4]} blur $BLUR hole $HOLE 2>/dev/null | tail -n +3 | head -40
rm -f "$D/lock.mov"
