# Requirements

Version 0.2.2, 31 December 2026. F13 to F15 came from the owner's first trial of 0.1.0, and F16 to F24 from the next three.

## Purpose

Look a word up without leaving what you are doing: press a key, type, read, press a key. The reader is one person at a Wayland desktop, mostly on Hyprland, in the middle of reading something, who wants the answer faster than a browser tab can give it and without losing their place.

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
| F7 | Open and close with one key, on the word highlighted in any window, or blank if there is none | yes | Done: `SUPER+D` runs `fdict --selection` |
| F8 | Run on other desktops | asked as a question | Done: it is an ordinary window, which every Wayland desktop supports |
| F9 | Suggest close spellings when nothing matches | | Done |
| F10 | Work without a network connection | | Done |
| F11 | Print an entry in the terminal | | Done |
| F12 | Let the owner change theme, fonts, size and colours | | Done |
| F13 | Leave the rest of the screen usable while open, and obey the window manager | yes | Done |
| F14 | Keep the pronunciation quieter than the headword and the definitions | yes | Done |
| F15 | Gently flowing lettering on a cream page | yes | Done. `theme = dark` keeps the first look's colours |
| F16 | Taller than wide, like a page, with nothing on it but the entry | yes | Done: 460 × 690. Other matches take one line, and only while a word is being chosen |
| F17 | Open at the right-hand side, out of the way | yes | Done where the desktop allows it, with a rule. See the [README](../README.md#bind-a-key) |
| F18 | Explain a link after half a second under the pointer | yes | Done. Links picked with Tab are not explained |
| F19 | Keep the wide version with matches down the side | yes | Git tag `v0.1.0` |
| F20 | Never have two windows open | yes | Done, even if started several times at once |
| F21 | Follow the highlighted word while open | yes | Done, without taking the keyboard |
| F22 | Open blank once the word is no longer highlighted | yes | Done for every word that has been looked up. A highlight that was never looked up can linger, because the programs do not report its end |
| F23 | Show the main word's entry with a plural, tense or variant spelling | yes | Done for the 617,629 entries that only point to another word |
| F24 | Show a way back to the last word | yes | Done: an arrow beside the word, while the pointer is over the window |

## How well it must do it

Measured on a Ryzen 7 5800X with an NVMe disk and 3,041 fonts installed. Methods are in [testing](testing.md).

| ID | Requirement | Limit | Measured |
| --- | --- | --- | --- |
| Q1 | Start of process to first frame | 50 ms | 22 ms median. About 40 ms when opened at a word, and up to 90 ms if its origin quotes several scripts |
| Q2 | Drawing any later frame, so typing never drops one at 60 Hz | 16 ms | 5.2 ms worst |
| Q3 | Search per keystroke | 5 ms | 0.5 ms worst for matches, 4.3 ms worst for misspellings |
| Q4 | Work done while idle | none | 0 wakeups in 3 s |
| Q5 | Memory, private to the process | 30 MB | 13 MB (56 MB resident, counting shared libraries and the mapped file) |
| Q6 | Program size | 5 MB | 2.6 MB, of which 1.6 MB is the typeface |
| Q7 | Background processes | none | none |

## Not in this version

- Languages other than English. The file format does not care, but the respelling and the link rules are English.
- Audio. Wiktionary has recordings, but they are online.
- Selecting and copying text from an entry, and pasting into the query.
- Input methods (IME) for typing non-Latin text. Compose and dead keys work.
- Screen readers. The window draws its own text, so assistive technology cannot read it. `fdict --print` is the alternative for now.
- X11.
