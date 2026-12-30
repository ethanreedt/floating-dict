# Architecture review

| | |
| --- | --- |
| Subject | Floating Dict 0.1.0 |
| Date | 29 December 2026, revised 30 December 2026 |
| Status | Proposed. D4 and D8 changed after the owner's first trial; waiting for the owner's sign-off |

## Summary

Floating Dict should be a small Rust program that talks to Wayland directly and reads one prebuilt file. It meets the limits in the [requirements](requirements.md), with one exception: opened directly at a word whose origin quotes several scripts, its first frame can take 90 ms instead of 50. The main costs are that it draws its own text, so screen readers cannot use it, and that it has no text selection yet.

## How such an app can be built

A window that floats over a Wayland desktop is an ordinary client that asks the compositor for a special kind of surface. There are two kinds that matter:

- **`wlr-layer-shell`** gives an overlay: above other windows, placed by the client, able to take the keyboard. Launchers and bars use it. Hyprland, sway and KDE support it.
- **`xdg-shell`** gives a normal window. Every desktop supports it, but the compositor decides where it goes. GNOME has long offered only this kind; reports about its newest versions disagree.

The first version used an overlay where it could. On Hyprland that was a mistake: see D4. An ordinary window does everything this program needs, and it works on every desktop, so the question of Hyprland or the rest does not arise.

### Could it be Lua?

Not inside Hyprland. Since version 0.55 Hyprland is configured in Lua, and [its API](https://wiki.hypr.land/0.56.0/Configuring/Advanced-and-Cool/Expanding-functionality/) covers binds, rules, events, timers and notifications. It has no text input, drawing or surfaces. A script would also run inside the compositor, where a slow lookup could stall the desktop, and it would never work anywhere else. Lua is the right place for the key binding, which is one line.

## Options

| | Rust on Wayland | C on Wayland | GTK 4 | Shell toolkit (Quickshell, AGS) |
| --- | --- | --- | --- | --- |
| Start-up | 25 ms, whole app | Same libraries, so about the same | 126 to 146 ms, empty window | Not measured; loads Qt or GTK |
| Memory | 49 MB, whole app | About the same | 139 to 158 MB, empty window | Not measured |
| Desktops | All Wayland | All Wayland | All | All Wayland |
| Text selection, accessibility | Ours to write | Ours to write | Included | Partly included |
| Memory safety | Checked by the compiler | By hand | Depends on language | Yes |
| Code | 3,700 lines, with tests and the data compiler | More | Less | Least |

**Decision: Rust on Wayland.** Speed was the first requirement, and a toolkit spends five times our whole start-up before it draws anything. C would be as fast, but this program parses a large file and handles untrusted text, which is where C goes wrong. If accessibility becomes a requirement, GTK 4 is the option to return to. The dictionary, search and app logic would carry over unchanged.

## Decisions

| | Decision | Instead of | Because |
| --- | --- | --- | --- |
| D1 | No background process | A daemon that keeps the window ready | At 25 ms there is nothing to hide, and a daemon costs memory all day and can crash unseen |
| D2 | A file format of our own, read through `mmap` | SQLite | Lookups are read-only and need one index. This opens in 15 µs and takes 330 lines |
| D3 | Entries stored uncompressed | zstd | 252 MB of disk buys instant reads and no decompressor. Only touched pages use memory |
| D4 | An ordinary window | An overlay that takes the keyboard, as first built | While such an overlay is open, Hyprland gives it every click and key, so the rest of the screen stops responding. `SUPER+Q` closed the window *behind* it. The cost: with focus-follows-mouse, moving the pointer over another window moves the keyboard there, as with any window |
| D5 | Wiktionary as the main source | WordNet alone, or an online API | It alone has etymology, IPA and links. An API would add network delay and stop working offline |
| D6 | The query is the headword | A separate search box | One less thing on screen, and the word you typed becomes the title of what you read |
| D7 | Respelling left out when unsure | Always show something | A wrong pronunciation is worse than plain IPA |
| D8 | Pronunciation at text size, stress shown by weight | Larger, amber and raised, as first built | It drew the eye before the definition did |
| D9 | EB Garamond, built into the program | The desktop's own serif | The owner asked for more flowing lettering. Its italic comes from Renaissance handwriting, and few such faces have the phonetic alphabet. A true script was tried and rejected: it lacks most accents and phonetic letters, and capitals such as NASA are hard to read. The cost is 1.6 MB, 5 ms at start-up and needing Pango 1.56 |

## Risks

| Risk | Likelihood | Effect | What we do |
| --- | --- | --- | --- |
| Screen readers cannot read the window | Certain | High for those affected | `--print` works in a terminal. Revisit GTK 4 if this matters |
| The Wiktionary extract changes shape | Likely over time | The build fails or loses detail | Unknown fields are ignored, bad records stop the build with a message, and the working dictionary is replaced only on success |
| The download site disappears | Possible | No new data | The downloaded copy is kept, and wiktextract can be run on Wikimedia's own dumps |
| Wiktionary is wrong or offensive in places | Certain | Low | Usage labels such as "offensive" and "dated" are shown |
| Someone redistributes the built dictionary without its licence | Possible | Legal | [Data sources](data-sources.md) says what is required, and `fdict --version` prints the credits |

## Security and privacy

- `fdict` makes no network connections, does not record what you look up, and creates nothing on disk but its control socket.
- The control socket is in `XDG_RUNTIME_DIR`, which only you can open. It accepts a word to show or a request to close.
- Reads from the dictionary are bounds-checked. A damaged file can crash the window but not corrupt memory.
- The code has two `unsafe` blocks: mapping the file, and lending Cairo the window's buffer. Each says why it is sound.
- Downloads use HTTPS but are not checked against a known hash, because the Wiktionary extract is rebuilt regularly.

## For the owner to settle

1. Which key opens it. `SUPER+D` is free in your current Hyprland config.
2. Whether MIT is the right licence for the code.
3. What comes next. Suggested order: copying text, a history of looked-up words, then audio.
