# Architecture

![A build step compiles open data into one file, which the app maps into memory and draws in a Wayland window](architecture.svg)

There are two programs. `fdict-build` turns 880 MB of open data into one file, and runs only when you want newer data. `fdict` maps that file, draws a window, and exits when you close it. They share one small library, `fdict-core`, which owns everything the two must agree on.

The guiding idea is to do the work at build time. Links are checked, words are ranked, IPA is respelled and text is cleaned once, by a program nobody waits for. What is left at run time is a binary search and some drawing.

## Parts

| Part | Responsibility |
| --- | --- |
| `fdict-core/fold.rs` | Turns a headword or query into its search key: no case, accents or hyphens |
| `fdict-core/dict.rs` | The file format, search, and misspelling search |
| `fdict-core/markup.rs` | How an entry is written, and how links are read back out |
| `fdict-build/wiktionary.rs` | Reads one Wiktionary record: senses, links, pronunciation, origin |
| `fdict-build/respell.rs` | IPA to syllables, with stress |
| `fdict-build/wordnet.rs` | Synonym groups |
| `fdict-build/main.rs` | Runs the parsers in parallel, ranks words, drops dead links, writes the file |
| `fdict/app.rs` | What input does. No Wayland, so tests drive it directly |
| `fdict/view.rs` | Layout and drawing, onto any Cairo surface |
| `fdict/wayland.rs` | The window, input events, scaling and frame timing |
| `fdict/highlight.rs` | Following the text highlighted in other windows |
| `fdict/field.rs`, `config.rs`, `print.rs` | Query field, settings, terminal output |

## What a keystroke does

```mermaid
sequenceDiagram
    participant C as Compositor
    participant W as wayland.rs
    participant A as app.rs
    participant D as fdict-core
    participant V as view.rs
    C->>W: key press
    W->>A: key(Text("e"))
    A->>D: search("ephe", 18)
    D-->>A: record numbers, best first
    A-->>W: Redraw
    alt the last frame has been shown
        W->>V: draw one screenful
        W->>C: attach buffer, commit
    else still waiting for it
        W->>W: remember to redraw
        C->>W: frame shown
        W->>V: draw the latest state once
    end
```

Fast typing therefore never queues up frames: whatever has changed by the time the compositor is ready is drawn once.

## How the data is built

```mermaid
flowchart LR
    A[Unzip in one thread] --> B[Parse 4 MB blocks on all other cores]
    B --> C[Group records by headword]
    C --> D[Rank by word frequency]
    D --> E[Drop links that lead nowhere]
    E --> F[Write beside the old file, then rename]
```

The entries of six other languages are read the same way at the same time. They are not headwords: they only complete the origins that stop at a foreign word, before the records are ranked.

The full run takes 12 seconds and 2.8 GB of memory.

## The dictionary file

| Part | Size | Contents |
| --- | --- | --- |
| Header | 32 bytes | Magic and version, record count, two offsets |
| Records | 16 bytes each | Where the key, headword and entry are, and the rank. Sorted by key |
| Strings | | Search keys, each followed by its headword if that differs |
| Entries | | Marked-up text, one paragraph per line. See it with `fdict --raw word` |

Opening the file reads only the header, so it costs the same for ten words or ten million. A search for matches is two binary searches and a scan of the ranks between them. A misspelling search has to look at every word, so it first rejects words whose set of letters is too different, and runs on four threads.

The version is part of the magic number. A file from another version is refused with a message instead of being misread.

## What keeps it quick

- **No toolkit.** Text goes through Pango and Cairo straight into shared memory. On the same machine GTK 4 takes about 130 ms to start before it has drawn anything.
- **Notes on links are drawn in the window.** They need no second surface, and the text is already in the mapped file.
- **Only what is on screen is laid out.** "Run" has hundreds of paragraphs, and a keystroke pays for one screenful. Scrolling lays out the rest as it comes into view and keeps it. Jumping straight to the end has to lay out everything on the way.
- **Few text styles.** Fontconfig takes about 3 ms to resolve each new combination of font and size, so there are six and no more.
- **It carries its own typeface.** EB Garamond is built into the program and handed to Pango as a file in memory, for this process alone. The upright is changed in one way, by `tools/short-f.py`: "fl" is no longer joined into one shape, which the owner found odd to read. Every desktop gets the same page, with every phonetic letter, and nothing is installed.
- **Fonts load between events.** After the first frame, the other styles and scripts load one at a time. By the time you type, Hebrew and Arabic are ready.
- **Nothing runs when nothing changes.** There is no blinking caret and there are no animations. The one clock is the half second before a link is explained, and it runs only while a link is under the pointer.

## The window

It is an ordinary `xdg-shell` window, which every Wayland desktop supports, so the window manager's own keys and rules apply to it.

- **It floats without a rule.** Tiling compositors float windows that cannot be resized, so it opens with its smallest and largest size equal. Once it is on screen the limits are lifted, and it can be resized or tiled.
- **It does not place itself.** Wayland gives a program no say in where its window goes. The README has the rule that opens it at the side of the screen. An overlay could anchor itself there, but see D4 in the [review](architecture-review.md).
- **There is only ever one.** The first `fdict` locks a file in `XDG_RUNTIME_DIR` and listens on a socket beside it. A later one passes on its message and leaves: nothing means close, and a word means show this. The kernel drops the lock when the process ends, so a crash leaves nothing to clean up.
- **It comes when given a word.** If the window does not have the keyboard, it is closed and opened again with its contents, because a new window appears in front of you, while Wayland has no request to come forward that every compositor grants.
- **It follows highlighted text.** Wayland tells an ordinary window what is highlighted only while it has the keyboard. With `--selection`, `fdict` uses `ext-data-control`, the protocol for clipboard managers, which reports each change as it happens, so nothing polls. The first frame waits up to 300 ms for the first highlight. On closing, a highlight that was looked up is cleared, because few programs say when a word stops being highlighted.
- **A burst of events costs one frame.** Drawing waits until everything that has arrived is handled, which keeps resizing smooth.

| The compositor offers | You get |
| --- | --- |
| Its own window borders (Hyprland, sway, KDE Plasma) | Those |
| No borders (GNOME) | A thin edge with rounded corners. Drag the window by its top |
| `wp_fractional_scale` | Sharp text at 125% or 150%. Without it, whole-number scales |

`fdict` asks the compositor what it supports each time it starts, so there is no list of desktops in the code to go out of date.
