#!/bin/bash
# Puts the Rachmaninoff under a video, and fades it out at the end.
# Usage: demo/add-music.sh recording.mkv demo.mp4
set -e
here=$(dirname "$(realpath "$0")")
[ $# = 2 ] || { sed -n '2,3s/^# //p' "$0"; exit 2; }
long=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$1")
ffmpeg -v error -stats -i "$1" -i "$here/rachmaninoff-skidmore-adagio.ogg" -map 0:v -map 1:a -t "$long" \
    -af "afade=t=out:st=$(awk "BEGIN {t = $long - 4; print (t > 0 ? t : 0)}"):d=4" \
    -c:v libx264 -crf 18 -pix_fmt yuv420p -c:a aac -b:a 192k -movflags +faststart "$2"
