#!/bin/bash
# Sets the stage for the demo video on Hyprland: the story in a browser, and
# the keys you press at the bottom right, below the dictionary.
# Needs showmethekey, which asks for your password so it can read the keyboard.
# Everything you type is on show while it runs, passwords too.
here=$(dirname "$(realpath "$0")")
command -v showmethekey-gtk >/dev/null || { echo "First: sudo pacman -S showmethekey"; exit 1; }

# These rules last until Hyprland next reloads its settings.
keys='match:title ^Floating Window - Show Me The Key$'
for rule in 'float on' 'pin on' 'no_focus on' 'no_initial_focus on' 'size 460 70' 'move (monitor_w-492) (monitor_h-110)' 'border_size 0' 'no_blur on' 'no_shadow on'; do
    hyprctl keyword windowrule "$rule, $keys" >/dev/null
done

"${DEMO_BROWSER:-helium-browser}" --app="file://$here/at-the-mountains-of-madness.html#demo" >/dev/null 2>&1 &
sleep 1
showmethekey-gtk --no-app-win --no-clickable >/dev/null 2>&1 &
echo "Double-click a word, then press SUPER+D. To stop the key display: pkill showmethekey-gtk"
