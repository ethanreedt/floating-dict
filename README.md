# Floating Dict

A small, clean GUI for dictionary lookups including interlinks, synonyms, stylized phonetics, and etymology.

**For Linux desktops running Wayland.** Made for Hyprland, and tested on sway too.

![The entry for "mammal"](docs/screenshot.png)

`fdict` is for a quick look while you are reading. It opens as a slim page beside your text, ready to type into. You type straight into the headword, and the entry fills in below as you go. It works offline, has no background process, and shows its first frame in about 20 ms.

- **Word forms.** Highlight "tentacles" and the entry for "tentacle" is on the same page.
- **Interlinks.** Linked words are coloured, and any other word can be clicked too. Rest the pointer on a link for half a second to see a short definition without leaving the page. Go back with the arrow beside the word, Alt+Left or the mouse's back button.
- **Synonyms** and antonyms sit under the sense they belong to, with a thesaurus section grouped by meaning.
- **Phonetics you can see.** Words are respelled in syllables, with a dot between them and the stressed ones heavier. The IPA is alongside, with US and UK apart where they differ.
- **Etymology** for every word Wiktionary has one for.

It covers 1,395,300 English headwords.

## Demo

![Floating Dict opening beside a story, following the highlighted words](docs/demo.webp)

## Install

Download the program with its dictionary (63 MB) and unpack them into `~/.local`:

```sh
mkdir -p ~/.local
curl -fL https://github.com/ethanreedt/floating-dict/releases/latest/download/floating-dict-x86_64-linux.tar.xz | tar -xJ -C ~/.local
```

It is for 64-bit Intel and AMD computers. It uses Pango 1.56 or newer, Cairo and libxkbcommon, which most Wayland desktops already have. To remove it, delete `fdict` from `~/.local/bin`, `~/.local/share` and `~/.local/share/doc`, `fdict.desktop` from `~/.local/share/applications` and `fdict.1` from `~/.local/share/man/man1`.

### Build it yourself

You need Rust 1.88 or newer, Pango 1.56 or newer, Cairo, libxkbcommon, `curl`, `unzip` and `scdoc`. On Debian and Ubuntu the three libraries are the `-dev` packages.

```sh
make data      # build, download 670 MB of sources, compile the dictionary
make install   # to ~/.local; use PREFIX=/usr/local for everyone
```

The sources stay in `~/.cache/fdict/sources` so later builds are quick. You can delete them once the dictionary is built.

## Bind a key

One key opens it on the word you have highlighted, in any window, and closes it again. While it is open, highlight another word and it follows. With nothing highlighted it opens blank. In Hyprland:

```ini
# hyprland.conf
bind = SUPER, D, exec, fdict --selection
windowrule = move (monitor_w-window_w-32) ((monitor_h-window_h)/2), match:class fdict
windowrule = no_anim on, match:class fdict
```

```lua
-- hyprland.lua
hl.bind("SUPER + D", hl.dsp.exec_cmd("fdict --selection"))
hl.window_rule({ match = { class = "fdict" }, no_anim = true,
                 move = { "monitor_w-window_w-32", "(monitor_h-window_h)/2" } })
```

The first rule opens it at the right-hand side of the screen. The second is optional: it skips Hyprland's opening animation, which takes longer than fdict does. `fdict` is an ordinary window that starts out floating, so your own keys for closing, moving, resizing and tiling work on it, and so do window rules: `pin on` would keep it above everything on every workspace, and `border_color rgb(cbb98c)` gives it a cream border to match the page.

If you highlight more than a word, it looks up as much of the beginning as has an entry: "in spite of the rain" finds "in spite of". More than six words are taken for something you meant to copy, and ignored.

Each highlight is used once. Most programs, kitty and Chromium among them, do not say when a word stops being highlighted, so `fdict` clears the ones it has looked up when it closes. To see the same word again, highlight it again. If you highlighted something, never looked it up and then clicked away, it can still come up.

If `fdict` is not found, give the bind its full path, such as `~/.local/bin/fdict`.

On Wayland a program cannot choose where its window goes, so the side of the screen is up to the desktop:

| Desktop | Opening at the side |
| --- | --- |
| Hyprland | The rule above |
| sway | `for_window [app_id="fdict"] move position 75 ppt 15 ppt` |
| KDE Plasma | A window rule for `fdict` in System Settings, with a position |
| GNOME | Not built in; it opens where GNOME puts it. GNOME also keeps highlighted text to itself, so `--selection` opens blank |

On sway, use `bindsym $mod+d exec fdict --selection`. On KDE and GNOME, add a custom shortcut that runs `fdict --selection` in the system settings.

## Keys

| Key | Does |
| --- | --- |
| Down, Up | Go through the other matches |
| Tab, Shift+Tab, Enter | Move between links, follow one. |
| Alt+Left, Alt+Right | Back, forward |
| Ctrl+D, S, O, R | Jump to definitions, synonyms, origin, related |
| Page Up, Page Down | Scroll |
| Ctrl+U, Ctrl+W | Clear the query, delete a word |
| Esc | Close |

`fdict --print word` writes the entry to the terminal.

## Settings

Copy [`contrib/config.example`](contrib/config.example) to `~/.config/fdict/config` to change the theme, font, sizes and colours. `theme = dark` is there for the night.

## Documents

- [Requirements](docs/requirements.md)
- [Architecture](docs/architecture.md)
- [Architecture review](docs/architecture-review.md): the options, the decisions and the risks
- [Data sources](docs/data-sources.md) and their licences
- [Testing and performance](docs/testing.md)

## Licence

The code is under the [MIT licence](LICENSE). The typeface it carries, EB Garamond, is under the [SIL Open Font License](crates/fdict/fonts/OFL.txt). The dictionary it builds contains Wiktionary text and is under CC BY-SA 4.0. Everyone it draws on is named in the [credits](contrib/CREDITS).
