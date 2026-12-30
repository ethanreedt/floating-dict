fdict(1)

# NAME

fdict - a small floating dictionary for Wayland

# SYNOPSIS

*fdict* [_options_] [_word_]

# DESCRIPTION

Opens a dictionary window, ready to type into. Running it again closes it, so
one key can do both. There is never more than one window.
With _word_, opens at that word, or shows it in the window that is already open.

Tiling compositors float the window at first. It can be resized and tiled like
any other.

# OPTIONS

*-s*, *--selection*
	Look up the text highlighted in any window, and follow it as it changes.
	Opens blank if there is none. If a few words are highlighted, as much of
	the beginning as has an entry is looked up. On closing, what was looked
	up is no longer offered for pasting with the middle button.

*-p*, *--print*
	Print the entry for _word_ in the terminal.

*--raw*
	Print the entry for _word_ as it is stored.

*--dict* _file_
	Read _file_ instead of the installed dictionary.

# KEYS

*Down*, *Up*
	Go through the other matches.

*Tab*, *Shift+Tab*, *Enter*
	Move between links and follow one. With no link chosen, *Enter* takes the
	word on show as the query. Resting the pointer on a link for half a
	second shows a short definition.

*Alt+Left*, *Alt+Right*
	Back and forward.

*Ctrl+D*, *Ctrl+S*, *Ctrl+O*, *Ctrl+R*
	Jump to definitions, synonyms, origin or related words.

*Page Up*, *Page Down*, *Ctrl+Home*, *Ctrl+End*
	Scroll.

*Ctrl+A*, *Ctrl+W*, *Ctrl+U*
	Select the query, delete a word, clear it.

*Escape*
	Close.

# FILES

_~/.config/fdict/config_
	Settings, one _key = value_ per line.

_~/.local/share/fdict/en.fdict_
	The dictionary, made by *fdict-build*.

# ENVIRONMENT

*FDICT_TRACE*
	If set, report on standard error when each frame was drawn and how long it
	took.
