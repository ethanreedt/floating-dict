# Testing and performance

```sh
make test      # unit tests and lints
make ui-test   # drives the real window in a headless sway; needs sway and wtype
make bench     # search times on the installed dictionary
```

`make ui-test` never touches your own session. It starts a compositor with no screen and its own runtime folder.

## What is covered

| Level | Covers |
| --- | --- |
| Unit tests, 44 | Key folding, search order, misspellings, damaged files, sense numbering, link marking, etymology clean-up, looking up foreign words, respelling, query editing, settings, history, scrolling, clicking, notes on links, picking a word out of highlighted text, terminal output |
| `tools/ui-test.sh` | Opening, typing, links, back, section jumps, handing a word to a running copy, closing by second run and by Escape, a word sent from another workspace, eight started at once, launch time and frame time |
| By hand, 29 and 30 December 2026 | See below |

By hand:

- Hyprland 0.56.2 with `follow_mouse = 1`, in a compositor of its own with a terminal beside it, checked by what Hyprland reports and from screenshots:
  - It opens floating, at its own size, with the keyboard.
  - The terminal still takes clicks and typing. Focus comes back when the pointer does.
  - `killactive` closes it and leaves the terminal alone. Moving, resizing, tiling, floating again and changing workspace all work.
  - `SUPER+D` opens it on the highlighted word with the keyboard, or blank, and closes it again from any window or workspace.
  - With kitty and Helium (Chromium): double-clicking a word and pressing `SUPER+D` shows it, double-clicking another while it is open shows that one and leaves the keyboard alone, and after clicking away it opens blank.
  - A word sent from another workspace brings it there, as one window. Six started at once open one.
  - With the README's rule on a 1920 × 1080 screen it opens 20 pixels from the right edge, half-way down, and reopens there.
  - A note appears after half a second on a link, below it, shifted at the right edge, and above it near the bottom. It goes when the pointer does. Picking a link with Tab shows none.
- The README's sway rule opens it at the right-hand side of a 1920 × 1080 screen.
- weston 15, with 0.1.0, which draws no borders for it: it draws its own edge.
- sway 1.12, on 29 December with 0.1.0: hover, click, wheel, mouse back button, 150% scaling, no dictionary installed.

## Not tested

- GNOME and KDE.
- More than one screen, and moving between screens with different scales.
- Touchscreens. There is no touch support.

## Results

Release build on a Ryzen 7 5800X, NVMe disk, 3,041 fonts installed. Pango's start-up depends on the number of fonts, so most machines should be quicker.

| Measurement | Result |
| --- | --- |
| Process start to first frame, no word given | 22.1 ms median of 13 launches |
| The same with a word given, which needs every font at once | 34 to 39 ms for "cat", "run" and "mammal" |
| The same with `--selection` and text highlighted | 39 ms median of 6, 44 ms worst |
| The same when the origin quotes other scripts, whose fonts come from the desktop | 89 ms at worst for "typhoon" |
| Slowest later frame in the UI test | 5.2 ms |
| Slowest frame while resizing with the mouse | 0.9 ms |
| Jump to the end of "run", the first time | about 30 ms |
| Open the dictionary | 15 µs |
| Search, one letter | 0.20 ms median, 0.45 ms worst |
| Search, whole word | under 1 µs median, 0.06 ms worst |
| Search, misspelling | 3.3 ms median, 4.3 ms worst |
| `fdict --print` with nothing cached, start to exit | 7 ms |
| Idle for 3 seconds, once the last key press has settled | 0 wakeups, 0 CPU ticks |
| Memory showing "run" | 56 MB resident, 13 MB private |
| Compile the dictionary | 12 s, 2.8 GB of memory |

To see frame times yourself, run `FDICT_TRACE=1 fdict`.
