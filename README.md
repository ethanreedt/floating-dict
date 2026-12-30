# Floating Dict

A small, clean GUI for dictionary lookups including interlinks, synonyms, stylized phonetics, and etymology.

![The entry for "mammal"](docs/screenshot.png)

`fdict` opens over your desktop on Wayland, ready to type into. You type straight into the headword, and the entry fills in below as you go. It works offline, has no background process, and shows its first frame in about 25 ms.

- **Interlinks.** Linked words are coloured, and any other word can be clicked too. Go back with Alt+Left or the mouse's back button.
- **Synonyms** and antonyms sit under the sense they belong to, with a thesaurus section grouped by meaning.
- **Phonetics you can see.** Words are respelled in syllables, with a dot between them and the stressed ones heavier. The IPA is alongside, with US and UK apart where they differ.
- **Etymology** for every word Wiktionary has one for.

It covers 1,395,300 English headwords.

## Install

You need Rust 1.88 or newer, Pango 1.56 or newer, Cairo, libxkbcommon, `curl`, `unzip` and `scdoc`.

```sh
make data      # build, download 560 MB of sources, compile the dictionary
make install   # to ~/.local; use PREFIX=/usr/local for everyone
```

The sources stay in `~/.cache/fdict/sources` so later builds are quick. You can delete them once the dictionary is built.

## Bind a key

One key opens and closes it. If you have moved to another window or workspace, the same key brings it to you. In Hyprland:

```ini
# hyprland.conf
bind = SUPER, D, exec, fdict
windowrule = no_anim on, match:class fdict
```

```lua
-- hyprland.lua
hl.bind("SUPER + D", hl.dsp.exec_cmd("fdict"))
hl.window_rule({ match = { class = "fdict" }, no_anim = true })
```

The second line is optional. It skips Hyprland's opening animation, which takes longer than fdict does. `fdict` is an ordinary window that starts out floating, so your own keys for closing, moving, resizing and tiling work on it, and so do window rules: `pin on` would keep it above everything on every workspace, and `border_color rgb(cbb98c)` gives it a cream border to match the page.

To look up whatever text is selected, run `fdict "$(wl-paste -p)"`.

On sway, use `bindsym $mod+d exec fdict`. On KDE and GNOME, add a custom shortcut that runs `fdict` in the system settings.

## Keys

| Key | Does |
| --- | --- |
| Up, Down | Choose a match |
| Tab, Shift+Tab, Enter | Move between links, follow one |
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

The code is under the [MIT licence](LICENSE). The typeface it carries, EB Garamond, is under the [SIL Open Font License](crates/fdict/fonts/OFL.txt). The dictionary it builds contains Wiktionary text and is under CC BY-SA 4.0; see [Data sources](docs/data-sources.md).
