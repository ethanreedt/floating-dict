# Requirements

Version 0.1.0, 29 December 2026. Revised 30 December 2026 after the owner's first trial: F13 to F15 added.

## Purpose

Look a word up without leaving what you are doing: press a key, type, read, press a key. The reader is one person at a Wayland desktop, mostly on Hyprland, who wants the answer faster than a browser tab can give it.

## What it must do

"Asked for" marks what came from the owner's brief. The rest follows from it.

| ID | Requirement | Asked for | State |
| --- | --- | --- | --- |
| F1 | Show definitions as the query is typed, with no Enter needed | yes | Done |
| F2 | Follow links between entries, by mouse and keyboard, with back and forward | yes | Done |
| F3 | Show synonyms and antonyms, grouped by meaning | yes | Done |
| F4 | Show pronunciation in a styled form that makes stress visible, plus IPA | yes | Done |
| F5 | Show etymology | yes | Done |
| F6 | Run on Wayland and float over other windows on Hyprland | yes | Done |
| F7 | Open and close with one key | yes, later | Ready: running `fdict` again closes it, or brings it over if you have moved on. The binding itself is left to the owner |
| F8 | Run on other desktops | asked as a question | Done: it is an ordinary window, which every Wayland desktop supports |
| F9 | Suggest close spellings when nothing matches | | Done |
| F10 | Work without a network connection | | Done |
| F11 | Print an entry in the terminal | | Done |
| F12 | Let the owner change theme, fonts, size and colours | | Done |
| F13 | Leave the rest of the screen usable while open, and obey the window manager | yes | Done |
| F14 | Keep the pronunciation quieter than the headword and the definitions | yes | Done |
| F15 | Flowing lettering on a cream page | yes | Done. `theme = dark` keeps the first look's colours |

## How well it must do it

Measured on a Ryzen 7 5800X with an NVMe disk and 3,041 fonts installed. Methods are in [testing](testing.md).

| ID | Requirement | Limit | Measured |
| --- | --- | --- | --- |
| Q1 | Start of process to first frame | 50 ms | 25 ms median. About 40 ms when opened at a word, and up to 90 ms if its origin quotes several scripts |
| Q2 | Drawing any later frame, so typing never drops one at 60 Hz | 16 ms | 3.9 ms worst |
| Q3 | Search per keystroke | 5 ms | 0.5 ms worst for matches, 4.3 ms worst for misspellings |
| Q4 | Work done while idle | none | 0 wakeups in 3 s |
| Q5 | Memory, private to the process | 30 MB | 13 MB (49 MB resident, counting shared libraries and the mapped file) |
| Q6 | Program size | 5 MB | 2.6 MB, of which 1.6 MB is the typeface |
| Q7 | Background processes | none | none |

## Not in this version

- Languages other than English. The file format does not care, but the respelling and the link rules are English.
- Audio. Wiktionary has recordings, but they are online.
- Selecting and copying text from an entry, and pasting into the query.
- Input methods (IME) for typing non-Latin text. Compose and dead keys work.
- Screen readers. The window draws its own text, so assistive technology cannot read it. `fdict --print` is the alternative for now.
- X11.
