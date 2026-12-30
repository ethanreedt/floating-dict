#!/bin/bash
# Drives the real window in a headless sway, away from your own session.
# Usage: tools/ui-test.sh path/to/fdict [dictionary]
set -u
fdict=$(realpath "$1"); dict=${2:-${XDG_DATA_HOME:-$HOME/.local/share}/fdict/en.fdict}
sway=${SWAY:-sway}
for tool in "$sway" wtype; do
    command -v "$tool" >/dev/null || { echo "ui-test needs $tool"; exit 2; }
done

run=$(mktemp -d); trap 'kill $(jobs -p) 2>/dev/null; wait 2>/dev/null; rm -rf "$run"' EXIT
export XDG_RUNTIME_DIR=$run XDG_CONFIG_HOME=$run FDICT_TRACE=1
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE
printf '%s\n' 'output HEADLESS-1 resolution 1280x800' 'bindsym Mod4+2 workspace 2' > "$run/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman "$sway" -c "$run/sway.conf" 2>"$run/sway.log" &
for _ in $(seq 100); do [ -S "$run/wayland-1" ] && break; sleep 0.05; done
export WAYLAND_DISPLAY=wayland-1
wtype -s 600000 & # keeps a keyboard attached
sleep 0.3

failed=0 runs=0
# Each run logs its frames to a file of its own: the first is the launch.
start() { runs=$((runs + 1)); "$fdict" --dict "$dict" "$@" 2>"$run/frames.$runs" & pid=$!; sleep 0.35; }
check() { # description, command...
    local what=$1; shift
    if "$@"; then echo "ok    $what"; else echo "FAIL  $what"; failed=1; fi
}
open() { kill -0 "$pid" 2>/dev/null; }
closed() { ! open; }

start;                              check "opens" open
wtype dictionary; wtype -k Tab; wtype -k Return; sleep 0.2
wtype -M alt -k Left -m alt; wtype -M ctrl o -m ctrl; sleep 0.2
                                    check "survives typing, links, back and jumps" open
"$fdict" --dict "$dict" cat;  sleep 0.2;  check "a second run with a word keeps it open" open
"$fdict" --dict "$dict";      sleep 0.2;  check "a second run closes it" closed
start cat; wtype -k Tab; sleep 0.2; before=$(wc -l < "$run/frames.$runs"); sleep 0.7
check "a link picked with Tab is not explained" [ "$(wc -l < "$run/frames.$runs")" = "$before" ]
wtype -k Escape; sleep 0.2
start ephemeral;                    check "opens at a word" open
wtype -M logo 2 -m logo;      sleep 0.2
"$fdict" --dict "$dict" cat;  sleep 0.3;  check "a second run with a word brings it to another workspace" open
wtype -k Escape;              sleep 0.2;  check "with the keyboard: Escape closes it" closed
start --selection;                  check "opens with nothing highlighted" open
"$fdict" --dict "$dict" --selection; sleep 0.2; check "the same again closes it" closed
for _ in 1 2 3 4 5 6 7 8; do "$fdict" --dict "$dict" cat 2>/dev/null & done; sleep 0.6
check "eight started at once open one window" [ "$(pgrep -cxf "$fdict --dict $dict cat")" = 1 ]
"$fdict" --dict "$dict"; sleep 0.2

for _ in 1 2 3 4 5 6 7 8 9 10; do start; wtype -k Escape; sleep 0.1; done
launch=$(for f in "$run"/frames.*; do head -1 "$f"; done | awk '{print $3}' | sort -n | awk '{v[NR]=$1} END {print v[int((NR+1)/2)]}')
draw=$(for f in "$run"/frames.*; do tail -n +2 "$f"; done | awk '{print $7}' | sort -n | tail -1)
echo "      launch to first frame: $launch ms median of $runs"
echo "      slowest later frame:   $draw ms"
check "first frame within 50 ms" awk "BEGIN {exit !($launch < 50)}"
check "every later frame within 16 ms" awk "BEGIN {exit !($draw < 16)}"
exit $failed
