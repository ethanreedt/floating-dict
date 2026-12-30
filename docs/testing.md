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
| Unit tests, 32 | Key folding, search order, misspellings, damaged files, sense numbering, link marking, etymology clean-up, respelling, query editing, settings, history, scrolling, clicking, terminal output |
| `tools/ui-test.sh` | Opening, typing, links, back, section jumps, handing a word to a running copy, closing by second run and by Escape, being called from another workspace, launch time and frame time |
| By hand, 29 and 30 December 2026 | See below |

By hand:

- Hyprland 0.56.2 with `follow_mouse = 1`, in a compositor of its own with a terminal beside it, checked by what Hyprland reports and from screenshots:
  - It opens floating, at its own size, with the keyboard.
  - The terminal still takes clicks and typing. Focus comes back when the pointer does.
  - `killactive` closes it and leaves the terminal alone. Moving, resizing, tiling, floating again and changing workspace all work.
  - A second run from another workspace brings it there, as one window. Called again, it closes.
- weston 15, which draws no borders for it: it draws its own edge.
- sway 1.12, on 29 December: hover, click, wheel, mouse back button, index, footer, light theme, 150% scaling, no dictionary installed.

## Not tested

- GNOME and KDE.
- More than one screen, and moving between screens with different scales.
- Touchscreens. There is no touch support.

## Results

Release build on a Ryzen 7 5800X, NVMe disk, 3,041 fonts installed. Pango's start-up depends on the number of fonts, so most machines should be quicker.

| Measurement | Result |
| --- | --- |
| Process start to first frame, no word given | 25.5 ms median of 12 launches |
| The same with a word given, which needs every font at once | 34 to 43 ms for "cat", "run", "mammal" and "ephemeral" |
| The same when the origin quotes other scripts, whose fonts come from the desktop | 57 ms for "kimono", 90 ms for "typhoon" |
| Slowest later frame in the UI test | 3.9 ms |
| Slowest frame while resizing with the mouse | 0.9 ms |
| Jump to the end of "run", the first time | about 30 ms |
| Open the dictionary | 15 µs |
| Search, one letter | 0.20 ms median, 0.45 ms worst |
| Search, whole word | under 1 µs median, 0.06 ms worst |
| Search, misspelling | 3.3 ms median, 4.3 ms worst |
| `fdict --print` with nothing cached, start to exit | 7 ms |
| Idle for 3 seconds, once the last key press has settled | 0 wakeups, 0 CPU ticks |
| Memory showing "run" | 49 MB resident, 13 MB private |
| Compile the dictionary | 6.1 s |

To see frame times yourself, run `FDICT_TRACE=1 fdict`.
